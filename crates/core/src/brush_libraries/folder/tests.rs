//! Libraries kept between two devices through a folder: what changed on either side goes to the
//! other, both are kept when both changed, and nothing there is written over unseen or taken away.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::folders::PlainFolderAccess;
use crate::folders::tests::Watched;

/// Folders of a test's own, gone after it.
struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Root {
        let root = std::env::temp_dir().join(format!("procraft-brush-folder-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("shared")).unwrap();
        Root(root)
    }

    fn device(&self, name: &str) -> Device {
        Device { dir: self.0.join(name), shared: self.0.join("shared"), access: Arc::default() }
    }

    fn shared(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.join("shared"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A device: its brushes' folder, and the folder it shares with another.
struct Device {
    dir: PathBuf,
    shared: PathBuf,
    access: Arc<Watched>,
}

impl Device {
    /// What an artwork open on it does with its brushes, kept as it closes.
    fn paints<T>(&self, work: impl FnOnce(&CanvasSession) -> T) -> T {
        let session = CanvasSession::new(8, 8);
        session.open_brushes(self.dir.to_string_lossy().into_owned());
        let done = work(&session);
        assert!(session.keep_brushes(self.dir.to_string_lossy().into_owned()));
        done
    }

    /// A library of its own in use, called `name`, of one set of two brushes.
    fn makes(&self, name: &str) {
        self.paints(|s| {
            let at = s.new_brush_library().unwrap();
            assert!(s.rename_brush_library(at, name.to_owned()));
            assert!(s.open_brush_library(at));
            let set = s.new_brush_set();
            assert!(s.rename_brush_set(set, "Mine".to_owned()));
            for brush in ["One", "Two"] {
                let i = s.new_brush(set).unwrap();
                assert!(s.rename_brush(set, i, brush.to_owned()));
            }
        });
    }

    fn run(&self) -> BrushFolderDone {
        self.run_with(BrushFolderSync::new())
    }

    fn run_with(&self, run: Arc<BrushFolderSync>) -> BrushFolderDone {
        let scratch = self.dir.join("scratch").to_string_lossy().into_owned();
        let access: Arc<dyn FolderAccess> = self.access.clone();
        sync_brush_folder(
            self.dir.to_string_lossy().into_owned(),
            access,
            self.shared.to_string_lossy().into_owned(),
            scratch,
            run,
        )
    }

    /// Every library but the one the app ships: its name, and its first set's brushes.
    fn holds(&self) -> Vec<(String, Vec<String>)> {
        self.paints(|s| {
            s.brush_libraries()
                .into_iter()
                .skip(1)
                .map(|l| {
                    let brushes = l.sets.first().map(|set| set.brushes.iter().map(|b| b.name.clone()).collect());
                    (l.name, brushes.unwrap_or_default())
                })
                .collect()
        })
    }

    /// The library in use has its first set's brush called `from` called `to`.
    fn renames(&self, library: u32, from: &str, to: &str) {
        self.paints(|s| {
            assert!(s.open_brush_library(library));
            let sets = s.brush_library();
            let i = sets.first().unwrap().brushes.iter().position(|b| b.name == from).unwrap();
            assert!(s.rename_brush(0, i as u32, to.to_owned()));
        });
    }
}

fn done(written: u32, updated: u32, added: u32) -> BrushFolderDone {
    BrushFolderDone { written, updated, added, ..BrushFolderDone::default() }
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

fn brushes(device: &Device, library: &str) -> Vec<String> {
    sorted(device.holds().into_iter().find(|(name, _)| name == library).unwrap().1)
}

/// Files' times are to the millisecond there: a change right after another is given time to differ.
fn later() {
    std::thread::sleep(std::time::Duration::from_millis(5));
}

#[test]
fn a_library_goes_to_another_device_and_its_changes_both_ways() {
    let root = Root::new("both-ways");
    let (a, b) = (root.device("a"), root.device("b"));
    a.makes("Inks");
    // the library as it ships isn't written
    assert_eq!(a.run(), done(1, 0, 0));
    assert_eq!(root.shared(), ["Inks.brushlibrary"]);
    assert_eq!(b.run(), done(0, 0, 1));
    assert_eq!(brushes(&b, "Inks"), ["One", "Two"]);
    // nothing changed: nothing written or read, on either
    let writes = a.access.writes.load(Ordering::Relaxed);
    assert_eq!((a.run(), b.run()), (done(0, 0, 0), done(0, 0, 0)));
    assert_eq!(a.access.writes.load(Ordering::Relaxed), writes);
    assert_eq!(a.access.reads.load(Ordering::Relaxed), 0);
    assert_eq!(b.access.reads.load(Ordering::Relaxed), 1);
    later();
    b.renames(1, "One", "Uno");
    assert_eq!(b.run(), done(1, 0, 0));
    assert_eq!(a.run(), done(0, 1, 0));
    assert_eq!(brushes(&a, "Inks"), ["Two", "Uno"]);
    later();
    a.renames(1, "Two", "Due");
    assert_eq!(a.run(), done(1, 0, 0));
    assert_eq!(b.run(), done(0, 1, 0));
    assert_eq!(brushes(&b, "Inks"), ["Due", "Uno"]);
    assert_eq!(root.shared(), ["Inks.brushlibrary"]);
}

#[test]
fn a_library_changed_on_both_is_kept_twice() {
    let root = Root::new("conflict");
    let (a, b) = (root.device("a"), root.device("b"));
    a.makes("Inks");
    a.run();
    b.run();
    later();
    a.renames(1, "One", "From A");
    b.renames(1, "One", "From B");
    a.run();
    assert_eq!(b.run(), done(1, 0, 1));
    assert_eq!(brushes(&b, "Inks"), ["From B", "Two"]);
    assert_eq!(brushes(&b, "Inks 2"), ["From A", "Two"]);
    assert_eq!(a.run(), done(0, 0, 1));
    assert_eq!(a.holds().len(), 2);
    // and they settle
    assert_eq!((a.run(), b.run()), (done(0, 0, 0), done(0, 0, 0)));
    assert_eq!(root.shared().len(), 2);
}

#[test]
fn a_library_renamed_is_renamed_there_and_on_the_other() {
    let root = Root::new("rename");
    let (a, b) = (root.device("a"), root.device("b"));
    a.makes("Inks");
    a.run();
    b.run();
    a.paints(|s| assert!(s.rename_brush_library(1, "Wet: inks?".to_owned())));
    a.run();
    assert_eq!(root.shared(), ["Wet_ inks_.brushlibrary"]);
    assert_eq!(b.run(), done(0, 1, 0));
    assert_eq!(b.holds().into_iter().map(|l| l.0).collect::<Vec<_>>(), ["Wet_ inks_"]);
    assert_eq!((a.run(), b.run()), (done(0, 0, 0), done(0, 0, 0)));
    assert_eq!(a.access.renamed.lock().unwrap().len(), 1);
    assert_eq!(b.access.reads.load(Ordering::Relaxed), 1);
}

#[test]
fn a_library_deleted_leaves_its_file_and_a_file_taken_away_its_library() {
    let root = Root::new("gone");
    let a = root.device("a");
    a.makes("Inks");
    a.makes("Chalks");
    a.run();
    a.paints(|s| {
        assert!(s.open_brush_library(0));
        assert!(s.delete_brush_library(1));
    });
    std::fs::remove_file(root.0.join("shared/Chalks.brushlibrary")).unwrap();
    assert_eq!(a.run(), done(0, 0, 0));
    assert_eq!(root.shared(), ["Inks.brushlibrary"]);
    assert_eq!(a.holds().into_iter().map(|l| l.0).collect::<Vec<_>>(), ["Chalks"]);
    // changed here since, it goes there again
    a.renames(1, "One", "Uno");
    assert_eq!(a.run(), done(1, 0, 0));
    assert_eq!(root.shared(), ["Chalks.brushlibrary", "Inks.brushlibrary"]);
}

#[test]
fn a_file_that_cannot_be_read_is_left_as_it_is_until_it_can() {
    let root = Root::new("unread");
    let a = root.device("a");
    a.makes("Inks");
    a.run();
    let file = root.0.join("shared/Inks.brushlibrary");
    let whole = std::fs::read(&file).unwrap();
    std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
    std::fs::write(root.0.join("shared/notes.txt"), "not ours").unwrap();
    a.renames(1, "One", "Uno");
    assert_eq!(a.run().failed, 1);
    // not read again while it stays so, and not written over
    assert_eq!(a.run(), done(0, 0, 0));
    assert_eq!(std::fs::read(&file).unwrap().len(), whole.len() / 2);
    assert_eq!(brushes(&a, "Inks"), ["Two", "Uno"]);
    // all there again: both changed
    std::fs::write(&file, &whole).unwrap();
    assert_eq!(a.run(), done(1, 0, 1));
    assert_eq!(a.holds().len(), 2);
    assert_eq!(std::fs::read(root.0.join("shared/notes.txt")).unwrap(), b"not ours");
}

#[test]
fn the_folder_moved_is_the_same_libraries() {
    let root = Root::new("moved");
    let mut a = root.device("a");
    a.makes("Inks");
    a.run();
    let elsewhere = root.0.join("elsewhere");
    std::fs::rename(&a.shared, &elsewhere).unwrap();
    std::fs::create_dir_all(&a.shared).unwrap();
    a.shared = elsewhere;
    assert_eq!(a.run(), done(0, 0, 0));
    assert_eq!(a.holds().len(), 1);
    // an empty folder gets them all
    a.shared = root.0.join("shared");
    assert_eq!(a.run(), done(1, 0, 0));
}

#[test]
fn a_run_stopped_changes_nothing_and_a_folder_out_of_reach_says_so() {
    let root = Root::new("stopped");
    let mut a = root.device("a");
    a.makes("Inks");
    let run = BrushFolderSync::new();
    run.cancel();
    assert_eq!(a.run_with(run), done(0, 0, 0));
    assert!(root.shared().is_empty());
    a.shared = root.0.join("nowhere");
    assert!(PlainFolderAccess.list(a.shared.to_string_lossy().into_owned()).is_err());
    let out = a.run();
    assert!(out.unreachable || out.failed > 0, "{out:?}");
}

#[test]
fn the_tools_keep_their_brushes_through_an_update() {
    let root = Root::new("choices");
    let (a, b) = (root.device("a"), root.device("b"));
    a.makes("Inks");
    a.run();
    b.run();
    let chosen = |s: &CanvasSession| {
        let st = s.shared.lock();
        let (set, i) = st.paint_brush;
        st.library[set].brushes[i].name.clone()
    };
    b.paints(|s| {
        assert!(s.open_brush_library(1));
        let place = s.brush_library()[0].brushes.iter().position(|b| b.name == "Two").unwrap();
        s.shared.lock().paint_brush = (0, place);
    });
    later();
    a.paints(|s| {
        assert!(s.open_brush_library(1));
        // another brush above them all
        let i = s.new_brush(0).unwrap();
        assert!(s.rename_brush(0, i, "Three".to_owned()));
    });
    a.run();
    assert_eq!(b.run(), done(0, 1, 0));
    assert_eq!(b.paints(chosen), "Two");
}

#[test]
fn a_files_name_holds_nothing_a_system_refuses() {
    assert_eq!(file_base(" ..a/b:c. "), "a_b_c");
    assert_eq!(file_base("..."), crate::tr(NEW_NAME));
    assert_eq!(library_named("Inks.BrushLibrary"), Some("Inks"));
    assert_eq!(library_named("Inks.brush"), None);
    assert!(!Path::new(&file_base("a\\b")).to_string_lossy().contains('\\'));
}
