//! Fetching the texts and the dictionaries from Diptych's own releases. A download that
//! is cut off goes on where it was, also after the app was closed.

use crate::dictionary::{self, Dictionary};
use crate::texts::{self, Texts};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// Where a reader finds the file by hand.
pub const RELEASES: &str = "https://github.com/kyrenaios/diptych-texts/releases";
/// The files there are to fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goods {
    Texts,
    Dictionaries,
}

impl Goods {
    /// Says what the latest file is.
    pub fn latest(self) -> &'static str {
        match self {
            Goods::Texts => "https://github.com/kyrenaios/diptych-texts/releases/latest/download/texts.json",
            Goods::Dictionaries => "https://github.com/kyrenaios/diptych-texts/releases/latest/download/dictionaries.json",
        }
    }

    fn format(self) -> i64 {
        match self {
            Goods::Texts => texts::FORMAT,
            Goods::Dictionaries => dictionary::FORMAT,
        }
    }

    /// Whether this is such a file, and with `whole` whether all of it is
    /// there.
    pub fn check(self, file: &Path, whole: bool) -> Result<(), String> {
        match self {
            Goods::Texts => Texts::open(file).and_then(|t| if whole { t.check() } else { Ok(()) }),
            Goods::Dictionaries => Dictionary::open_packed(file).and_then(|d| if whole { d.check() } else { Ok(()) }),
        }
    }
}

/// So many failures in a row, without anything new between them.
const TRIES: u32 = 6;

/// A file that can be fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub format: i64,
    /// The day it was made, e.g. 2027-01-01.
    pub made: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Stopped by the reader: what is there stays, to go on with.
    Stopped,
    /// No connection, or it was lost: to be tried again later.
    Offline(String),
    /// Trying again is of no use. Says why.
    Failed(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Trouble::Stopped => f.write_str("Stopped."),
            Trouble::Offline(why) | Trouble::Failed(why) => f.write_str(why),
        }
    }
}

impl Release {
    pub fn parse(text: &str) -> Option<Release> {
        let v: Value = serde_json::from_str(text).ok()?;
        let text = |key: &str| v[key].as_str().map(String::from);
        let release = Release { format: v["format"].as_i64()?, made: text("made")?, url: text("url")?, size: v["size"].as_u64()?, sha256: text("sha256")? };
        (release.sha256.len() == 64 && release.size > 0).then_some(release)
    }

    pub fn to_json(&self) -> String {
        format!("{:#}\n", json!({"format": self.format, "made": self.made, "url": self.url, "size": self.size, "sha256": self.sha256}))
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .user_agent(concat!("diptych/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// What the latest file is.
pub fn latest(goods: Goods, url: &str) -> Result<Release, Trouble> {
    let mut answer = agent().get(url).call().map_err(|e| Trouble::Offline(e.to_string()))?;
    match answer.status().as_u16() {
        200 => {}
        404 => return Err(Trouble::Failed("There is nothing to download yet.".into())),
        code => return Err(Trouble::Offline(format!("The server answered with HTTP {code}."))),
    }
    let text = answer.body_mut().with_config().limit(1 << 16).read_to_string().map_err(|e| Trouble::Offline(e.to_string()))?;
    let release = Release::parse(&text).ok_or_else(|| Trouble::Failed("What the server says about the file cannot be read.".into()))?;
    if release.format != goods.format() {
        return Err(Trouble::Failed("The latest file needs a newer version of Diptych.".into()));
    }
    Ok(release)
}

/// Where a file is kept until it is whole.
pub fn part(to: &Path) -> PathBuf {
    to.with_extension("part")
}

/// Says which file the part is of.
fn label(to: &Path) -> PathBuf {
    to.with_extension("part-of")
}

/// How much of a release is here already.
pub fn begun(release: &Release, to: &Path) -> u64 {
    if std::fs::read_to_string(label(to)).is_ok_and(|l| l == release.sha256) {
        std::fs::metadata(part(to)).map_or(0, |m| m.len())
    } else {
        0
    }
}

/// Forget a download that was begun.
pub fn discard(to: &Path) {
    let _ = std::fs::remove_file(part(to));
    let _ = std::fs::remove_file(label(to));
}

/// Fetch a release, and put it at `to` once it is whole and checked. `say` is
/// told how much is there.
pub fn download(goods: Goods, release: &Release, to: &Path, say: &dyn Fn(u64), stop: &AtomicBool) -> Result<(), Trouble> {
    let failed = |e: std::io::Error| Trouble::Failed(format!("The file could not be kept: {e}"));
    if begun(release, to) == 0 {
        discard(to);
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        std::fs::write(label(to), &release.sha256).map_err(failed)?;
    }
    let mut out = OpenOptions::new().create(true).append(true).open(part(to)).map_err(failed)?;
    let mut there = out.metadata().map_err(failed)?.len();
    let (agent, mut tries) = (agent(), 0);
    while there < release.size {
        say(there);
        let before = there;
        match piece(&agent, release, &mut out, &mut there, say, stop) {
            Ok(()) => {}
            Err(Trouble::Offline(why)) => {
                tries = if there > before { 1 } else { tries + 1 };
                if tries >= TRIES {
                    return Err(Trouble::Offline(why));
                }
                // 1, 2, 4… seconds, and the reader can stop it meanwhile
                for _ in 0..(10 << (tries - 1)) {
                    if stop.load(Ordering::Relaxed) {
                        return Err(Trouble::Stopped);
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
            Err(e) => return Err(e),
        }
    }
    out.sync_all().map_err(failed)?;
    drop(out);
    say(release.size);
    let sum = sum(&part(to), stop)?;
    if sum != release.sha256 {
        discard(to);
        return Err(Trouble::Failed("The file came with mistakes in it. Please download it again.".into()));
    }
    settle(goods, &part(to), to)?;
    let _ = std::fs::remove_file(label(to));
    Ok(())
}

fn piece(agent: &ureq::Agent, release: &Release, out: &mut File, there: &mut u64, say: &dyn Fn(u64), stop: &AtomicBool) -> Result<(), Trouble> {
    let offline = |e: &dyn std::fmt::Display| Trouble::Offline(e.to_string());
    let mut ask = agent.get(&release.url);
    if *there > 0 {
        ask = ask.header("Range", format!("bytes={there}-"));
    }
    let mut answer = ask.call().map_err(|e| offline(&e))?;
    match answer.status().as_u16() {
        206 => {}
        // All of it, whatever was asked
        200 => {
            out.set_len(0).map_err(|e| Trouble::Failed(e.to_string()))?;
            *there = 0;
        }
        404 | 410 => return Err(Trouble::Failed("This file is no longer there. Please try again.".into())),
        code => return Err(Trouble::Offline(format!("The server answered with HTTP {code}."))),
    }
    let mut body = answer.body_mut().with_config().limit(release.size - *there + 1).reader();
    let mut chunk = vec![0; 1 << 16];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Trouble::Stopped);
        }
        let n = body.read(&mut chunk).map_err(|e| offline(&e))?;
        if n == 0 {
            break;
        }
        out.write_all(&chunk[..n]).map_err(|e| Trouble::Failed(format!("The file could not be kept: {e}")))?;
        *there += n as u64;
        say(*there);
    }
    if *there < release.size { Err(Trouble::Offline("The connection was lost.".into())) } else { Ok(()) }
}

/// The SHA-256 of a file.
pub fn sum(file: &Path, stop: &AtomicBool) -> Result<String, Trouble> {
    let failed = |e: std::io::Error| Trouble::Failed(e.to_string());
    let mut file = File::open(file).map_err(failed)?;
    let (mut hash, mut chunk) = (Sha256::new(), vec![0; 1 << 20]);
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Trouble::Stopped);
        }
        let n = file.read(&mut chunk).map_err(failed)?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Put a file that is whole in its place, if it is what it should be.
pub fn settle(goods: Goods, from: &Path, to: &Path) -> Result<(), Trouble> {
    goods.check(from, true).map_err(Trouble::Failed)?;
    std::fs::rename(from, to).map_err(|e| Trouble::Failed(format!("The file could not be kept: {e}")))
}

/// Take a copy of a file that the reader has.
pub fn import(goods: Goods, from: &Path, to: &Path, say: &dyn Fn(u64), stop: &AtomicBool) -> Result<(), Trouble> {
    let failed = |e: std::io::Error| Trouble::Failed(format!("The file could not be copied: {e}"));
    // First of all, before it takes any time
    goods.check(from, false).map_err(Trouble::Failed)?;
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let copy = to.with_extension("copy");
    let result = (|| {
        let (mut input, mut output) = (File::open(from).map_err(failed)?, File::create(&copy).map_err(failed)?);
        let (mut chunk, mut there) = (vec![0; 1 << 20], 0);
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(Trouble::Stopped);
            }
            let n = input.read(&mut chunk).map_err(failed)?;
            if n == 0 {
                break;
            }
            output.write_all(&chunk[..n]).map_err(failed)?;
            there += n as u64;
            say(there);
        }
        output.sync_all().map_err(failed)?;
        settle(goods, &copy, to)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&copy);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packed;
    use crate::texts::{FORMAT, KIND, SCHEMA};
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("diptych-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An empty file of texts, and padding to have something to send.
    fn texts(path: &Path) -> Vec<u8> {
        let db = rusqlite::Connection::open(path).unwrap();
        db.execute_batch(&format!("PRAGMA application_id = {KIND}; PRAGMA user_version = {FORMAT}; {}{SCHEMA}", packed::SCHEMA)).unwrap();
        db.execute("INSERT INTO dictionaries VALUES (1, randomblob(700000))", []).unwrap();
        drop(db);
        std::fs::read(path).unwrap()
    }

    /// Serves a file, `cut` bytes at a time before it hangs up. Gives its
    /// address, and the ranges asked for.
    fn serve(body: Vec<u8>, cut: usize, ranges: bool) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/texts.sqlite", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut from = 0;
                for line in BufReader::new(&stream).lines().map_while(Result::ok).take_while(|l| !l.is_empty()) {
                    if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=").filter(|_| ranges) {
                        from = range.trim_end_matches('-').parse().unwrap();
                    }
                }
                seen.lock().unwrap().push(from.to_string());
                let rest = &body[from..];
                let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", rest.len());
                let _ = stream.write_all(&rest[..rest.len().min(cut)]);
            }
        });
        (url, asked)
    }

    fn release(url: String, body: &[u8]) -> Release {
        let sha256 = Sha256::digest(body).iter().map(|b| format!("{b:02x}")).collect();
        Release { format: FORMAT, made: "2027-01-01".into(), url, size: body.len() as u64, sha256 }
    }

    #[test]
    fn a_download_that_is_cut_off_goes_on() {
        let dir = folder("cut");
        let body = texts(&dir.join("made.sqlite"));
        let (url, asked) = serve(body.clone(), 300_000, true);
        let to = dir.join("texts.sqlite");
        let release = release(url, &body);
        download(Goods::Texts, &release, &to, &|_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), body);
        let asked: Vec<u64> = asked.lock().unwrap().iter().map(|a| a.parse().unwrap()).collect();
        assert!(asked.len() >= 3 && asked.windows(2).all(|w| w[0] < w[1]), "{asked:?}");
        assert!(!part(&to).exists() && !label(&to).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_download_that_was_stopped_goes_on_another_time() {
        let dir = folder("stop");
        let body = texts(&dir.join("made.sqlite"));
        let (url, asked) = serve(body.clone(), usize::MAX, true);
        let to = dir.join("texts.sqlite");
        let release = release(url, &body);
        let stop = AtomicBool::new(false);
        let say = |there| stop.store(there > 200_000, Ordering::Relaxed);
        assert_eq!(download(Goods::Texts, &release, &to, &say, &stop), Err(Trouble::Stopped));
        let there = begun(&release, &to);
        assert!(there > 200_000 && there < release.size);
        // Another file does not go on from this one
        assert_eq!(begun(&Release { sha256: "0".repeat(64), ..release.clone() }, &to), 0);
        download(Goods::Texts, &release, &to, &|_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(*asked.lock().unwrap(), ["0".to_string(), there.to_string()]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_server_without_ranges_begins_again_and_a_wrong_file_is_refused() {
        let dir = folder("wrong");
        let body = texts(&dir.join("made.sqlite"));
        let (url, _) = serve(body.clone(), usize::MAX, false);
        let to = dir.join("texts.sqlite");
        let mut release = release(url, &body);
        std::fs::write(label(&to), &release.sha256).unwrap();
        std::fs::write(part(&to), "something else").unwrap();
        download(Goods::Texts, &release, &to, &|_| {}, &AtomicBool::new(false)).unwrap();
        std::fs::remove_file(&to).unwrap();
        release.sha256 = "0".repeat(64);
        assert!(matches!(download(Goods::Texts, &release, &to, &|_| {}, &AtomicBool::new(false)), Err(Trouble::Failed(_))));
        assert!(!to.exists() && !part(&to).exists());
        // A file by hand
        import(Goods::Texts, &dir.join("made.sqlite"), &to, &|_| {}, &AtomicBool::new(false)).unwrap();
        assert!(to.exists());
        std::fs::write(dir.join("other"), "x").unwrap();
        assert!(import(Goods::Texts, &dir.join("other"), &to, &|_| {}, &AtomicBool::new(false)).is_err());
        assert!(to.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_release_says_what_it_is() {
        let r = Release { format: 1, made: "2027-01-01".into(), url: "https://x".into(), size: 7, sha256: "a".repeat(64) };
        assert_eq!(Release::parse(&r.to_json()), Some(r));
        assert_eq!(Release::parse("{}"), None);
    }
}
