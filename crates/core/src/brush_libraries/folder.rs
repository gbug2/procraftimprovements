//! The brush libraries kept in a folder picked outside the app, both ways: each library one library
//! file there (`<its name>.brushlibrary`, the file Share makes), written again once it changed here,
//! and a file that changed there, or a new one, brought in. A folder a sync app keeps in step
//! carries the brushes between devices so, and a library file put there by hand comes in too.
//!
//! It runs while no artwork is open (the gallery shows), on a session of its own, so it never takes
//! the GPU or the brushes from someone painting; an artwork opening stops it ([`BrushFolderSync`]),
//! and the next run goes on from what was noted ([`Notes`]).
//!
//! What it never does:
//! - write over a file it didn't write, or one that changed since: a library changed both here and
//!   there is kept twice, the file's beside it as a library of its own;
//! - take a file away: a library deleted here leaves its file there (and doesn't come back from it
//!   unless that file changes), and a file taken away there leaves the library here;
//! - write the library as it ships while nothing in it was changed: every device has it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::{Entry, NEW_NAME, files, libraries_in, unique_in};
use crate::CanvasSession;
use crate::brush_files::{BrushFileReading, BrushFileWriting, ReadBrushes, read_brushes_from};
use crate::brush_library::{IMPORTED_ICON, LibrarySet, Slot, library_writes, next_number, stamp};
use crate::folders::{FolderAccess, FolderEntry, FolderError};

/// Where what was written to the folder and read from it is noted, in the brushes' folder.
const NOTES_FILE: &str = "library-folder.json";
/// The extension of the files kept there.
const EXTENSION: &str = procraft_engine::brushlibrary::EXTENSION;
/// What can't be in a file's name on one system or another a folder is carried to.
const NOT_IN_NAMES: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// The most of a library's name its file takes, characters.
const NAME_MOST: usize = 100;

/// The library file being written and the one being read, to be stopped with the sync.
type UnderWay = (Option<Arc<BrushFileWriting>>, Option<Arc<BrushFileReading>>);

/// A run of [`sync_brush_folder`], to stop it from another thread.
#[derive(uniffi::Object, Default)]
pub struct BrushFolderSync {
    stop: AtomicBool,
    /// The library file being written and the one being read now, each stopped between two brushes.
    now: Mutex<UnderWay>,
}

#[uniffi::export]
impl BrushFolderSync {
    #[uniffi::constructor]
    pub fn new() -> Arc<BrushFolderSync> {
        Arc::new(BrushFolderSync::default())
    }

    /// Stops the run before its next brush: what is under way is left out, for the next run.
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(writing) = &now.0 {
            writing.cancel();
        }
        if let Some(reading) = &now.1 {
            reading.cancel();
        }
    }

    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

impl BrushFolderSync {
    /// `work` with a writing this run's [`Self::cancel`] stops.
    fn writing<T>(&self, work: impl FnOnce(Arc<BrushFileWriting>) -> T) -> T {
        let writing = BrushFileWriting::new();
        self.now.lock().unwrap_or_else(PoisonError::into_inner).0 = Some(Arc::clone(&writing));
        // (cancelled just before it was put there)
        if self.cancelled() {
            writing.cancel();
        }
        let done = work(writing);
        self.now.lock().unwrap_or_else(PoisonError::into_inner).0 = None;
        done
    }

    /// `work` with a reading this run's [`Self::cancel`] stops.
    fn reading<T>(&self, work: impl FnOnce(&BrushFileReading) -> T) -> T {
        let reading = BrushFileReading::new();
        self.now.lock().unwrap_or_else(PoisonError::into_inner).1 = Some(Arc::clone(&reading));
        if self.cancelled() {
            reading.cancel();
        }
        let done = work(&reading);
        self.now.lock().unwrap_or_else(PoisonError::into_inner).1 = None;
        done
    }
}

/// What a run of [`sync_brush_folder`] came to.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct BrushFolderDone {
    /// Libraries written to the folder.
    pub written: u32,
    /// Libraries brought up to date from it.
    pub updated: u32,
    /// Libraries new from it, one changed on both sides among them.
    pub added: u32,
    /// Files that couldn't be read, or libraries that couldn't be written (tried again next time,
    /// a file only once it changed).
    pub failed: u32,
    /// The folder can't be reached: it is gone, or the app's permission to it was taken back.
    pub unreachable: bool,
}

/// What is noted of a file in the folder.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Note {
    /// As it was last written or read: its size, when it changed, and what it holds (its SHA-256),
    /// so that a sync app giving it another time isn't a change.
    size: u64,
    modified_ms: i64,
    #[serde(default)]
    hash: String,
    /// The library it is, by id; none if it is no library here (deleted here, or it can't be read).
    #[serde(default)]
    library: Option<String>,
    /// What that library was called then, and what it held (see [`Told`]).
    #[serde(default)]
    named: String,
    #[serde(default)]
    told: Option<Told>,
    /// It couldn't be read as it is now (half of it there yet, say): its library waits for it to
    /// change, or to go, and isn't written over it.
    #[serde(default)]
    unread: bool,
}

impl Note {
    fn is(&self, file: &FolderEntry) -> bool {
        self.size == file.size && self.modified_ms == file.modified_ms
    }

    fn see(&mut self, file: &FolderEntry) {
        (self.size, self.modified_ms) = (file.size, file.modified_ms);
    }
}

/// What a library held: its sets' file's size and time (quick to look at), and what tells its
/// brushes apart from any others (looked at only when those changed).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Told {
    size: u64,
    modified_ns: u64,
    holds: u64,
}

/// What the app wrote to the folder and read from it, by file name. Another folder starts afresh.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Notes {
    location: String,
    #[serde(default)]
    files: BTreeMap<String, Note>,
    /// The libraries as they ship, seen unchanged: what they held then.
    #[serde(default)]
    as_shipped: BTreeMap<String, Told>,
    /// The files noted in the folder picked before this one: the same file here is the same library
    /// (the folder moved, or its files copied to another).
    #[serde(default)]
    earlier: Vec<Note>,
}

impl Notes {
    /// Those kept in `dir` for the folder at `location`; none that read, every file there is the
    /// folder's own (so nothing is written over).
    fn read(dir: &Path, location: &str) -> Notes {
        let kept = std::fs::read(dir.join(NOTES_FILE)).ok().and_then(|b| serde_json::from_slice::<Notes>(&b).ok());
        let Some(kept) = kept else { return Notes { location: location.to_owned(), ..Notes::default() } };
        if kept.location == location {
            return kept;
        }
        let earlier = kept.files.into_values().chain(kept.earlier).filter(|n| n.library.is_some()).collect();
        Notes { location: location.to_owned(), files: BTreeMap::new(), as_shipped: kept.as_shipped, earlier }
    }

    fn keep(&self, dir: &Path) -> bool {
        super::write(&dir.join(NOTES_FILE), &serde_json::to_string(self).unwrap_or_default())
    }

    /// The file library `id` is, by name.
    fn file_of(&self, id: &str) -> Option<String> {
        self.files.iter().find(|(_, n)| n.library.as_deref() == Some(id)).map(|(name, _)| name.clone())
    }

    /// A name for a file of the library called `library` that nothing in `listing` or here has
    /// (names alike but for case are one, as most folders take them), but `own`, its file now.
    fn free_name(&self, listing: &[FolderEntry], library: &str, own: Option<&str>) -> String {
        let taken = |name: &str| {
            let same = |other: &str| own != Some(other) && other.to_lowercase() == name.to_lowercase();
            listing.iter().any(|e| same(&e.name)) || self.files.keys().any(|k| same(k))
        };
        let base = file_base(library);
        let first = format!("{base}.{EXTENSION}");
        if !taken(&first) {
            return first;
        }
        (2u32..).map(|n| format!("{base} {n}.{EXTENSION}")).find(|name| !taken(name)).unwrap_or(first)
    }
}

/// The library called `name`'s file's name, without its extension: what a name can't hold on some
/// system as an underscore.
fn file_base(name: &str) -> String {
    let base: String = name
        .chars()
        .map(|c| if c.is_control() || NOT_IN_NAMES.contains(&c) { '_' } else { c })
        .take(NAME_MOST)
        .collect();
    let base = base.trim().trim_start_matches('.').trim_end_matches(['.', ' ']);
    if base.is_empty() { crate::tr(NEW_NAME).to_owned() } else { base.to_owned() }
}

/// The library a file named `name` is; none if it is no library file.
fn library_named(name: &str) -> Option<&str> {
    let (base, extension) = name.rsplit_once('.')?;
    (extension.eq_ignore_ascii_case(EXTENSION) && !base.trim().is_empty()).then(|| base.trim())
}

/// The brush libraries kept in `brushes` (the app's brushes' folder) and the library files in the
/// folder at `location`, reached through `access`, brought in step (see the module). `scratch` is a
/// folder of the app's own for the files on their way. Slow after a change (each brush of a library
/// is written or read), quick without one; call it off the main thread and only while no artwork is
/// open: stop it with `run` and wait for it to end before one opens.
#[uniffi::export]
pub fn sync_brush_folder(
    brushes: String,
    access: Arc<dyn FolderAccess>,
    location: String,
    scratch: String,
    run: Arc<BrushFolderSync>,
) -> BrushFolderDone {
    let mut done = BrushFolderDone::default();
    let scratch = PathBuf::from(scratch);
    if let Err(e) = std::fs::create_dir_all(&scratch) {
        log::error!("the brush libraries' folder: no room of the app's own for its files: {e}");
        done.failed = 1;
        return done;
    }
    let dir = PathBuf::from(brushes);
    let mut syncing = Syncing {
        session: session_for(&dir),
        notes: Notes::read(&dir, &location),
        dir,
        access,
        location,
        scratch,
        run,
        done,
    };
    if let Err(FolderError::Unreachable { reason }) = syncing.go() {
        log::warn!("the brush libraries' folder can't be reached: {reason}");
        syncing.done.unreachable = true;
    }
    let d = &syncing.done;
    if *d != BrushFolderDone::default() {
        log::info!(
            "the brush libraries' folder: {} written, {} updated, {} added, {} failed",
            d.written,
            d.updated,
            d.added,
            d.failed
        );
    }
    syncing.done
}

/// A session for the libraries in `dir` alone: no canvas, the brushes' strokes drawn on the app's
/// device if it has one.
fn session_for(dir: &Path) -> Arc<CanvasSession> {
    crate::brush_pictures::spill_into(dir);
    let session = CanvasSession::new(1, 1);
    let gpu = crate::device::kept().clone().filter(|g| !g.is_lost());
    let (list, current) = libraries_in(dir);
    let mut st = session.shared.lock();
    st.gpu = gpu;
    st.brushes_dir = Some(dir.to_path_buf());
    st.grain_store.use_folder(dir);
    st.libraries.list = list;
    st.libraries.held.clone_from(&current);
    st.libraries.current = current;
    st.libraries.dir = Some(dir.to_path_buf());
    drop(st);
    session
}

/// A run: what it goes through.
struct Syncing {
    session: Arc<CanvasSession>,
    dir: PathBuf,
    access: Arc<dyn FolderAccess>,
    location: String,
    scratch: PathBuf,
    run: Arc<BrushFolderSync>,
    notes: Notes,
    done: BrushFolderDone,
}

impl Syncing {
    /// The whole run; an error only for a folder out of reach, which ends it.
    fn go(&mut self) -> Result<(), FolderError> {
        let mut listing = self.access.list(self.location.clone())?;
        listing.retain(|e| library_named(&e.name).is_some());
        // the same order each time, whatever the folder gives
        listing.sort_by(|a, b| a.name.cmp(&b.name));
        self.follow_renames(&listing);
        // a file whose library is gone is no library's
        let ids: Vec<String> = self.libraries().into_iter().map(|e| e.id).collect();
        for note in self.notes.files.values_mut() {
            if note.library.as_ref().is_some_and(|id| !ids.contains(id)) {
                note.library = None;
            }
        }
        for file in &listing {
            if self.run.cancelled() {
                break;
            }
            if self.notes.files.get(&file.name).is_none_or(|n| !n.is(file)) {
                self.bring_in(file)?;
                self.notes.keep(&self.dir);
            }
        }
        for entry in self.libraries() {
            if self.run.cancelled() {
                break;
            }
            self.write_out(&entry, &mut listing)?;
            self.notes.keep(&self.dir);
        }
        Ok(())
    }

    fn libraries(&self) -> Vec<Entry> {
        self.session.index_now(&self.dir).0
    }

    /// A failure that ends only what it stopped, told in the log and counted; a folder out of reach
    /// goes on up.
    fn failed(&mut self, what: &str, e: FolderError) -> Result<(), FolderError> {
        match e {
            FolderError::Unreachable { .. } => Err(e),
            FolderError::Failed { reason } => {
                log::warn!("the brush libraries' folder: {what}: {reason}");
                self.done.failed += 1;
                Ok(())
            }
        }
    }

    /// Files named otherwise there, as they were (another device's library renamed): their
    /// libraries take the new names.
    fn follow_renames(&mut self, listing: &[FolderEntry]) {
        let gone: Vec<String> =
            self.notes.files.keys().filter(|name| !listing.iter().any(|e| e.name == **name)).cloned().collect();
        for old in gone {
            let Some(note) = self.notes.files.get(&old).cloned() else { continue };
            let mut alike = listing.iter().filter(|e| !self.notes.files.contains_key(&e.name) && note.is(e));
            // (two alike: which it is can't be told)
            let (Some(new), None) = (alike.next(), alike.next()) else { continue };
            let Some(name) = library_named(&new.name).map(str::to_owned) else { continue };
            self.notes.files.remove(&old);
            let mut note = note;
            if let Some(id) = note.library.clone() {
                // renamed here too, the name given here stays, and the file takes it
                let here = self.libraries().into_iter().find(|e| e.id == id).map(|e| e.display_name());
                if here.as_deref() == Some(note.named.as_str()) {
                    let list = self.libraries();
                    let others: Vec<Entry> = list.into_iter().filter(|e| e.id != id).collect();
                    let name = unique_in(&others, &name);
                    let _writing = library_writes();
                    let renamed = self.session.update_index(&self.dir, |list, _| {
                        if let Some(e) = list.iter_mut().find(|e| e.id == id) {
                            e.name.clone_from(&name);
                            e.stock_name = Some(false);
                        }
                    });
                    if renamed {
                        note.named = name;
                        self.done.updated += 1;
                    }
                }
            }
            self.notes.files.insert(new.name.clone(), note);
        }
        self.notes.keep(&self.dir);
    }

    /// `file`, not as it was last seen, brought in: over its library if that is as it was, else as a
    /// library of its own.
    fn bring_in(&mut self, file: &FolderEntry) -> Result<(), FolderError> {
        let Some(name) = library_named(&file.name).map(str::to_owned) else { return Ok(()) };
        let here = self.scratch.join("in.brushlibrary");
        let read =
            self.access.read_whole(self.location.clone(), file.name.clone(), here.to_string_lossy().into_owned());
        if let Err(e) = read {
            return self.failed(&format!("reading {}", file.name), e);
        }
        let hash = hash_of(&here);
        let before = self.notes.files.get(&file.name).cloned().or_else(|| self.known_before(&hash));
        if let Some(mut same) = before.clone().filter(|n| !hash.is_empty() && n.hash == hash) {
            same.see(file);
            self.notes.files.insert(file.name.clone(), same);
            let _ = std::fs::remove_file(&here);
            return Ok(());
        }
        let brushes = self.run.reading(|reading| read_brushes_from(&here, Some(file.name.clone()), reading));
        let _ = std::fs::remove_file(&here);
        if self.run.cancelled() {
            return Ok(());
        }
        let mut note = Note { hash, ..Note::default() };
        note.see(file);
        let Some(ReadBrushes::Library { sets, tools, .. }) = brushes else {
            log::warn!("the brush libraries' folder: {} holds no brush library", file.name);
            self.done.failed += 1;
            note.unread = true;
            if let Some(before) = before {
                (note.library, note.named, note.told) = (before.library, before.named, before.told);
            }
            self.notes.files.insert(file.name.clone(), note);
            return Ok(());
        };
        let mut sets: Vec<LibrarySet> = sets
            .into_iter()
            .map(|(name, icon, brushes)| LibrarySet {
                id: next_number(),
                slots: Slot::fresh(brushes.len()),
                name,
                stock_name: Some(false),
                brushes,
                icon,
                plugin: None,
            })
            .collect();
        {
            let mut st = self.session.shared.lock();
            for brush in sets.iter_mut().flat_map(|set| set.brushes.iter_mut()) {
                st.grain_store.take(brush);
            }
        }
        // over its library only while that holds what it did when the file was last written or read
        let over = before.and_then(|n| {
            let id = n.library?;
            let now = self.told(&id, n.told)?;
            (Some(now.holds) == n.told.map(|t| t.holds)).then_some(id)
        });
        let kept = match &over {
            Some(id) => self.replace(id, sets).then(|| id.clone()),
            None => {
                let _writing = library_writes();
                self.session.keep_new_library(&self.dir, &name, &sets, tools)
            }
        };
        let Some(id) = kept else {
            log::warn!("the brush libraries' folder: {} couldn't be kept", file.name);
            self.done.failed += 1;
            return Ok(());
        };
        note.told = self.told(&id, None);
        note.named = self.libraries().into_iter().find(|e| e.id == id).map(|e| e.display_name()).unwrap_or_default();
        note.library = Some(id);
        self.notes.files.insert(file.name.clone(), note);
        if over.is_some() {
            self.done.updated += 1;
        } else {
            self.done.added += 1;
        }
        Ok(())
    }

    /// What is noted of a file holding `hash` in the folder picked before, whose library has no file
    /// in this one yet.
    fn known_before(&self, hash: &str) -> Option<Note> {
        let known = self.notes.earlier.iter().find(|n| !hash.is_empty() && n.hash == hash && !n.unread)?;
        let id = known.library.as_deref()?;
        let here = self.libraries().iter().any(|e| e.id == id) && self.notes.file_of(id).is_none();
        here.then(|| known.clone())
    }

    /// What library `id` holds now; `before` still, while its file is as it was then. None if it has
    /// no file (never kept, so it is as it ships) or that can't be read.
    fn told(&self, id: &str, before: Option<Told>) -> Option<Told> {
        let (size, at) = stamp(&files(&self.dir, id).0)?;
        let since = at.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        let modified_ns = u64::try_from(since).ok()?;
        if let Some(b) = before.filter(|b| b.size == size && b.modified_ns == modified_ns) {
            return Some(b);
        }
        let (_, holds) = self.session.library_read(id, &self.dir)?;
        Some(Told { size, modified_ns, holds })
    }

    /// Library `id`'s sets become `sets`: a brush of the same name in a set of the same name stays
    /// what it was here (a shipped one, where it can be reset to), and the tools' brushes, the
    /// Recent and pinned ones and QuickMenu's follow by those names.
    fn replace(&self, id: &str, mut sets: Vec<LibrarySet>) -> bool {
        let _writing = library_writes();
        let Some((old, _)) = self.session.library_read(id, &self.dir) else { return false };
        // each name's places in turn, so the second of two alike is the second here too
        let mut places: HashMap<(&str, &str), std::collections::VecDeque<(usize, usize)>> = HashMap::new();
        for (s, set) in old.iter().enumerate() {
            for (i, brush) in set.brushes.iter().enumerate() {
                places.entry((&set.name, &brush.name)).or_default().push_back((s, i));
            }
        }
        let mut moved: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
        for (s, set) in sets.iter_mut().enumerate() {
            if let Some(was) = old.iter().find(|o| o.name == set.name) {
                set.stock_name = was.stock_name;
                set.plugin.clone_from(&was.plugin);
                // (the file names only the icons of the sets the app ships: another reads as the brush)
                if set.icon == IMPORTED_ICON {
                    set.icon = was.icon;
                }
            }
            for (i, (brush, slot)) in set.brushes.iter_mut().zip(set.slots.iter_mut()).enumerate() {
                let was = places.get_mut(&(set.name.as_str(), brush.name.as_str())).and_then(|p| p.pop_front());
                if let Some((ws, wi)) = was {
                    moved.insert((ws, wi), (s, i));
                    if let Some(before) = old.get(ws) {
                        slot.origin = before.slots.get(wi).and_then(|s| s.origin);
                        brush.stock_name = before.brushes.get(wi).and_then(|b| b.stock_name);
                    }
                }
            }
        }
        let (sets_file, choices_file) = files(&self.dir, id);
        let choices = {
            let mut st = self.session.shared.lock();
            st.reset_brush_choices();
            st.put_library(old.as_ref().clone());
            drop(st);
            if let Ok(text) = std::fs::read_to_string(&choices_file) {
                self.session.load_brush_choices(text);
            }
            let mut st = self.session.shared.lock();
            st.library.clone_from(&sets);
            st.move_brush_refs(|place| moved.get(&place).copied());
            st.choices_saved()
        };
        let card = self.session.active_library_card();
        // the choices first: cut short between the two, a place too many is passed over as it is read
        CanvasSession::write_choices(&choices_file, &choices)
            && self.session.write_library_file(&sets_file, &sets)
            && self.session.update_index(&self.dir, |list, _| {
                if let Some(e) = list.iter_mut().find(|e| e.id == id) {
                    e.sets = card;
                }
            })
    }

    /// The library `entry` written to the folder if it changed since it was (or never was), and its
    /// file named after it once it was renamed.
    fn write_out(&mut self, entry: &Entry, listing: &mut Vec<FolderEntry>) -> Result<(), FolderError> {
        let name = entry.display_name();
        let file = self.notes.file_of(&entry.id);
        let note = file.as_ref().and_then(|f| self.notes.files.get(f)).cloned();
        let there = file.as_ref().is_some_and(|f| listing.iter().any(|e| e.name == *f));
        if there && note.as_ref().is_some_and(|n| n.unread) {
            return Ok(());
        }
        let before = note.as_ref().and_then(|n| n.told).or_else(|| self.notes.as_shipped.get(&entry.id).copied());
        let Some(told) = self.told(&entry.id, before) else { return Ok(()) };
        let changed = note.as_ref().and_then(|n| n.told).map(|t| t.holds) != Some(told.holds);
        // renamed here: its file too (a folder that can't rename keeps the name it has)
        let mut file = file;
        if let (Some(old), Some(n)) = (file.clone(), &note)
            && there
            && n.named != name
        {
            let new = self.notes.free_name(listing, &name, Some(&old));
            let named = if new == old {
                None
            } else {
                match self.access.rename(self.location.clone(), old.clone(), new) {
                    Ok(entry) => Some(entry),
                    Err(e) => {
                        self.failed(&format!("renaming {old}"), e)?;
                        None
                    }
                }
            };
            let mut n = n.clone();
            n.named.clone_from(&name);
            let now = named.as_ref().map_or_else(|| old.clone(), |e| e.name.clone());
            self.notes.files.remove(&old);
            if let Some(e) = named {
                n.see(&e);
                listing.retain(|l| l.name != old);
                listing.push(e);
            }
            self.notes.files.insert(now.clone(), n);
            file = Some(now);
        }
        if !changed {
            // (kept again as it was: its file's new time noted)
            if let Some(n) = file.as_ref().and_then(|f| self.notes.files.get_mut(f)) {
                n.told = Some(told);
            }
            return Ok(());
        }
        if note.is_none() && entry.stock && self.is_as_shipped(told.holds) {
            self.notes.as_shipped.insert(entry.id.clone(), told);
            return Ok(());
        }
        let Some((sets, _)) = self.session.library_read(&entry.id, &self.dir) else { return Ok(()) };
        if sets.iter().all(|s| s.brushes.is_empty()) {
            return Ok(());
        }
        let out = self.scratch.join("out.brushlibrary");
        if !self.make(&entry.id, &sets, &out) {
            let _ = std::fs::remove_file(&out);
            if !self.run.cancelled() {
                self.done.failed += 1;
            }
            return Ok(());
        }
        let to = file.unwrap_or_else(|| self.notes.free_name(listing, &name, None));
        // never over a file changed since it was listed: it comes in at the next run
        let now = self.access.list(self.location.clone())?.into_iter().find(|e| e.name == to);
        let known = self.notes.files.get(&to);
        if now.as_ref().is_some_and(|e| known.is_none_or(|n| !n.is(e))) || self.run.cancelled() {
            let _ = std::fs::remove_file(&out);
            return Ok(());
        }
        let hash = hash_of(&out);
        let written = self.access.write_whole(self.location.clone(), to.clone(), out.to_string_lossy().into_owned());
        let _ = std::fs::remove_file(&out);
        match written {
            Ok(e) => {
                let mut note =
                    Note { hash, library: Some(entry.id.clone()), named: name, told: Some(told), ..Note::default() };
                note.see(&e);
                if e.name != to {
                    self.notes.files.remove(&to);
                }
                self.notes.files.insert(e.name.clone(), note);
                self.notes.as_shipped.remove(&entry.id);
                listing.retain(|l| l.name != e.name);
                listing.push(e);
                self.done.written += 1;
                Ok(())
            }
            Err(e) => self.failed(&format!("writing {to}"), e),
        }
    }

    /// Whether a library holding `holds` is the one the app ships.
    fn is_as_shipped(&self, holds: u64) -> bool {
        let st = self.session.shared.lock();
        st.told_of(&LibrarySet::shipped(&st.shipped)) == holds
    }

    /// The library file of library `id`, its sets `sets`, made at `out`; false if it couldn't be, or
    /// the run was stopped.
    fn make(&self, id: &str, sets: &[LibrarySet], out: &Path) -> bool {
        let choices = std::fs::read_to_string(files(&self.dir, id).1).ok();
        {
            let mut st = self.session.shared.lock();
            st.reset_brush_choices();
            st.put_library(sets.to_vec());
        }
        if let Some(choices) = choices {
            self.session.load_brush_choices(choices);
        }
        let path = out.to_string_lossy().into_owned();
        let made = self.run.writing(|writing| self.session.write_brush_library_file(path, Some(writing)));
        if let Err(e) = &made
            && !self.run.cancelled()
        {
            log::warn!("the brush libraries' folder: a library's file can't be made: {e}");
        }
        made.is_ok()
    }
}

/// What the file at `path` holds, told apart from any other ("" if it can't be read).
fn hash_of(path: &Path) -> String {
    std::fs::read(path).map(|b| crate::plugin_file::sha256(&b)).unwrap_or_default()
}

#[cfg(test)]
mod tests;
