use crate::scan::{self, Candidate, Progress, TARGETS};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::Ordering::Relaxed,
        mpsc::{self, Receiver},
    },
    thread,
};

pub fn display_path(path: &Path) -> String {
    let path = path.to_string_lossy();
    #[cfg(windows)]
    {
        if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}");
        }
        if let Some(local) = path.strip_prefix(r"\\?\") {
            return local.to_owned();
        }
    }
    path.into_owned()
}

pub fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    format!("{value:.1} {unit}")
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Ready,
    Incomplete,
    Removing,
    Removed,
    Failed(String),
}

pub struct Row {
    pub item: Candidate,
    pub path: String,
    pub selected: bool,
    pub status: Status,
}

enum Event {
    Found(Candidate),
    Scanned(io::Result<PathBuf>),
    Removed(usize, io::Result<()>),
    Finished,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Sort {
    Directory,
    Size,
    Status,
}

pub struct State {
    pub input: String,
    pub targets: Vec<bool>,
    pub rows: Vec<Row>,
    pub message: String,
    pub error: bool,
    pub sort: Sort,
    pub descending: bool,
    pub progress: Option<Arc<Progress>>,
    root: Option<PathBuf>,
    events: Option<Receiver<Event>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            input: std::env::current_dir()
                .ok()
                .and_then(|path| path.into_os_string().into_string().ok())
                .unwrap_or_default(),
            targets: TARGETS.iter().map(|t| t.2).collect(),
            rows: vec![],
            message: String::new(),
            error: false,
            sort: Sort::Size,
            descending: true,
            progress: None,
            root: None,
            events: None,
        }
    }
}

impl State {
    pub fn busy(&self) -> bool {
        self.events.is_some()
    }

    pub fn removing(&self) -> bool {
        self.busy() && self.progress.is_none()
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.root = None;
        self.message.clear();
        self.error = false;
    }

    pub fn scan(&mut self) {
        if self.busy() || self.input.trim().is_empty() {
            return;
        }
        self.clear();
        let dir = PathBuf::from(&self.input);
        let names: Vec<_> = TARGETS
            .iter()
            .zip(&self.targets)
            .filter_map(|(target, &on)| on.then_some(target.0))
            .collect();
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        self.events = Some(rx);
        self.progress = Some(progress.clone());
        thread::spawn(move || {
            let result = scan::run(&dir, &names, &progress, |item| {
                let _ = tx.send(Event::Found(item));
            });
            let _ = tx.send(Event::Scanned(result));
        });
    }

    pub fn selection(&self) -> (usize, u64) {
        self.rows
            .iter()
            .filter(|r| r.selected)
            .fold((0, 0), |(n, b), row| {
                (n + 1, b.saturating_add(row.item.bytes))
            })
    }

    pub fn remove_selected(&mut self) {
        if self.busy() {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        // Indices remain stable until Finished. The table cannot sort during removal.
        let mut jobs = vec![];
        for (i, row) in self.rows.iter_mut().enumerate() {
            if row.selected && row.status == Status::Ready {
                row.status = Status::Removing;
                row.selected = false;
                jobs.push((i, row.item.clone()));
            }
        }
        if jobs.is_empty() {
            return;
        }
        self.error = false;
        self.message = "Removing directories…".into();
        let (tx, rx) = mpsc::channel();
        self.events = Some(rx);
        thread::spawn(move || {
            for (i, item) in jobs {
                if tx.send(Event::Removed(i, item.remove(&root))).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::Finished);
        });
    }

    pub fn sort_rows(&mut self) {
        if self.removing() {
            return;
        }
        self.rows.sort_unstable_by(|a, b| {
            let cmp = match self.sort {
                Sort::Size => a.item.bytes.cmp(&b.item.bytes),
                Sort::Directory => a.path.cmp(&b.path),
                Sort::Status => a.status.cmp(&b.status),
            }
            .then_with(|| a.path.cmp(&b.path));
            if self.descending { cmp.reverse() } else { cmp }
        });
    }

    pub fn poll(&mut self) {
        if let Some(p) = &self.progress {
            self.message = if p.cancelled.load(Relaxed) {
                "Stopping…".into()
            } else {
                format!(
                    "Scanning  ·  {} directories checked",
                    p.visited.load(Relaxed)
                )
            };
        }
        // Limit work per frame even when thousands of tiny directories match.
        for _ in 0..512 {
            let Some(rx) = &self.events else { break };
            let event = match rx.try_recv() {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.message = "Background worker stopped. Scan again.".into();
                    self.error = true;
                    self.events = None;
                    self.root = None;
                    self.progress = None;
                    break;
                }
            };
            match event {
                Event::Found(item) => self.rows.push(Row {
                    path: display_path(&item.path),
                    status: if item.error.is_some() {
                        Status::Incomplete
                    } else {
                        Status::Ready
                    },
                    item,
                    selected: false,
                }),
                Event::Scanned(result) => {
                    let progress = self.progress.take().unwrap();
                    self.events = None;
                    match result {
                        Ok(root) => {
                            self.root = Some(root);
                            self.message = if progress.cancelled.load(Relaxed) {
                                "Scan stopped  ·  Partial results".into()
                            } else {
                                "Scan complete".into()
                            };
                            let skipped = progress.skipped.load(Relaxed);
                            if skipped > 0 {
                                self.message +=
                                    &format!("  ·  {skipped} unreadable entries skipped");
                            }
                        }
                        Err(e) => {
                            self.error = true;
                            self.message = format!("Cannot scan directory. {e}");
                        }
                    }
                    self.sort_rows();
                }
                Event::Removed(i, result) => {
                    self.rows[i].status = match result {
                        Ok(()) => Status::Removed,
                        Err(e) => Status::Failed(e.to_string()),
                    };
                }
                Event::Finished => {
                    self.events = None;
                    let removed = self
                        .rows
                        .iter()
                        .filter(|r| r.status == Status::Removed)
                        .count();
                    let failed = self
                        .rows
                        .iter()
                        .filter(|r| matches!(r.status, Status::Failed(_)))
                        .count();
                    self.message = format!("{removed} removed");
                    if failed > 0 {
                        self.message +=
                            &format!("  ·  {failed} failed. Hover over the status for details.");
                        self.error = true;
                    }
                    self.sort_rows();
                }
            }
        }
    }
}
