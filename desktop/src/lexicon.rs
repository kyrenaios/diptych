//! Installing the dictionaries: P. J. Heslin's archive for Diogenes, unpacked
//! by `tar`, and made into a database.

use diptych_core::dictionary::{self, FILES};
use diptych_core::store;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DATA: &str = "https://raw.githubusercontent.com/pjheslin/diogenes-prebuilt-data/master/prebuilt-data.tar.xz";

pub fn path() -> PathBuf {
    store::default_path().with_file_name("dictionary.sqlite")
}

/// Download the dictionaries and build the database at `to`. `say` is told
/// how it goes.
pub fn install(to: &Path, say: impl Fn(&str)) -> Result<(), String> {
    let work = to.with_extension("work");
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = download(&work, &say).and_then(|()| dictionary::build(&work, to, &say));
    // Only what was unpacked here
    for (_, forms, lexicon) in FILES {
        let _ = std::fs::remove_file(work.join(forms));
        let _ = std::fs::remove_file(work.join(lexicon));
    }
    let _ = std::fs::remove_dir(&work);
    result
}

fn download(work: &Path, say: &impl Fn(&str)) -> Result<(), String> {
    say("Downloading…");
    let mut response = ureq::get(DATA).header("User-Agent", "offline-text-reader/0.1").call().map_err(|e| e.to_string())?;
    let mut tar = Command::new("tar")
        .args(["-xJ", "--strip-components=2", "--no-same-owner", "--no-same-permissions", "-C"])
        .arg(work)
        .args(FILES.iter().flat_map(|f| [f.1, f.2]).map(|f| format!("dependencies/data/{f}")))
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run tar: {e}"))?;
    let mut pipe = tar.stdin.take().ok_or("tar has no input")?;
    let mut body = response.body_mut().with_config().limit(300 << 20).reader();
    let mut chunk = vec![0; 1 << 16];
    let (mut sum, mut told) = (0, 0);
    loop {
        let n = body.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        pipe.write_all(&chunk[..n]).map_err(|e| format!("tar: {e}"))?;
        sum += n;
        if sum >> 20 != told {
            told = sum >> 20;
            say(&format!("Downloading… {told} of 55 MB"));
        }
    }
    drop(pipe);
    let status = tar.wait().map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| "the archive could not be unpacked".into())
}
