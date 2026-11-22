//! Private filename index. A generation cancels obsolete/disabled crawls; queries never walk a disk.
use super::local;
use exact_runner::Value;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};
#[derive(Clone)]
struct File {
    path: PathBuf,
    directory: bool,
}
#[derive(Default)]
struct Snapshot {
    entries: Vec<File>,
    running: bool,
    skipped: usize,
    limited: bool,
}
#[derive(Default)]
pub struct Files {
    key: String,
    generation: Arc<AtomicU64>,
    snapshot: Arc<Mutex<Snapshot>>,
}
impl Drop for Files {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
}
impl Files {
    pub fn stop(&mut self) {
        if !self.key.is_empty() {
            self.generation.fetch_add(1, Ordering::Relaxed);
            self.key.clear();
            if let Ok(mut s) = self.snapshot.lock() {
                s.running = false;
            }
        }
    }
    pub fn search(&mut self, roots: &str, exclusions: &str, query: &str, revision: f64) -> Value {
        let key = format!("{roots}\n{exclusions}\n{revision}");
        if self.key != key {
            self.key = key;
            self.start(roots, exclusions);
        }
        let Ok(s) = self.snapshot.lock() else {
            return super::catalog_value(vec![], "File index is unavailable.");
        };
        let mut entries: Vec<_> = s
            .entries
            .iter()
            .filter(|f| local::matches(&f.path.to_string_lossy(), query))
            .collect();
        entries.sort_by_cached_key(|f| {
            (
                !f.directory,
                !f.path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase()
                    .starts_with(&query.to_lowercase()),
                f.path.to_string_lossy().to_lowercase(),
            )
        });
        let values = entries
            .into_iter()
            .take(150)
            .map(|f| {
                local::entry(
                    &format!("file:{}", f.path.display()),
                    &f.path.file_name().unwrap_or_default().to_string_lossy(),
                    &f.path.parent().unwrap_or(&f.path).to_string_lossy(),
                    if f.directory {
                        "symbol:sf/folder"
                    } else {
                        "symbol:sf/doc"
                    },
                    "",
                )
            })
            .collect();
        let notice = format!(
            "{}{} {} indexed · {} unreadable folders{}",
            if s.running { "Indexing… " } else { "" },
            s.entries.len(),
            if s.entries.len() == 1 {
                "file or folder"
            } else {
                "files and folders"
            },
            s.skipped,
            if s.limited {
                " · index limit reached; narrow your roots"
            } else {
                ""
            }
        );
        super::catalog_value(values, &notice)
    }
    fn start(&mut self, roots: &str, exclusions: &str) {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let control = self.generation.clone();
        let output = self.snapshot.clone();
        let roots: Vec<_> = roots
            .split(['\n', ','])
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(local::expand)
            .collect();
        let excluded:HashSet<String>="node_modules,.git,target,dist,build,.next,.turbo,Pods,.build,DerivedData,__pycache__,.venv,venv".split(',').chain(exclusions.split([',','\n'])).map(str::trim).filter(|x|!x.is_empty()).map(str::to_owned).collect();
        if let Ok(mut s) = output.lock() {
            *s = Snapshot {
                running: true,
                ..Default::default()
            };
        }
        thread::spawn(move || {
            let mut files = Vec::new();
            let mut skipped = 0;
            let mut seen = HashSet::new();
            let mut stack: Vec<_> = roots
                .into_iter()
                .map(|r| r.canonicalize().unwrap_or(r))
                .map(|r| (r, 0))
                .collect();
            while let Some((dir, depth)) = stack.pop() {
                if control.load(Ordering::Relaxed) != generation {
                    return;
                }
                if depth > 32 || !seen.insert(dir.clone()) {
                    continue;
                }
                let items = match std::fs::read_dir(&dir) {
                    Ok(v) => v,
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                };
                for item in items.flatten() {
                    if control.load(Ordering::Relaxed) != generation {
                        return;
                    }
                    let name = item.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') || excluded.contains(&name) {
                        continue;
                    }
                    let Ok(kind) = item.file_type() else {
                        continue;
                    };
                    if kind.is_symlink() {
                        continue;
                    }
                    let path = item.path();
                    let directory = kind.is_dir();
                    if kind.is_file() || directory {
                        files.push(File {
                            path: path.clone(),
                            directory,
                        });
                    }
                    if directory
                        && !["app", "framework", "bundle", "photoslibrary"]
                            .iter()
                            .any(|ext| path.extension().is_some_and(|e| e == *ext))
                    {
                        stack.push((path, depth + 1));
                    }
                    if files.len() >= 200_000 {
                        break;
                    }
                }
                if files.len() % 500 < 100
                    && let Ok(mut s) = output.lock()
                {
                    s.entries = files.clone();
                }
                if files.len() >= 200_000 {
                    break;
                }
            }
            if control.load(Ordering::Relaxed) == generation
                && let Ok(mut s) = output.lock()
            {
                *s = Snapshot {
                    limited: files.len() >= 200_000,
                    entries: files,
                    running: false,
                    skipped,
                };
            }
        });
    }
    pub fn path(&self, id: &str) -> Result<PathBuf, String> {
        let path = PathBuf::from(id.strip_prefix("file:").ok_or("Invalid file result.")?);
        self.snapshot
            .lock()
            .map_err(|_| "File index is unavailable.")?
            .entries
            .iter()
            .any(|f| f.path == path)
            .then_some(path)
            .ok_or_else(|| "This file result is no longer available. Search again.".into())
    }
}
