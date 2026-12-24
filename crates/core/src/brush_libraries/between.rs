//! Brushes and sets taken from one library to another. The library in use is changed as any edit
//! changes it (the app keeps it after); another is changed in its own files. What is added goes
//! last, in a set of the same name where there is one: no place a library's choices name moves.

use super::{CardSet, files};
use crate::brush_library::{LibrarySet, Origin, Slot, library_writes, next_number};
use crate::{BrushPlace, CanvasSession};

/// `brushes` (each with its slot) put last in `library`'s first set called as `like` is, else
/// in a set of their own at its end that looks as that does. The set they went into.
fn add_to(
    library: &mut Vec<LibrarySet>,
    like: &LibrarySet,
    brushes: Vec<(procraft_engine::brush::Brush, Slot)>,
) -> usize {
    // (a plugin's own set comes and goes with its switch: nothing of the person's goes in it)
    let there = library.iter().position(|set| set.name == like.name && set.plugin.is_none());
    let at = there.unwrap_or_else(|| {
        library.push(LibrarySet {
            id: next_number(),
            brushes: Vec::new(),
            slots: Vec::new(),
            plugin: None,
            ..like.clone()
        });
        library.len() - 1
    });
    if let Some(set) = library.get_mut(at) {
        for (brush, slot) in brushes {
            set.brushes.push(brush);
            set.slots.push(slot);
        }
    }
    at
}

/// Brushes `indices` of `set` as another library takes them: a copy is the person's own to combine,
/// a brush moved stays what it was; each with a number of its own there. None if any isn't there.
fn taken(set: &LibrarySet, indices: &[u32], copy: bool) -> Option<Vec<(procraft_engine::brush::Brush, Slot)>> {
    indices
        .iter()
        .map(|&i| {
            let brush = set.brushes.get(i as usize)?.clone();
            let origin = set.slots.get(i as usize).and_then(|slot| slot.origin);
            Some((brush, Slot::new(origin.map(|o| Origin { copy: copy || o.copy, ..o }))))
        })
        .collect()
}

#[uniffi::export]
impl CanvasSession {
    /// Brush `index` of set `set` of the library at `library` (not the one in use) copied into the
    /// one in use, last in the set called the same (a new last set if there is none): its place, or
    /// none if there is no such brush or its library can't be read.
    pub fn take_library_brush(&self, library: u32, set: u32, index: u32) -> Option<BrushPlace> {
        let (id, dir) = self.other_library(library)?;
        let (sets, _) = self.library_read(&id, &dir)?;
        let from = sets.get(set as usize)?;
        let brushes = taken(from, &[index], true)?;
        let mut st = self.shared.lock();
        let at = add_to(&mut st.library, from, brushes);
        let last = st.library.get(at)?.brushes.len().checked_sub(1)?;
        Some(BrushPlace { set: at as u32, index: last as u32 })
    }

    /// Brushes `indices` of set `set` of the library in use put in the library at `library` (not the
    /// one in use), last in the set called the same (a new last set if there is none); `moved`, they
    /// leave the one in use, a tool that used one taking the brush now in its place. False,
    /// changing nothing, if any isn't there or that library can't be read or kept.
    pub fn send_brushes(&self, set: u32, indices: Vec<u32>, library: u32, moved: bool) -> bool {
        if indices.is_empty() || !self.send(set, &indices, library, !moved) {
            return false;
        }
        if moved {
            // from the last up, so that the others' places stay
            let mut gone = indices;
            gone.sort_unstable();
            gone.dedup();
            gone.into_iter().rev().for_each(|i| {
                self.shared.lock().delete_brush((set as usize, i as usize));
            });
        }
        true
    }

    /// Set `set` of the library in use, with its brushes, put last in the library at `library` (not
    /// the one in use), as [`Self::send_brushes`] puts brushes there; `moved`, it leaves the one in
    /// use.
    pub fn send_brush_set(&self, set: u32, library: u32, moved: bool) -> bool {
        let count = self.shared.lock().library.get(set as usize).map(|s| s.brushes.len() as u32);
        let Some(count) = count else { return false };
        let indices: Vec<u32> = (0..count).collect();
        self.send(set, &indices, library, !moved) && (!moved || self.shared.lock().delete_brush_set(set as usize))
    }
}

impl CanvasSession {
    /// The library at `library`'s id and the libraries' folder; none for the one held.
    fn other_library(&self, library: u32) -> Option<(String, std::path::PathBuf)> {
        let st = self.shared.lock();
        let l = &st.libraries;
        let id = l.list.get(library as usize)?.id.clone();
        (id != l.held).then_some(())?;
        Some((id, l.dir.clone()?))
    }

    /// Brushes `indices` of set `set` of the one in use put in the library at `library`, in its
    /// files and on its card.
    fn send(&self, set: u32, indices: &[u32], library: u32, copy: bool) -> bool {
        let _writing = library_writes();
        let Some((id, dir)) = self.other_library(library) else { return false };
        let found = {
            let st = self.shared.lock();
            st.library.get(set as usize).and_then(|from| {
                let head = LibrarySet { brushes: Vec::new(), slots: Vec::new(), ..from.clone() };
                Some((head, taken(from, indices, copy)?))
            })
        };
        let Some((like, brushes)) = found else { return false };
        let Some((sets, _)) = self.library_read(&id, &dir) else { return false };
        let mut sets = sets.as_ref().clone();
        add_to(&mut sets, &like, brushes);
        if !self.write_library_file(&files(&dir, &id).0, &sets) {
            return false;
        }
        let shipped = self.shared.lock().shipped.clone();
        self.update_index(&dir, |list, _| {
            if let Some(e) = list.iter_mut().find(|e| e.id == id) {
                let chosen: Vec<Option<u32>> = e.sets.iter().map(|s| s.chosen).collect();
                e.sets = sets
                    .iter()
                    .enumerate()
                    .map(|(i, set)| CardSet::of_set(set, &shipped, chosen.get(i).copied().flatten()))
                    .collect();
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(s: &CanvasSession) -> Vec<(String, Vec<String>)> {
        s.brush_library().into_iter().map(|set| (set.name, set.brushes.into_iter().map(|b| b.name).collect())).collect()
    }

    #[test]
    fn brushes_and_sets_go_between_libraries_and_are_there_at_the_next_start() {
        let dir = std::env::temp_dir().join(format!("procraft-between-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.to_string_lossy().into_owned();
        let s = CanvasSession::new(8, 8);
        s.open_brushes(folder.clone());
        let shipped = names(&s);
        let other = s.new_brush_library().unwrap();
        assert!(!s.send_brushes(0, vec![0], 0, false), "not into the one in use");
        assert!(!s.send_brushes(0, vec![9999], other, false) && !s.send_brushes(0, vec![], other, false));
        // two copied, then another moved, into one set of the same name
        assert!(s.send_brushes(0, vec![0, 1], other, false));
        assert_eq!(names(&s), shipped);
        assert!(s.send_brushes(0, vec![2], other, true));
        assert_eq!(names(&s)[0].1.len(), shipped[0].1.len() - 1);
        assert!(s.send_brush_set(1, other, true));
        assert_eq!(names(&s).len(), shipped.len() - 1);
        assert_eq!(s.brush_libraries()[other as usize].sets.len(), 2, "its card shows them");
        assert!(s.keep_brushes(folder.clone()));
        // the other as kept, and one taken back into a set that has gone
        let s = CanvasSession::new(8, 8);
        s.open_brushes(folder);
        let place = s.take_library_brush(other, 1, 0).unwrap();
        let now = names(&s);
        assert_eq!(now[place.set as usize], (shipped[1].0.clone(), vec![shipped[1].1[0].clone()]));
        assert!(s.take_library_brush(0, 0, 0).is_none());
        assert!(s.open_brush_library(other));
        assert_eq!(names(&s), vec![(shipped[0].0.clone(), shipped[0].1[..3].to_vec()), shipped[1].clone()]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
