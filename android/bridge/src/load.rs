//! Getting the files: by download, or from one that the reader has.

use diptych_core::fetch::{self, Trouble};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(uniffi::Enum, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goods {
    Texts,
    Dictionaries,
}

impl From<Goods> for fetch::Goods {
    fn from(goods: Goods) -> Self {
        match goods {
            Goods::Texts => fetch::Goods::Texts,
            Goods::Dictionaries => fetch::Goods::Dictionaries,
        }
    }
}

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum Hitch {
    /// By the reader: what is there stays, to go on with.
    Stopped(String),
    /// To be tried again later.
    Offline(String),
    /// Trying again is of no use.
    Failed(String),
}

impl std::fmt::Display for Hitch {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (Hitch::Stopped(why) | Hitch::Offline(why) | Hitch::Failed(why)) = self;
        f.write_str(why)
    }
}

impl std::error::Error for Hitch {}

impl From<Trouble> for Hitch {
    fn from(t: Trouble) -> Hitch {
        let why = t.to_string();
        match t {
            Trouble::Stopped => Hitch::Stopped(why),
            Trouble::Offline(_) => Hitch::Offline(why),
            Trouble::Failed(_) => Hitch::Failed(why),
        }
    }
}

/// A file that can be fetched.
#[derive(uniffi::Record, Debug, Clone)]
pub struct Release {
    pub format: i64,
    /// The day it was made.
    pub made: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

impl From<fetch::Release> for Release {
    fn from(r: fetch::Release) -> Release {
        Release { format: r.format, made: r.made, url: r.url, size: r.size, sha256: r.sha256 }
    }
}

impl From<Release> for fetch::Release {
    fn from(r: Release) -> fetch::Release {
        fetch::Release { format: r.format, made: r.made, url: r.url, size: r.size, sha256: r.sha256 }
    }
}

/// Is told how much is there.
#[uniffi::export(with_foreign)]
pub trait Watcher: Send + Sync {
    fn there(&self, bytes: u64);
}

/// The file of one kind, and where it is to be.
#[derive(uniffi::Object)]
pub struct Loader {
    goods: fetch::Goods,
    to: PathBuf,
    stop: AtomicBool,
}

#[uniffi::export]
impl Loader {
    #[uniffi::constructor]
    pub fn new(goods: Goods, to: &str) -> Arc<Self> {
        Arc::new(Loader { goods: goods.into(), to: to.into(), stop: AtomicBool::new(false) })
    }

    /// What the latest file is; from another address for tests.
    pub fn latest(&self, url: Option<String>) -> Result<Release, Hitch> {
        Ok(fetch::latest(self.goods, url.as_deref().unwrap_or(self.goods.latest()))?.into())
    }

    /// How much of it is here already.
    pub fn begun(&self, release: Release) -> u64 {
        fetch::begun(&release.into(), &self.to)
    }

    /// Fetch what is missing, and put the file in its place once it is checked.
    pub fn download(&self, release: Release, watcher: Arc<dyn Watcher>) -> Result<(), Hitch> {
        self.stop.store(false, Ordering::Relaxed);
        Ok(fetch::download(self.goods, &release.into(), &self.to, &|bytes| watcher.there(bytes), &self.stop)?)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Forget a download that was begun.
    pub fn discard(&self) {
        fetch::discard(&self.to);
    }

    /// Check a copy of the reader's file, and put it in its place. It has to be
    /// in the same folder; if it is not what it should be, it is left there.
    pub fn settle(&self, copy: &str) -> Result<(), Hitch> {
        Ok(fetch::settle(self.goods, Path::new(copy), &self.to)?)
    }
}
