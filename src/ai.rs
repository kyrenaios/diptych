//! Answers about a passage, by aidict's route: the models of the `agy` CLI,
//! and the latest of Claude through `claude`, with the accounts signed in to them.

use crate::parse::{Bit, Page, Row};
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub name: String,
}

impl Model {
    fn new(id: &str, name: &str) -> Model {
        Model { id: id.into(), name: name.into() }
    }

    /// One that runs other agents: not for a question on a passage.
    pub fn orchestrator(&self) -> bool {
        self.id.contains("orchestrator") || self.name.to_lowercase().contains("orchestrator")
    }
}

/// The names the claude CLI has for the latest models of each kind. All the
/// others run through agy.
const CLAUDE: &[(&str, &str)] =
    &[("opus", "Claude Opus (claude)"), ("sonnet", "Claude Sonnet (claude)"), ("haiku", "Claude Haiku (claude)")];

fn cache() -> std::path::PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"))
        .join("diptych/models")
}

/// The models in what `agy models` prints: "id<TAB>name" lines.
fn parse_models(text: &str) -> Vec<Model> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, name)| Model::new(id.trim(), name.trim()))
        .filter(|m| !m.id.is_empty() && !m.id.contains(' '))
        .collect()
}

fn with_claude(mut models: Vec<Model>) -> Vec<Model> {
    models.extend(CLAUDE.iter().map(|(id, name)| Model::new(id, name)));
    models
}

/// The models as agy last gave them.
pub fn known_models() -> Vec<Model> {
    let models = parse_models(&std::fs::read_to_string(cache()).unwrap_or_default());
    if models.is_empty() {
        return with_claude(vec![Model::new("gemini-4-hydrogen-low", "Gemini Hydrogen (Low)")]);
    }
    with_claude(models)
}

/// Ask agy for its models of now, and keep them for the next time.
pub fn fetch_models() -> Result<Vec<Model>, String> {
    let mut command = Command::new("agy");
    command.arg("models").current_dir(std::env::temp_dir());
    let (_, out, err) = run(command, None, &Arc::default())?;
    let models = parse_models(&out);
    if models.is_empty() {
        return Err(format!("agy models: {}", err.trim()));
    }
    let path = cache();
    let _ = path.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(&path, &out);
    Ok(with_claude(models))
}

pub const MODES: &[(&str, &str)] = &[
    ("Q&A", "Answer concisely, in a short paragraph or two."),
    ("Study", "Explain for a student: accessible, with the background needed, quoting key words of the original with a translation."),
    ("Research", "Answer as a philologist: grammar, word choice, textual and interpretive questions, quoting the original."),
    ("Conversation", "Answer in the voice of the passage's author or speaker, staying within what the passage says."),
];

fn tagged(row: &Row) -> String {
    let side = |bits: &[Bit]| {
        bits.iter()
            .map(|b| match b {
                Bit::Marker(m) => format!("[{m}] "),
                Bit::Text(t) => t.clone(),
                Bit::Note(_) => String::new(),
            })
            .collect::<String>()
    };
    format!("{}\n  = {}\n", side(&row.source).trim(), side(&row.translation).trim())
}

/// The instructions and the input for a question about `page`. `earlier` are
/// the questions and answers before it.
pub fn prompt(page: &Page, mode: usize, earlier: &[(String, String)], question: &str) -> (String, String) {
    let system = format!(
        "You help a reader of the Greek and Latin classics with the passage below, from {}, {}. \
         Each line of the original is followed by an AI translation, which may be wrong: trust the original. \
         Rest every claim about the text on the passage, and cite the place in square brackets right after it, \
         exactly as the passage numbers it, e.g. [{}]. Never cite a number that is not there. \
         If the passage does not answer the question, say so before drawing on general knowledge. \
         Put every Greek or Latin word or phrase of the original that you quote between backticks, e.g. `λόγος` or `arma virumque`, \
         and nothing else: no translations, terms or citations. \
         Answer in the language of the question, in light Markdown, without tables. \
         Only if the reader asks for notes or annotations on the text, end with them in a block that opens with {} on a line of its own \
         and closes with ```, holding a JSON array of objects: {{\"place\": the number of the line, \"quote\": the words it is about, copied \
         exactly from that one line, or \"\" for the whole line, \"note\": the note itself, short}}. Then do not repeat the notes \
         in the answer: say in a sentence what they cover. {}",
        page.author,
        page.title,
        page.rows.iter().flat_map(Row::markers).next().unwrap_or("1.1"),
        crate::notes::FENCE,
        MODES[mode.min(MODES.len() - 1)].1,
    );
    let mut input = String::from("<passage>\n");
    page.rows.iter().for_each(|r| input.push_str(&tagged(r)));
    input.push_str("</passage>\n\n");
    for (q, a) in earlier {
        input.push_str(&format!("Reader: {q}\n\nYou: {a}\n\n"));
    }
    input.push_str(&format!("Reader: {question}"));
    (system, input)
}

pub fn ask(model: &str, system: &str, input: &str, stop: &Arc<AtomicBool>) -> Result<String, String> {
    if !CLAUDE.iter().any(|c| c.0 == model) {
        agy(model, system, input, stop)
    } else {
        let mut command = Command::new("claude");
        command.args([
            "-p", "--model", model, "--tools", "", "--allowedTools", "", "--no-session-persistence",
            "--strict-mcp-config", "--setting-sources", "", "--system-prompt", system,
        ]);
        command.current_dir(std::env::temp_dir());
        let (ok, out, err) = run(command, Some(input.into()), stop)?;
        if ok { Ok(out.trim().into()) } else { Err(format!("{}\n{}", err.trim(), out.trim()).trim().into()) }
    }
}

fn agy(model: &str, system: &str, input: &str, stop: &Arc<AtomicBool>) -> Result<String, String> {
    // agy is an agent: plan mode, from an empty folder, keeps it to answering
    let work = std::env::temp_dir().join(format!("diptych.{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let prompt = format!("{system}\n\nDo not use any tools: answer directly from the text below.\n\n{input}");
    let mut command = Command::new("agy");
    command
        .args(["--model", model, "--output-format", "json", "--mode", "plan", "--print-timeout", "3m", "-p", &prompt])
        .current_dir(&work);
    let result = run(command, None, stop);
    let _ = std::fs::remove_dir(&work);
    let (_, out, err) = result?;
    let reply: serde_json::Value = serde_json::from_str(out.trim())
        .map_err(|_| if err.trim().is_empty() { out.trim().to_string() } else { err.trim().to_string() })?;
    if let Some(id) = reply["conversation_id"].as_str() {
        let _ = Command::new("agy")
            .args(["conversations", "clean", "-y", id])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    match (reply["status"].as_str(), reply["response"].as_str()) {
        (Some("SUCCESS"), Some(text)) => Ok(text.trim().into()),
        _ => Err(format!("{}\n{}", err.trim(), out.trim()).trim().into()),
    }
}

/// Run `command` until it ends or `stop` is set: then its whole process
/// group is stopped.
fn run(mut command: Command, stdin: Option<String>, stop: &Arc<AtomicBool>) -> Result<(bool, String, String), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .process_group(0)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        thread::spawn(move || pipe.write_all(text.as_bytes()));
    }
    fn read(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    }
    let (out, err) = (read(child.stdout.take()), read(child.stderr.take()));
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if stop.load(Ordering::Relaxed) {
            let _ = Command::new("kill").args(["-TERM", "--", &format!("-{}", child.id())]).status();
            let _ = child.wait();
            return Err("Stopped.".into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    Ok((status.success(), out.join().unwrap_or_default(), err.join().unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_numbers_the_passage() {
        let page = Page::parse(include_str!("../tests/fixtures/iliad-7.html")).unwrap();
        let (system, input) = prompt(&page, 0, &[("a".into(), "b".into())], "Who?");
        assert!(system.contains("Homer, Iliad") && system.contains("[7.140]"));
        assert!(input.contains("[7.141] ἀλλὰ σιδηρείῃ"));
        assert!(input.ends_with("Reader: a\n\nYou: b\n\nReader: Who?"));
    }

    #[test]
    fn reads_the_models_of_agy() {
        let models = parse_models(
            "Fetching available models...\ngemini-4-neon-high\tGemini Neon (High)\n\
             gemini-pro-orchestrator\tOrchestrator (Carbon)\nclaude-opus-5-5-low\tClaude Opus 5.5 (Low)\n",
        );
        assert_eq!(models.len(), 3);
        assert_eq!(models[0], Model::new("gemini-4-neon-high", "Gemini Neon (High)"));
        assert_eq!(models.iter().filter(|m| m.orchestrator()).count(), 1);
        assert!(parse_models("Error: Please sign in").is_empty());
    }

    #[test]
    fn a_running_command_can_be_stopped() {
        let stop = Arc::new(AtomicBool::new(true));
        let mut command = Command::new("sleep");
        command.arg("30");
        let start = std::time::Instant::now();
        assert_eq!(run(command, None, &stop), Err("Stopped.".into()));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_missing_program_says_so() {
        let e = run(Command::new("diptych-none"), None, &Arc::default()).unwrap_err();
        assert!(e.contains("cannot run diptych-none"));
    }
}
