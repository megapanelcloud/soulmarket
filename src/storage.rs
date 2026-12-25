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
    /// The last write of the accounts failed.
    unsaved: AtomicBool,
    /// Held while the accounts file is written.
    writing: Mutex<()>,
    /// `None` while the files cannot be read; nothing is written over them then.
    journal: Mutex<Option<Journal>>,
    /// The journal could not be used the last time, which the log says once.
    failing: AtomicBool,
    last_number: AtomicI64,
}

/// The journal file and what it holds.
#[derive(Debug)]
struct Journal {
    path: PathBuf,
    /// `None` after a failed write: the file is written anew before the next line.
    file: Option<File>,
    size: usize,
    compact_at: usize,
    open: Vec<Open>,
}

impl Journal {
    fn read(path: PathBuf) -> io::Result<Journal> {
        let bytes = read_optional(&path)?.unwrap_or_default();
        Ok(Journal {
            open: journal::open_trades(&String::from_utf8_lossy(&bytes)),
            path,
            file: None,
            size: 0,
            compact_at: COMPACT_AT,
        })
    }

    /// Writes the file anew with the open trades and appends to that from now on.
    fn renew(&mut self) -> io::Result<()> {
        // The empty line makes a full disk fail here and not at the first trade.
        let kept = journal::rewrite(&self.open)? + "\n";
        let temporary = self.path.with_extension("tmp");
        fs::write(&temporary, &kept)?;
        let file = OpenOptions::new().append(true).open(&temporary)?;
        fs::rename(&temporary, &self.path)?;
        self.file = Some(file);
        self.size = kept.len();
        // Many open trades must not make every line rewrite them.
        self.compact_at = COMPACT_AT.max(kept.len().saturating_mul(2));
        Ok(())
    }

    fn append(&mut self, text: &str) -> io::Result<()> {
        if self.file.is_none() {
            self.renew()?;
        }
        let Some(file) = &mut self.file else {
            return Err(io::Error::other("the file is not open"));
        };
        if let Err(e) = file.write_all(text.as_bytes()) {
            // Half a line could read as a whole one later.
            let _ = file.set_len(self.size as u64);
            self.file = None;
            return Err(e);
        }
        self.size = self.size.saturating_add(text.len());
        Ok(())
    }

    fn note(&mut self, line: &Line) -> io::Result<()> {
        self.append(&journal::line(line)?)?;
        journal::apply(&mut self.open, line.clone());
        self.shorten();
        Ok(())
    }

    /// Writes a long file anew. What was appended is written either way.
    fn shorten(&mut self) {
        if self.size > self.compact_at
            && let Err(e) = self.renew()
        {
            // The old file stays in use; the next try comes when it has grown again.
            self.compact_at = self.size.saturating_add(COMPACT_AT);
            soulshale_plugin::warn!("{JOURNAL} could not be shortened: {e}");
        }
    }

    /// Takes a line the file does not have; the next write puts it there.
    fn remember(&mut self, line: Line) {
        journal::apply(&mut self.open, line);
        self.file = None;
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
    /// Opens the folder and returns the trades the last run left open. It never fails: what
    /// cannot be read or written is tried again by [`Store::read_files`] and the next write.
    pub fn open(folder: &Path) -> (Store, Vec<Open>) {
        let store = Store {
            folder: folder.to_owned(),
            accounts: Mutex::default(),
            queued: AtomicBool::new(false),
            unsaved: AtomicBool::new(false),
            writing: Mutex::new(()),
            journal: Mutex::new(None),
            failing: AtomicBool::new(false),
            last_number: AtomicI64::new(0),
        };
        let open = store.read_files().unwrap_or_default();
        // Says in the log why nothing can be traded.
        let _ = store.writable();
        (store, open)
    }

    /// Reads the files if that has not worked yet. `Some`: they were read now, and these trades
    /// are open.
    pub fn read_files(&self) -> Option<Vec<Open>> {
        if lock(&self.journal).is_some() {
            return None;
        }
        // A missing folder shows below.
        let _ = fs::create_dir_all(&self.folder);
        let read = read_accounts(&self.folder.join(ACCOUNTS))
            .and_then(|a| Ok((a, Journal::read(self.folder.join(JOURNAL))?)));
        match read {
            Ok((accounts, journal)) => {
                let mut slot = lock(&self.journal);
                if slot.is_some() {
                    return None;
                }
                let open = journal.open.clone();
                let last = open.iter().map(|t| t.number).max().unwrap_or(0);
                self.last_number.fetch_max(last, Ordering::SeqCst);
                *lock(&self.accounts) = accounts;
                *slot = Some(journal);
                Some(open)
            }
            Err(e) => {
                let _ = self.said::<()>(Err(e));
                None
            }
        }
    }

    /// Logs once when the journal stops working and once when it works again.
    fn said<T>(&self, result: io::Result<T>) -> io::Result<T> {
        match &result {
            Err(e) if !self.failing.swap(true, Ordering::SeqCst) => soulshale_plugin::error!(
                "{JOURNAL} cannot be used ({e}): shops stay protected, but nothing is traded and \
                 no shop is made until it can be. Check the free space and the rights of {}.",
                self.folder.display()
            ),
            Ok(_) if self.failing.swap(false, Ordering::SeqCst) => {
                soulshale_plugin::info!("{JOURNAL} can be written again, trading is on");
            }
            _ => {}
        }
        result
    }

    /// Whether the journal could not be used the last time.
    pub fn failing(&self) -> bool {
        self.failing.load(Ordering::SeqCst)
    }

    fn write(&self, f: impl FnOnce(&mut Journal) -> io::Result<()>) -> io::Result<()> {
        let written = match lock(&self.journal).as_mut() {
            Some(journal) => f(journal),
            None => Err(io::Error::other("it could not be read")),
        };
        self.said(written)
    }

    /// Tries a write: an empty line, which means nothing.
    pub fn writable(&self) -> io::Result<()> {
        self.write(|journal| {
            journal.append("\n")?;
            journal.shorten();
            Ok(())
        })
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

    /// Notes a line of the journal before anything else happens: on an error nothing may follow
    /// from it. It reaches the system at once, which a killed server keeps.
    pub fn note(&self, line: &Line) -> io::Result<()> {
        self.write(|journal| journal.note(line))
    }

    /// Notes what has happened anyway and moves no money. When the file cannot be written now,
    /// the next write puts it there.
    pub fn record(&self, line: Line) {
        if self.note(&line).is_err()
            && let Some(journal) = lock(&self.journal).as_mut()
        {
            journal.remember(line);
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
        // Never write over a file that could not be read.
        if lock(&self.journal).is_none() {
            return;
        }
        let bytes = serde_json::to_vec(&*lock(&self.accounts));
        let written = bytes
            .map_err(io::Error::other)
            .and_then(|b| replace(&self.folder.join(ACCOUNTS), &b));
        match written {
            Err(e) if !self.unsaved.swap(true, Ordering::SeqCst) => soulshale_plugin::error!(
                "{ACCOUNTS} could not be written ({e}): nothing is traded and no shop is made \
                 until it can be. Check the free space and the rights of {}.",
                self.folder.display()
            ),
            Ok(()) if self.unsaved.swap(false, Ordering::SeqCst) => {
                soulshale_plugin::info!("{ACCOUNTS} can be written again");
            }
            _ => {}
        }
    }

    /// Whether the accounts can be written: after a failure it is tried again here.
    pub fn accounts_writable(&self) -> bool {
        if self.unsaved.load(Ordering::SeqCst) {
            self.save();
        }
        !self.unsaved.load(Ordering::SeqCst)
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
            undone: false,
        };
        let (store, open) = Store::open(&folder);
        assert!(open.is_empty());
        store.note(&Line::Open(trade.clone())).unwrap();
        lock(&store.accounts)
            .entry("a".to_owned())
            .or_default()
            .earned = 5;
        store.save();
        assert!(store.next_number() > 7);
        let (store, open) = Store::open(&folder);
        assert_eq!(open, vec![trade]);
        assert_eq!(store.read(|a| a.get("a").map(|a| a.earned)), Some(5));
        store.record(Line::Done(7));
        assert!(Store::open(&folder).1.is_empty());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_line_after_a_failed_write_stands_on_its_own() {
        let folder = folder("halfline");
        let (store, _) = Store::open(&folder);
        let path = folder.join(JOURNAL);
        // What a full disk leaves behind: part of a line, and an error.
        if let Some(journal) = lock(&store.journal).as_mut() {
            let file = journal.file.as_mut().unwrap();
            file.write_all(b"{\"Open\":{\"numb").unwrap();
            journal.file = None;
        }
        let trade = Open {
            number: 3,
            client: "c".to_owned(),
            moves: Vec::new(),
            before: 0,
            paid: false,
            refund: false,
            undone: false,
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
            let (store, _) = Store::open(&folder);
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
        let (store, _) = Store::open(&folder);
        let trade = |number| Open {
            number,
            client: "c".to_owned(),
            moves: Vec::new(),
            before: 0,
            paid: false,
            refund: false,
            undone: false,
        };
        store.note(&Line::Open(trade(1))).unwrap();
        for number in 2..3000 {
            store.note(&Line::Open(trade(number))).unwrap();
            store.record(Line::Done(number));
        }
        let size = fs::metadata(folder.join(JOURNAL)).unwrap().len();
        assert!(size <= COMPACT_AT as u64 + 100, "{size}");
        assert_eq!(Store::open(&folder).1, vec![trade(1)]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn accounts_that_cannot_be_written_are_noticed_until_they_can() {
        let folder = folder("accounts");
        let (store, _) = Store::open(&folder);
        assert!(store.accounts_writable());
        // A folder where the new file is written first.
        let blocker = folder.join("accounts.tmp");
        fs::create_dir(&blocker).unwrap();
        store.save();
        assert!(!store.accounts_writable());
        fs::remove_dir(blocker).unwrap();
        assert!(store.accounts_writable());
        fs::remove_dir_all(folder).unwrap();
    }

    fn open_trade(number: i64) -> Open {
        Open {
            number,
            client: "c".to_owned(),
            moves: Vec::new(),
            before: 0,
            paid: true,
            refund: true,
            undone: true,
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_written_opens_and_works_once_it_can() {
        use std::os::unix::fs::PermissionsExt;

        let folder = folder("readonly");
        let (store, _) = Store::open(&folder);
        store.note(&Line::Open(open_trade(1))).unwrap();
        let rights = |mode| {
            fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
        };
        rights(0o500);
        // Root writes anyway.
        let guarded = fs::write(folder.join("probe"), b"").is_err();
        let (store, open) = Store::open(&folder);
        assert_eq!(open, vec![open_trade(1)]);
        if guarded {
            assert!(store.failing() && store.writable().is_err());
            assert!(store.note(&Line::Done(1)).is_err());
            // Kept for the next write.
            store.record(Line::Open(open_trade(2)));
        } else {
            store.record(Line::Open(open_trade(2)));
        }
        rights(0o700);
        store.writable().unwrap();
        assert!(!store.failing());
        assert_eq!(Store::open(&folder).1, vec![open_trade(1), open_trade(2)]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn files_that_cannot_be_read_are_read_later() {
        let folder = folder("unreadable");
        // A folder where the journal belongs cannot be read as a file.
        fs::create_dir_all(folder.join(JOURNAL)).unwrap();
        fs::write(folder.join(ACCOUNTS), b"{}").unwrap();
        let (store, open) = Store::open(&folder);
        assert!(open.is_empty() && store.failing());
        assert!(store.note(&Line::Open(open_trade(1))).is_err());
        store.save();
        fs::remove_dir(folder.join(JOURNAL)).unwrap();
        let line = journal::line(&Line::Open(open_trade(1))).unwrap();
        fs::write(folder.join(JOURNAL), line).unwrap();
        assert_eq!(store.read_files(), Some(vec![open_trade(1)]));
        assert_eq!(store.read_files(), None);
        store.writable().unwrap();
        fs::remove_dir_all(folder).unwrap();
    }
}
