use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Debug)]
pub struct DirNode {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub children: Vec<DirNode>,
}

impl DirNode {
    /// Follow a chain of child indices to reach the currently viewed folder in the tree.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn get_path(&self, indices: &[usize]) -> &DirNode {
        let mut cur = self;
        for &i in indices {
            if let Some(child) = cur.children.get(i) {
                cur = child;
            } else {
                break;
            }
        }
        cur
    }
}

/// Recursively measure a directory tree up to `max_depth` levels of detailed children
/// (deeper levels are summed into their parent folder's size so memory stays low).
pub fn scan_tree(root: &Path, cancel: &AtomicBool) -> Option<DirNode> {
    scan_node(root, 0, 6, cancel)
}

fn scan_node(path: &Path, depth: usize, max_depth: usize, cancel: &AtomicBool) -> Option<DirNode> {
    if cancel.load(Relaxed) {
        return None;
    }

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());

    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
    if meta.is_file() {
        return Some(DirNode {
            name,
            path: path.to_path_buf(),
            size_bytes: meta.len(),
            is_dir: false,
            children: Vec::new(),
        });
    }
    if !meta.is_dir() {
        return None;
    }

    if depth >= max_depth {
        let size_bytes = crate::cleaner::scan_dirs(&[path.to_path_buf()]).size_bytes;
        return Some(DirNode {
            name,
            path: path.to_path_buf(),
            size_bytes,
            is_dir: true,
            children: Vec::new(),
        });
    }

    let mut children = Vec::new();
    let mut total = 0u64;

    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.filter_map(|e| e.ok()) {
            if cancel.load(Relaxed) {
                return None;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_file() {
                if let Ok(m) = entry.metadata() {
                    let len = m.len();
                    total += len;
                    children.push(DirNode {
                        name: entry.file_name().to_string_lossy().to_string(),
                        path: entry.path(),
                        size_bytes: len,
                        is_dir: false,
                        children: Vec::new(),
                    });
                }
            } else if ft.is_dir() {
                if let Some(child) = scan_node(&entry.path(), depth + 1, max_depth, cancel) {
                    total += child.size_bytes;
                    children.push(child);
                }
            }
        }
    }

    children.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.name.cmp(&b.name))
    });

    Some(DirNode {
        name,
        path: path.to_path_buf(),
        size_bytes: total,
        is_dir: true,
        children,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn builds_sorted_dir_tree() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("cleanr_exp_test_{nanos}"));
        fs::create_dir_all(root.join("big_dir")).unwrap();
        fs::write(root.join("big_dir").join("a.bin"), vec![0u8; 4096]).unwrap();
        fs::write(root.join("small.txt"), vec![0u8; 512]).unwrap();

        let tree = scan_tree(&root, &AtomicBool::new(false)).unwrap();
        assert_eq!(tree.size_bytes, 4608);
        assert_eq!(tree.children.len(), 2);
        assert_eq!(tree.children[0].name, "big_dir");
        assert_eq!(tree.children[0].size_bytes, 4096);
        assert_eq!(tree.children[1].name, "small.txt");

        let _ = fs::remove_dir_all(&root);
    }
}
