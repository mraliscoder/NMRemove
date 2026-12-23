use file_id::{FileId, get_file_id};
use rayon::ScopeFifo;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    time::SystemTime,
};

pub const TARGETS: &[(&str, &str, bool)] = &[
    ("node_modules", "JavaScript dependencies", true),
    (".venv", "Python virtual environment", true),
    ("__pycache__", "Python bytecode", true),
    (".pytest_cache", "pytest cache", true),
    (".mypy_cache", "mypy cache", true),
    (".ruff_cache", "Ruff cache", true),
    (".next", "Next.js output", true),
    (".nuxt", "Nuxt output", true),
    (".parcel-cache", "Parcel cache", true),
    (".turbo", "Turborepo cache", true),
    ("venv", "Python virtual environment", false),
    ("target", "Rust or Maven output", false),
    ("vendor", "Vendored dependencies", false),
];

#[derive(Default)]
pub struct Progress {
    pub cancelled: AtomicBool,
    pub visited: AtomicUsize,
    pub skipped: AtomicUsize,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub path: PathBuf,
    pub bytes: u64,
    pub error: Option<String>,
    id: Option<(FileId, Option<SystemTime>)>,
}

// Windows junctions and mount points can look like normal directories.
fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

fn identity(path: &Path) -> io::Result<(FileId, Option<SystemTime>)> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || is_link(&meta) {
        return Err(io::Error::other("Expected a regular directory"));
    }
    Ok((get_file_id(path)?, meta.created().ok()))
}

impl Candidate {
    pub fn remove(&self, root: &Path) -> io::Result<()> {
        // Both paths start at the canonical scan root. Reject stale scan results,
        // including a directory redirected through a newly created parent link.
        if self.error.is_some()
            || self.path == root
            || !self.path.starts_with(root)
            || self.path.canonicalize()? != self.path
            || Some(identity(&self.path)?) != self.id
        {
            return Err(io::Error::other(
                "Directory changed or incomplete. Scan again.",
            ));
        }
        fs::remove_dir_all(&self.path)
    }
}

struct Scan<'a> {
    names: &'a [&'static str],
    progress: &'a Progress,
    report: &'a (dyn Fn(Candidate) + Sync),
}

pub fn run(
    root: &Path,
    names: &[&'static str],
    progress: &Progress,
    report: impl Fn(Candidate) + Sync,
) -> io::Result<PathBuf> {
    let root = root.canonicalize()?;
    fs::read_dir(&root)?;
    let scan = Scan {
        names,
        progress,
        report: &report,
    };
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(2, 8);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(io::Error::other)?;
    pool.scope_fifo(|scope| scan.visit(scope, &root));
    Ok(root)
}

impl Scan<'_> {
    fn visit<'s>(&'s self, scope: &ScopeFifo<'s>, dir: &Path) {
        if self.progress.cancelled.load(Relaxed) {
            return;
        }
        let skip = || {
            self.progress.skipped.fetch_add(1, Relaxed);
        };
        let Ok(entries) = fs::read_dir(dir) else {
            skip();
            return;
        };
        self.progress.visited.fetch_add(1, Relaxed);
        for entry in entries {
            if self.progress.cancelled.load(Relaxed) {
                break;
            }
            let Ok(entry) = entry else {
                skip();
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                skip();
                continue;
            };
            if !kind.is_dir() {
                continue;
            }
            #[cfg(windows)]
            match entry.metadata() {
                Ok(meta) if is_link(&meta) => continue,
                Err(_) => {
                    skip();
                    continue;
                }
                _ => {}
            }
            let name = entry.file_name();
            if matches!(name.to_str(), Some(".git" | ".hg" | ".svn")) {
                continue;
            }
            let matched = self.names.iter().any(|n| OsStr::new(n) == name);
            let path = entry.path();
            scope.spawn_fifo(move |scope| {
                if matched {
                    self.measure(path);
                } else {
                    self.visit(scope, &path);
                }
            });
        }
    }

    // Measure the entire subtree as one result. Never enqueue its descendants
    // as separate matches, even if they have other selected names.
    fn measure(&self, path: PathBuf) {
        if self.progress.cancelled.load(Relaxed) {
            return;
        }
        let mut candidate = Candidate {
            path,
            id: None,
            bytes: 0,
            error: None,
        };
        let result = self.sum_files(&mut candidate);
        if !self.progress.cancelled.load(Relaxed) {
            candidate.error = result.err().map(|e| e.to_string());
            (self.report)(candidate);
        }
    }

    fn sum_files(&self, candidate: &mut Candidate) -> io::Result<()> {
        if candidate.path.to_str().is_none() {
            return Err(io::Error::other("Cannot display this path unambiguously"));
        }
        candidate.id = Some(identity(&candidate.path)?);
        // A recursive delete could empty a filesystem mounted inside the match.
        // Compare with the parent so the match itself cannot be a separate device.
        #[cfg(unix)]
        let device = fs::metadata(candidate.path.parent().unwrap())?.dev();
        let mut stack = vec![candidate.path.clone()];
        while let Some(dir) = stack.pop() {
            if self.progress.cancelled.load(Relaxed) {
                break;
            }
            #[cfg(unix)]
            if fs::symlink_metadata(&dir)?.dev() != device {
                return Err(io::Error::other("Contains a separate mounted filesystem"));
            }
            self.progress.visited.fetch_add(1, Relaxed);
            for entry in fs::read_dir(dir)? {
                if self.progress.cancelled.load(Relaxed) {
                    break;
                }
                let entry = entry?;
                let meta = entry.metadata()?;
                if is_link(&meta) {
                    continue;
                }
                if meta.is_dir() {
                    stack.push(entry.path());
                } else if meta.is_file() {
                    candidate.bytes = candidate.bytes.saturating_add(meta.len());
                }
            }
        }
        Ok(())
    }
}
