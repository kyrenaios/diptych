//! Fetches the English pages of the Humanitext Reader listed in its
//! sitemaps, slowly, into the local store. It can be stopped at any time and
//! goes on where it was.
//!
//! Never `/api/`, which the site's robots.txt excludes.

use diptych_core::store::{self, Store};
use std::collections::{HashSet, VecDeque};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SITE: &str = "https://reader.humanitext.ai";
/// Two pages a second at most.
const PACE: Duration = Duration::from_millis(500);
const SLOWEST: Duration = Duration::from_secs(8);
const CONNECTIONS: usize = 3;
/// Homer, Plato and Aristotle come first.
const FIRST: &[(&str, i64)] = &[(":tlg0012.", 30), (":tlg0059.", 20), (":tlg0086.", 10)];
/// Pages about works (titles, licences) come before the texts.
const ABOUT: i64 = 100;
/// So many bad answers in a row and we stop: something is wrong.
const TOO_MANY: u32 = 8;

enum Outcome {
    Page { encoding: String, body: Vec<u8> },
    Gone,
    /// Asked to wait, for this long if it says.
    Wait(Option<Duration>),
    Refused(u16),
    Failed(String),
}

struct Answer {
    id: i64,
    url: String,
    outcome: Outcome,
    took: Duration,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .user_agent("diptych-sync/0.1")
        .max_idle_connections_per_host(CONNECTIONS)
        .build()
        .into()
}

fn fetch(agent: &ureq::Agent, url: &str) -> Outcome {
    let mut response = match agent.get(url).header("Accept-Encoding", "br").call() {
        Ok(response) => response,
        Err(e) => return Outcome::Failed(e.to_string()),
    };
    let header = |name: &str| {
        let value = response.headers().get(name)?;
        value.to_str().ok().map(str::to_string)
    };
    let encoding = header("content-encoding").unwrap_or_default();
    let retry = header("retry-after").and_then(|v| v.parse().ok()).map(Duration::from_secs);
    match response.status().as_u16() {
        200 => match response.body_mut().with_config().limit(50 << 20).read_to_vec() {
            Ok(body) => Outcome::Page { encoding, body },
            Err(e) => Outcome::Failed(e.to_string()),
        },
        404 | 410 => Outcome::Gone,
        429 | 503 => Outcome::Wait(retry),
        code @ (401 | 403) => Outcome::Refused(code),
        code => Outcome::Failed(format!("HTTP {code}")),
    }
}

fn text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    match fetch(agent, url) {
        Outcome::Page { encoding, body } => {
            store::decode(&encoding, &body).ok_or_else(|| format!("{url}: encoding {encoding}"))
        }
        Outcome::Failed(e) => Err(format!("{url}: {e}")),
        _ => Err(format!("{url}: refused")),
    }
}

/// The (address, date) pairs of a sitemap.
fn entries(xml: &str) -> Vec<(String, String)> {
    let between = |s: &str, tag: &str| {
        let start = s.find(&format!("<{tag}>"))? + tag.len() + 2;
        let end = s[start..].find("</")? + start;
        Some(s[start..end].trim().replace("&amp;", "&"))
    };
    xml.split("</url>")
        .filter_map(|e| Some((between(e, "loc")?, between(e, "lastmod").unwrap_or_default())))
        .collect()
}

fn refresh(agent: &ureq::Agent, store: &Store) -> Result<usize, String> {
    let index = text(agent, &format!("{SITE}/sitemap-index.xml"))?;
    let maps = index
        .split("<loc>")
        .skip(1)
        .filter_map(|s| s.split('<').next())
        .filter(|u| u.ends_with("/sitemap.xml") || u.contains("-text-en-"));
    let mut count = 0;
    for map in maps {
        let list = entries(&text(agent, map)?);
        store.db.execute_batch("BEGIN").map_err(|e| e.to_string())?;
        for (url, lastmod) in &list {
            let Some(at) = store::address(url) else { continue };
            let priority = if at.kind == "read" {
                FIRST.iter().find(|(a, _)| at.work.contains(a)).map_or(0, |f| f.1)
            } else {
                ABOUT
            };
            store.enqueue(url, &at, lastmod, priority).map_err(|e| e.to_string())?;
            count += 1;
        }
        store.db.execute_batch("COMMIT").map_err(|e| e.to_string())?;
        thread::sleep(PACE);
    }
    Ok(count)
}

/// How long to wait between two pages: longer as the site slows down.
struct Pace {
    gap: Duration,
    usual: Option<f64>,
    recent: VecDeque<f64>,
}

impl Pace {
    const WINDOW: usize = 40;

    fn new() -> Self {
        Pace { gap: PACE, usual: None, recent: VecDeque::new() }
    }

    fn answered(&mut self, took: Duration) {
        self.recent.push_back(took.as_secs_f64());
        if self.recent.len() < Self::WINDOW {
            return;
        }
        let mut times: Vec<f64> = self.recent.drain(..).collect();
        times.sort_by(f64::total_cmp);
        let median = times[times.len() / 2];
        let usual = *self.usual.get_or_insert(median.max(1.0));
        if median > 2.0 * usual {
            self.slower();
        } else {
            self.gap = self.gap.mul_f64(0.8).max(PACE);
        }
    }

    fn slower(&mut self) {
        self.gap = (self.gap * 2).min(SLOWEST);
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("diptych-sync: {e}");
        // The service does not try again where the site refuses
        std::process::exit(if e.contains(": refused") { 2 } else { 1 });
    }
}

fn run() -> Result<(), String> {
    let sql = |e: rusqlite::Error| e.to_string();
    let mut store = Store::open(&store::default_path()).map_err(sql)?;
    let agent = agent();
    println!("{} pages in the sitemaps", refresh(&agent, &store)?);

    let (jobs, inbox) = mpsc::channel::<(i64, String)>();
    let inbox = Arc::new(Mutex::new(inbox));
    let (outbox, answers) = mpsc::channel::<Answer>();
    for _ in 0..CONNECTIONS {
        let (inbox, outbox, agent) = (inbox.clone(), outbox.clone(), agent.clone());
        thread::spawn(move || {
            loop {
                let job = inbox.lock().unwrap().recv();
                let Ok((id, url)) = job else { return };
                let start = Instant::now();
                let outcome = fetch(&agent, &url);
                if outbox.send(Answer { id, url, outcome, took: start.elapsed() }).is_err() {
                    return;
                }
            }
        });
    }

    let mut pace = Pace::new();
    let mut flying = HashSet::new();
    let (mut bad, mut waits, mut fetched) = (0, 0u32, 0u64);
    let mut resume = Instant::now();
    loop {
        if flying.len() < CONNECTIONS && Instant::now() >= resume {
            let next = store.next(CONNECTIONS + 1).map_err(sql)?;
            match next.into_iter().find(|(id, _)| !flying.contains(id)) {
                Some((id, url)) => {
                    flying.insert(id);
                    jobs.send((id, url)).map_err(|e| e.to_string())?;
                    resume = Instant::now() + pace.gap;
                }
                None if flying.is_empty() => break,
                None => {}
            }
        }
        let wait = if flying.len() < CONNECTIONS {
            resume.saturating_duration_since(Instant::now()).max(Duration::from_millis(5))
        } else {
            Duration::from_secs(1)
        };
        let Ok(answer) = answers.recv_timeout(wait) else { continue };
        flying.remove(&answer.id);
        match answer.outcome {
            Outcome::Page { encoding, body }
                if store::decode(&encoding, &body).is_some_and(|h| h.contains("<main") && h.contains("Humanitext")) =>
            {
                store.save(answer.id, &encoding, &body).map_err(sql)?;
                pace.answered(answer.took);
                (bad, waits) = (0, 0);
                fetched += 1;
                if fetched % 200 == 0 {
                    let (done, left) = store.progress().map_err(sql)?;
                    println!("{done} pages, {left} to go, one every {:.1} s", pace.gap.as_secs_f64());
                }
            }
            Outcome::Gone => store.gone(answer.id).map_err(sql)?,
            Outcome::Wait(asked) => {
                waits += 1;
                pace.slower();
                let pause = asked.unwrap_or_default().max(Duration::from_secs(60 << waits.min(6)));
                println!("asked to wait: pausing {} s", pause.as_secs());
                resume = Instant::now() + pause;
            }
            Outcome::Refused(code) => {
                return Err(format!("{}: HTTP {code}: refused, stopping", answer.url));
            }
            Outcome::Page { .. } | Outcome::Failed(_) => {
                let why = match answer.outcome {
                    Outcome::Failed(why) => why,
                    _ => "not a page of the Reader".into(),
                };
                println!("{}: {why}", answer.url);
                store.failed(answer.id).map_err(sql)?;
                bad += 1;
                if bad >= TOO_MANY {
                    return Err("too many failures in a row, stopping".into());
                }
                resume = Instant::now() + Duration::from_secs(5 * bad as u64);
            }
        }
    }
    let (done, _) = store.progress().map_err(sql)?;
    println!("up to date: {done} pages");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_sitemap() {
        let xml = "<urlset><url>\n<loc>https://x/a</loc>\n<lastmod>2026-12-01</lastmod></url><url><loc>https://x/b</loc></url></urlset>";
        assert_eq!(
            entries(xml),
            [("https://x/a".into(), "2026-12-01".into()), ("https://x/b".into(), String::new())]
        );
    }

    #[test]
    fn slows_down_with_the_site_and_recovers() {
        let mut pace = Pace::new();
        let mut answers = |secs: f64| {
            (0..Pace::WINDOW).for_each(|_| pace.answered(Duration::from_secs_f64(secs)));
            pace.gap
        };
        assert_eq!(answers(1.0), PACE);
        assert_eq!(answers(3.0), PACE * 2);
        assert_eq!(answers(3.0), PACE * 4);
        for _ in 0..10 {
            answers(1.0);
        }
        assert_eq!(answers(1.0), PACE);
    }
}
