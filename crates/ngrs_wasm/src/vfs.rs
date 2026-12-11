use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VfsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: usize,
}

/// Extensible Virtual File System trait designed to support in-memory VFS today
/// and OPFS / Rust WebContainer WASI mounts in the future.
pub trait VfsBackend {
    fn read_file(&self, path: &str) -> Option<&str>;
    fn write_file(&mut self, path: &str, content: String);
    fn mkdir_p(&mut self, dir: &str);
    fn remove(&mut self, path: &str) -> usize;
    fn exists(&self, path: &str) -> bool;
    fn is_dir(&self, path: &str) -> bool;
    fn list_dir(&self, dir: &str) -> Vec<VfsEntry>;
}

#[derive(Debug, Default, Clone)]
pub struct MemoryVfs {
    pub files: BTreeMap<String, String>,
    pub dirs: BTreeSet<String>,
}

impl MemoryVfs {
    pub fn normalize(raw: &str) -> String {
        let mut parts: Vec<&str> = Vec::new();
        let cleaned = raw.replace('\\', "/");
        for seg in cleaned.split('/') {
            match seg {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                s => parts.push(s),
            }
        }
        if parts.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", parts.join("/"))
        }
    }

    pub fn resolve(cwd: &str, raw: &str) -> String {
        if raw.starts_with('/') {
            Self::normalize(raw)
        } else if cwd == "/" {
            Self::normalize(&format!("/{raw}"))
        } else {
            Self::normalize(&format!("{cwd}/{raw}"))
        }
    }

    pub fn from_map(files: BTreeMap<String, String>) -> Self {
        let mut vfs = Self {
            files: BTreeMap::new(),
            dirs: BTreeSet::new(),
        };
        vfs.dirs.insert("/".to_string());
        for (k, v) in files {
            vfs.write_file(&k, v);
        }
        vfs
    }

    fn ensure_parent_dirs(&mut self, norm_path: &str) {
        let mut cur = String::new();
        let segments: Vec<&str> = norm_path.trim_start_matches('/').split('/').collect();
        for seg in segments.iter().take(segments.len().saturating_sub(1)) {
            if seg.is_empty() {
                continue;
            }
            cur.push('/');
            cur.push_str(seg);
            self.dirs.insert(cur.clone());
        }
    }
}

impl VfsBackend for MemoryVfs {
    fn read_file(&self, path: &str) -> Option<&str> {
        let norm = Self::normalize(path);
        self.files.get(&norm).map(String::as_str)
    }

    fn write_file(&mut self, path: &str, content: String) {
        let norm = Self::normalize(path);
        self.dirs.insert("/".to_string());
        self.ensure_parent_dirs(&norm);
        self.files.insert(norm, content);
    }

    fn mkdir_p(&mut self, dir: &str) {
        let norm = Self::normalize(dir);
        self.dirs.insert("/".to_string());
        if norm == "/" {
            return;
        }
        let mut cur = String::new();
        for seg in norm.trim_start_matches('/').split('/') {
            if seg.is_empty() {
                continue;
            }
            cur.push('/');
            cur.push_str(seg);
            self.dirs.insert(cur.clone());
        }
    }

    fn remove(&mut self, path: &str) -> usize {
        let norm = Self::normalize(path);
        if norm == "/" {
            return 0;
        }
        let mut removed = 0;
        if self.files.remove(&norm).is_some() {
            removed += 1;
        }
        let prefix = format!("{norm}/");
        let file_keys: Vec<String> = self
            .files
            .keys()
            .filter(|k| k.starts_with(&prefix))
            .cloned()
            .collect();
        for k in file_keys {
            self.files.remove(&k);
            removed += 1;
        }
        if self.dirs.remove(&norm) {
            removed += 1;
        }
        let dir_keys: Vec<String> = self
            .dirs
            .iter()
            .filter(|d| d.starts_with(&prefix))
            .cloned()
            .collect();
        for d in dir_keys {
            self.dirs.remove(&d);
            removed += 1;
        }
        removed
    }

    fn exists(&self, path: &str) -> bool {
        let norm = Self::normalize(path);
        self.files.contains_key(&norm) || self.is_dir(&norm)
    }

    fn is_dir(&self, path: &str) -> bool {
        let norm = Self::normalize(path);
        if norm == "/" || self.dirs.contains(&norm) {
            return true;
        }
        let prefix = format!("{norm}/");
        self.files.keys().any(|k| k.starts_with(&prefix))
    }

    fn list_dir(&self, dir: &str) -> Vec<VfsEntry> {
        let norm = Self::normalize(dir);
        let prefix = if norm == "/" {
            "/".to_string()
        } else {
            format!("{norm}/")
        };

        let mut seen_dirs = BTreeSet::new();
        let mut entries = Vec::new();

        for d in &self.dirs {
            if let Some(rest) = d.strip_prefix(&prefix)
                && !rest.is_empty()
                && !rest.contains('/')
                && seen_dirs.insert(rest.to_string())
            {
                entries.push(VfsEntry {
                    name: rest.to_string(),
                    path: format!("{prefix}{rest}"),
                    is_dir: true,
                    size: 0,
                });
            }
        }

        for (p, content) in &self.files {
            if let Some(rest) = p.strip_prefix(&prefix) {
                if let Some((first, _)) = rest.split_once('/') {
                    if seen_dirs.insert(first.to_string()) {
                        entries.push(VfsEntry {
                            name: first.to_string(),
                            path: format!("{prefix}{first}"),
                            is_dir: true,
                            size: 0,
                        });
                    }
                } else if !rest.is_empty() {
                    entries.push(VfsEntry {
                        name: rest.to_string(),
                        path: p.clone(),
                        is_dir: false,
                        size: content.len(),
                    });
                }
            }
        }

        entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
        entries
    }
}
