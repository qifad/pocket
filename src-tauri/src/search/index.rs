//! Compact in-memory file index.
//!
//! All names live in one byte arena; each entry is 11 bytes (offset, parent, length, flags),
//! so ~2 million files cost roughly 60 MB. Full paths are rebuilt from the parent chain only
//! for the handful of results that are shown.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    fs::File,
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

use jwalk::WalkDir;
use rayon::prelude::*;

use super::matcher::{self, Query};

const MAGIC: &[u8; 8] = b"PKTIDX01";
pub const NO_PARENT: u32 = u32::MAX;
const DIR: u8 = 1;
const HAS_PY: u8 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub name_off: u32,
    pub parent: u32,
    pub name_len: u16,
    pub flags: u8,
}

#[derive(Default)]
pub struct Index {
    names: Vec<u8>,
    entries: Vec<Entry>,
    /// Pinyin initials for entries whose name contains Chinese.
    py: HashMap<u32, Box<str>>,
    pub roots: Vec<String>,
    pub built_at: i64,
}

/// Directory names (anywhere) and path prefixes that are never indexed.
pub struct Excludes {
    names: Vec<String>,
    prefixes: Vec<String>,
}

impl Excludes {
    pub fn new(list: &[String]) -> Self {
        let (prefixes, names): (Vec<String>, Vec<String>) =
            list.iter().map(|s| s.trim().trim_end_matches(['\\', '/']).to_lowercase()).filter(|s| !s.is_empty()).partition(|s| s.contains(['\\', '/', ':']));
        Self { names, prefixes: prefixes.into_iter().map(|p| p.replace('/', "\\")).collect() }
    }

    pub fn excludes(&self, path: &Path) -> bool {
        let lower = path.to_string_lossy().to_lowercase();
        if self.prefixes.iter().any(|p| lower == *p || lower.starts_with(&format!("{p}\\"))) {
            return true;
        }
        path.components().any(|c| {
            let c = c.as_os_str().to_string_lossy().to_lowercase();
            self.names.iter().any(|n| *n == c)
        })
    }
}

impl Index {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    fn name_of(&self, e: &Entry) -> &str {
        std::str::from_utf8(&self.names[e.name_off as usize..e.name_off as usize + e.name_len as usize]).unwrap_or("")
    }

    pub fn name(&self, i: u32) -> &str {
        self.name_of(&self.entries[i as usize])
    }

    pub fn is_dir(&self, i: u32) -> bool {
        self.entries[i as usize].flags & DIR != 0
    }

    pub fn path(&self, i: u32) -> String {
        let mut parts = Vec::new();
        let mut cur = i;
        while cur != NO_PARENT {
            let e = &self.entries[cur as usize];
            parts.push(self.name_of(e));
            cur = e.parent;
        }
        parts.reverse();
        let mut out = String::new();
        for p in parts {
            if !out.is_empty() && !out.ends_with('\\') {
                out.push('\\');
            }
            out.push_str(p);
        }
        out
    }

    fn push(&mut self, name: &str, parent: u32, is_dir: bool) -> u32 {
        let name = if name.len() > u16::MAX as usize { &name[..name.floor_char_boundary(u16::MAX as usize)] } else { name };
        let idx = self.entries.len() as u32;
        let mut flags = if is_dir { DIR } else { 0 };
        if let Some(py) = matcher::pinyin_initials(name) {
            self.py.insert(idx, py.into_boxed_str());
            flags |= HAS_PY;
        }
        self.entries.push(Entry { name_off: self.names.len() as u32, parent, name_len: name.len() as u16, flags });
        self.names.extend_from_slice(name.as_bytes());
        idx
    }

    /// Walk `roots` in parallel and build a fresh index. `progress` counts entries seen;
    /// setting `cancel` stops early (the partial index is discarded by the caller).
    pub fn build(roots: &[String], ex: &Excludes, progress: &AtomicU64, cancel: &AtomicBool) -> Index {
        let mut idx = Index { roots: roots.to_vec(), ..Default::default() };
        for root in roots {
            let root_path = PathBuf::from(root);
            if !root_path.is_dir() {
                continue;
            }
            let root_idx = idx.push(root, NO_PARENT, true);
            let mut dirs: HashMap<PathBuf, u32> = HashMap::new();
            dirs.insert(root_path.clone(), root_idx);
            let ex_names = ex.names.clone();
            let ex_prefixes = ex.prefixes.clone();
            let walker = WalkDir::new(&root_path).skip_hidden(false).follow_links(false).sort(false).process_read_dir(move |_, _, _, children| {
                children.retain(|c| match c {
                    Ok(e) => {
                        let name = e.file_name().to_string_lossy().to_lowercase();
                        if ex_names.iter().any(|n| *n == name) {
                            return false;
                        }
                        if e.file_type().is_dir() && !ex_prefixes.is_empty() {
                            let p = e.path().to_string_lossy().to_lowercase();
                            return !ex_prefixes.iter().any(|x| p == *x);
                        }
                        true
                    }
                    Err(_) => false,
                })
            });
            for e in walker.into_iter().flatten() {
                if cancel.load(Ordering::Relaxed) {
                    return idx;
                }
                if e.depth == 0 {
                    continue;
                }
                let Some(&parent) = dirs.get(e.parent_path()) else { continue };
                let is_dir = e.file_type().is_dir();
                let i = idx.push(&e.file_name().to_string_lossy(), parent, is_dir);
                if is_dir {
                    dirs.insert(e.path(), i);
                }
                progress.fetch_add(1, Ordering::Relaxed);
            }
        }
        idx.names.shrink_to_fit();
        idx.entries.shrink_to_fit();
        idx
    }

    /// Best `limit` matches as (entry, score), highest first.
    pub fn search(&self, q: &Query, limit: usize) -> Vec<(u32, i32)> {
        let top = self
            .entries
            .par_iter()
            .enumerate()
            .with_min_len(4096)
            .filter(|(_, e)| e.parent != NO_PARENT)
            .filter_map(|(i, e)| {
                let py = if e.flags & HAS_PY != 0 { self.py.get(&(i as u32)).map(|s| &**s) } else { None };
                matcher::score(self.name_of(e), py, q, e.flags & DIR != 0).map(|s| (s, i as u32))
            })
            .fold(|| TopK::new(limit), |mut t, x| { t.push(x); t })
            .reduce(|| TopK::new(limit), TopK::merge);
        top.into_sorted()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let tmp = path.with_extension("tmp");
        {
            let mut w = BufWriter::new(File::create(&tmp)?);
            w.write_all(MAGIC)?;
            w.write_all(&self.built_at.to_le_bytes())?;
            let roots = self.roots.join("\n");
            w.write_all(&(roots.len() as u32).to_le_bytes())?;
            w.write_all(roots.as_bytes())?;
            w.write_all(&(self.names.len() as u64).to_le_bytes())?;
            w.write_all(&self.names)?;
            w.write_all(&(self.entries.len() as u64).to_le_bytes())?;
            for e in &self.entries {
                w.write_all(&e.name_off.to_le_bytes())?;
                w.write_all(&e.parent.to_le_bytes())?;
                w.write_all(&e.name_len.to_le_bytes())?;
                w.write_all(&[e.flags])?;
            }
            w.flush()?;
        }
        std::fs::rename(tmp, path)
    }

    pub fn load(path: &Path) -> io::Result<Index> {
        let mut r = BufReader::new(File::open(path)?);
        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "bad index file"));
        }
        let mut b8 = [0u8; 8];
        let mut b4 = [0u8; 4];
        let mut b2 = [0u8; 2];
        r.read_exact(&mut b8)?;
        let built_at = i64::from_le_bytes(b8);
        r.read_exact(&mut b4)?;
        let mut roots = vec![0u8; u32::from_le_bytes(b4) as usize];
        r.read_exact(&mut roots)?;
        let roots = String::from_utf8_lossy(&roots).split('\n').filter(|s| !s.is_empty()).map(String::from).collect();
        r.read_exact(&mut b8)?;
        let mut names = vec![0u8; u64::from_le_bytes(b8) as usize];
        r.read_exact(&mut names)?;
        r.read_exact(&mut b8)?;
        let n = u64::from_le_bytes(b8) as usize;
        let mut entries = Vec::with_capacity(n);
        let mut flag = [0u8; 1];
        for _ in 0..n {
            r.read_exact(&mut b4)?;
            let name_off = u32::from_le_bytes(b4);
            r.read_exact(&mut b4)?;
            let parent = u32::from_le_bytes(b4);
            r.read_exact(&mut b2)?;
            let name_len = u16::from_le_bytes(b2);
            r.read_exact(&mut flag)?;
            if name_off as usize + name_len as usize > names.len() || (parent != NO_PARENT && parent as usize >= n) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "corrupt index entry"));
            }
            entries.push(Entry { name_off, parent, name_len, flags: flag[0] });
        }
        let mut idx = Index { names, entries, py: HashMap::new(), roots, built_at };
        // Pinyin is cheap to recompute and keeps the file format simple.
        let py: HashMap<u32, Box<str>> = idx
            .entries
            .par_iter()
            .enumerate()
            .filter(|(_, e)| e.flags & HAS_PY != 0)
            .filter_map(|(i, e)| matcher::pinyin_initials(idx.name_of(e)).map(|p| (i as u32, p.into_boxed_str())))
            .collect();
        idx.py = py;
        Ok(idx)
    }
}

/// Keeps the `k` highest-scoring items (ties broken by lower index for stable output).
struct TopK {
    k: usize,
    heap: BinaryHeap<Reverse<(i32, Reverse<u32>)>>,
}

impl TopK {
    fn new(k: usize) -> Self {
        Self { k, heap: BinaryHeap::with_capacity(k + 1) }
    }
    fn push(&mut self, (s, i): (i32, u32)) {
        self.heap.push(Reverse((s, Reverse(i))));
        if self.heap.len() > self.k {
            self.heap.pop();
        }
    }
    fn merge(mut self, other: Self) -> Self {
        for Reverse((s, Reverse(i))) in other.heap {
            self.push((s, i));
        }
        self
    }
    fn into_sorted(self) -> Vec<(u32, i32)> {
        let mut v: Vec<(u32, i32)> = self.heap.into_iter().map(|Reverse((s, Reverse(i)))| (i, s)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::matcher::parse;
    use std::fs;

    fn fixture() -> PathBuf {
        let root = std::env::temp_dir().join(format!("pocket-idx-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["Moonrealm/Assets/Bosses", "Moonrealm/node_modules/pkg", "Badminton/scripts", "资料"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        for f in ["Moonrealm/Moonrealm.cs", "Moonrealm/Assets/Bosses/moon_boss_sheet.png", "Moonrealm/node_modules/pkg/moon.js", "Badminton/scripts/shuttle.gd", "资料/月之领主.txt"] {
            fs::write(root.join(f), b"x").unwrap();
        }
        root
    }

    fn built(root: &Path) -> Index {
        let ex = Excludes::new(&["node_modules".into()]);
        Index::build(&[root.to_string_lossy().into_owned()], &ex, &AtomicU64::new(0), &AtomicBool::new(false))
    }

    #[test]
    fn builds_searches_and_skips_excluded() {
        let root = fixture();
        let idx = built(&root);
        let hits = idx.search(&parse("moon"), 10);
        let names: Vec<&str> = hits.iter().map(|(i, _)| idx.name(*i)).collect();
        assert_eq!(names.first(), Some(&"Moonrealm"), "{names:?}");
        assert!(names.contains(&"moon_boss_sheet.png"));
        assert!(!names.contains(&"moon.js"), "node_modules must be excluded");
        let (i, _) = idx.search(&parse("shuttle"), 1)[0];
        assert_eq!(idx.path(i), root.join("Badminton").join("scripts").join("shuttle.gd").to_string_lossy());
        assert_eq!(idx.name(idx.search(&parse("yzlz"), 1)[0].0), "月之领主.txt");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn save_load_roundtrip() {
        let root = fixture();
        let mut idx = built(&root);
        idx.built_at = 42;
        let file = root.with_extension("idx");
        idx.save(&file).unwrap();
        let back = Index::load(&file).unwrap();
        assert_eq!((back.len(), back.built_at, back.roots.clone()), (idx.len(), 42, idx.roots.clone()));
        assert_eq!(back.search(&parse("yzlz"), 1).len(), 1);
        fs::write(&file, b"garbage").unwrap();
        assert!(Index::load(&file).is_err());
        let _ = fs::remove_file(file);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn topk_keeps_best() {
        let mut t = TopK::new(2);
        for x in [(5, 0), (9, 1), (7, 2), (9, 3)] {
            t.push(x);
        }
        assert_eq!(t.into_sorted(), vec![(1, 9), (3, 9)]);
    }

    #[test]
    fn excludes_by_name_and_prefix() {
        let ex = Excludes::new(&["C:\\Windows".into(), ".git".into()]);
        assert!(ex.excludes(Path::new("C:\\Windows\\System32\\a.dll")));
        assert!(ex.excludes(Path::new("C:\\windows")));
        assert!(!ex.excludes(Path::new("C:\\WindowsApps2\\x")));
        assert!(ex.excludes(Path::new("D:\\proj\\.git\\HEAD")));
        assert!(!ex.excludes(Path::new("D:\\proj\\src\\main.rs")));
    }
}
