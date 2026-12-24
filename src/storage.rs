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
/// From this size on the journal is written anew with the open trades only.
const COMPACT_AT: usize = 64 * 1024;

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
    journal: Mutex<Journal>,
    last_number: AtomicI64,
}

/// The journal file and what it holds.
#[derive(Debug)]
struct Journal {
    path: PathBuf,
    file: File,
    size: usize,
    compact_at: usize,
    open: Vec<Open>,
    /// A write failed and may have left half a line.
    broken: bool,
}

impl Journal {
    /// Writes the file anew with the open trades and appends to that from now on.
    fn start(path: PathBuf, open: Vec<Open>) -> io::Result<Journal> {
        let kept = journal::rewrite(&open)?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, &kept)?;
        let file = OpenOptions::new().append(true).open(&temporary)?;
        fs::rename(&temporary, &path)?;
        Ok(Journal {
            path,
            file,
            size: kept.len(),
            // Many open trades must not make every line rewrite them.
            compact_at: COMPACT_AT.max(kept.len().saturating_mul(2)),
            open,
            broken: false,
        })
    }

    fn append(&mut self, line: &Line) -> io::Result<()> {
        let mut text = journal::line(line)?;
        // Ends what a failed write left, which would swallow this line.
        if self.broken {
            text.insert(0, '\n');
        }
        if let Err(e) = self.file.write_all(text.as_bytes()) {
            self.broken = true;
            return Err(e);
        }
        self.broken = false;
        journal::apply(&mut self.open, line.clone());
        self.size = self.size.saturating_add(text.len());
        if self.size > self.compact_at {
            match Journal::start(self.path.clone(), self.open.clone()) {
                Ok(anew) => *self = anew,
                // The line is written; the old file stays in use.
                Err(e) => soulshale_plugin::warn!("{JOURNAL} could not be shortened: {e}"),
            }
        }
        Ok(())
    }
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

fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The accounts of the file. They only count shops and earnings, while the shops are on their
/// signs: a damaged file is put aside, so the plugin starts and keeps protecting them.
fn read_accounts(path: &Path) -> io::Result<Accounts> {
    let read = read_optional(path).and_then(|bytes| match bytes {
        None => Ok(Accounts::default()),
        Some(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
    });
    read.or_else(|why| {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let aside = path.with_extension(format!("json.broken-{seconds}"));
        fs::rename(path, &aside)?;
        soulshale_plugin::error!(
            "{ACCOUNTS} cannot be read ({why}). It is now {}; shop counts, earnings and fee \
             refunds of existing shops start from nothing. Repair it and put it back while the \
             server is stopped.",
            aside.display()
        );
        Ok(Accounts::default())
    })
}

impl Store {
    /// Opens the folder and returns the trades the last run left open.
    pub fn open(folder: &Path) -> io::Result<(Store, Vec<Open>)> {
        fs::create_dir_all(folder)?;
        let accounts = read_accounts(&folder.join(ACCOUNTS))?;
        let path = folder.join(JOURNAL);
        let bytes = read_optional(&path)?.unwrap_or_default();
        let open = journal::open_trades(&String::from_utf8_lossy(&bytes));
        let journal = Journal::start(path, open.clone())?;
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
        lock(&self.journal).append(line)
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

    #[test]
    fn a_line_after_a_failed_write_stands_on_its_own() {
        let folder = folder("halfline");
        let (store, _) = Store::open(&folder).unwrap();
        let path = folder.join(JOURNAL);
        // What a full disk leaves behind: part of a line, and an error.
        lock(&store.journal)
            .file
            .write_all(b"{\"Open\":{\"numb")
            .unwrap();
        lock(&store.journal).broken = true;
        let trade = Open {
            number: 3,
            client: "c".to_owned(),
            moves: Vec::new(),
            before: 0,
            paid: false,
            refund: false,
        };
        store.note(&Line::Open(trade.clone())).unwrap();
        let text = fs::read_to_string(path).unwrap();
        assert_eq!(journal::open_trades(&text), vec![trade]);
        fs::remove_dir_all(folder).unwrap();
    }

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("soulmarket-{name}-{}", std::process::id()))
    }

    #[test]
    fn a_damaged_accounts_file_is_put_aside() {
        let folder = folder("broken");
        fs::create_dir_all(&folder).unwrap();
        for damaged in [&b"{\"a\": tru"[..], &[0xff, 0x00]] {
            fs::write(folder.join(ACCOUNTS), damaged).unwrap();
            let (store, _) = Store::open(&folder).unwrap();
            assert_eq!(store.read(BTreeMap::len), 0);
            assert!(!folder.join(ACCOUNTS).exists());
        }
        let aside = fs::read_dir(&folder).unwrap().flatten();
        let broken = aside.filter(|f| f.file_name().to_string_lossy().contains(".broken-"));
        assert!(broken.count() >= 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_journal_stays_short_and_keeps_what_is_open() {
        let folder = folder("journal");
        let (store, _) = Store::open(&folder).unwrap();
        let trade = |number| Open {
            number,
            client: "c".to_owned(),
            moves: Vec::new(),
            before: 0,
            paid: false,
            refund: false,
        };
        store.note(&Line::Open(trade(1))).unwrap();
        for number in 2..3000 {
            store.note(&Line::Open(trade(number))).unwrap();
            store.done(number);
        }
        let size = fs::metadata(folder.join(JOURNAL)).unwrap().len();
        assert!(size <= COMPACT_AT as u64 + 100, "{size}");
        assert_eq!(Store::open(&folder).unwrap().1, vec![trade(1)]);
        fs::remove_dir_all(folder).unwrap();
    }
}
