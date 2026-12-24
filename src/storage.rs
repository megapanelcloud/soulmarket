//! The plugin's files: the players' accounts and the journal of trades.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use soulshale_plugin::scheduler;

use crate::logic::journal::{self, Line, Open};
use crate::logic::stats::Account;

const ACCOUNTS: &str = "accounts.json";
const JOURNAL: &str = "trades.log";

/// Players by their UUID in hex.
pub type Accounts = BTreeMap<String, Account>;

#[derive(Debug)]
pub struct Store {
    folder: PathBuf,
    accounts: Mutex<Accounts>,
    /// A background write is on its way and will take what is there then.
    queued: AtomicBool,
    /// Held while the accounts file is written.
    writing: Mutex<()>,
    journal: Mutex<File>,
    last_number: AtomicI64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes a file as a whole: the old or the new one, never a half.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(temporary, path)
}

fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl Store {
    /// Opens the folder and returns the trades the last run left open.
    pub fn open(folder: &Path) -> io::Result<(Store, Vec<Open>)> {
        fs::create_dir_all(folder)?;
        let path = folder.join(ACCOUNTS);
        let accounts = match read_optional(&path)? {
            None => Accounts::default(),
            // Better not to start than to write an empty file over a damaged one.
            Some(text) => serde_json::from_str(&text).map_err(io::Error::other)?,
        };
        let path = folder.join(JOURNAL);
        let open = journal::open_trades(&read_optional(&path)?.unwrap_or_default());
        let mut kept = String::new();
        for trade in &open {
            kept += &journal::line(&Line::Open(trade.clone()))?;
        }
        replace(&path, kept.as_bytes())?;
        let journal = OpenOptions::new().append(true).open(&path)?;
        let last = open.iter().map(|t| t.number).max().unwrap_or(0);
        let store = Store {
            folder: folder.to_owned(),
            accounts: Mutex::new(accounts),
            queued: AtomicBool::new(false),
            writing: Mutex::new(()),
            journal: Mutex::new(journal),
            last_number: AtomicI64::new(last),
        };
        Ok((store, open))
    }

    pub fn next_number(&self) -> i64 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        let last = self
            .last_number
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |last| {
                Some(journal::next_number(last, now))
            });
        journal::next_number(last.unwrap_or_else(|l| l), now)
    }

    /// Notes a line of the journal before anything else happens. It reaches the system at once,
    /// which a killed server keeps.
    pub fn note(&self, line: &Line) -> io::Result<()> {
        let text = journal::line(line)?;
        lock(&self.journal).write_all(text.as_bytes())
    }

    pub fn done(&self, number: i64) {
        if let Err(e) = self.note(&Line::Done(number)) {
            soulshale_plugin::error!("trade {number} could not be closed in the journal: {e}");
        }
    }

    /// Reads from the accounts.
    pub fn read<T>(&self, f: impl FnOnce(&Accounts) -> T) -> T {
        f(&lock(&self.accounts))
    }

    /// Changes the accounts and writes them in the background.
    pub fn update<T>(self: &Arc<Self>, f: impl FnOnce(&mut Accounts) -> T) -> T {
        let value = f(&mut lock(&self.accounts));
        if !self.queued.swap(true, Ordering::SeqCst) {
            let store = Arc::clone(self);
            if scheduler::run_async(move || store.save()).is_err() {
                self.save();
            }
        }
        value
    }

    /// Writes the accounts now.
    pub fn save(&self) {
        let _writing = lock(&self.writing);
        self.queued.store(false, Ordering::SeqCst);
        let bytes = serde_json::to_vec(&*lock(&self.accounts));
        let written = bytes
            .map_err(io::Error::other)
            .and_then(|b| replace(&self.folder.join(ACCOUNTS), &b));
        if let Err(e) = written {
            soulshale_plugin::error!("{ACCOUNTS} could not be written: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::journal::Move;

    #[test]
    fn open_trades_and_accounts_survive() {
        let folder = std::env::temp_dir().join(format!("soulmarket-test-{}", std::process::id()));
        let trade = Open {
            number: 7,
            client: "c".to_owned(),
            moves: vec![Move {
                from: Some("c".to_owned()),
                to: None,
                cents: 1,
            }],
            before: 1,
            paid: false,
            refund: false,
        };
        let (store, open) = Store::open(&folder).unwrap();
        assert!(open.is_empty());
        store.note(&Line::Open(trade.clone())).unwrap();
        lock(&store.accounts)
            .entry("a".to_owned())
            .or_default()
            .earned = 5;
        store.save();
        assert!(store.next_number() > 7);
        let (store, open) = Store::open(&folder).unwrap();
        assert_eq!(open, vec![trade]);
        assert_eq!(store.read(|a| a.get("a").map(|a| a.earned)), Some(5));
        store.done(7);
        assert!(Store::open(&folder).unwrap().1.is_empty());
        fs::remove_dir_all(folder).unwrap();
    }
}
