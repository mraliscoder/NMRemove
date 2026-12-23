use crate::{
    scan,
    state::{State, Status},
};
use eframe::egui;
use std::{
    fs,
    path::Path,
    sync::{Mutex, atomic::Ordering},
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn file(path: impl AsRef<Path>, content: &str) {
    fs::create_dir_all(path.as_ref().parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn collect(dir: &Path) -> Vec<scan::Candidate> {
    let found = Mutex::new(vec![]);
    scan::run(
        dir,
        &["node_modules", ".venv"],
        &scan::Progress::default(),
        |item| found.lock().unwrap().push(item),
    )
    .unwrap();
    found.into_inner().unwrap()
}

#[test]
fn defaults_to_current_directory_without_starting_a_scan() {
    let app = crate::gui::App::default();
    assert_eq!(
        Path::new(&app.state.input),
        std::env::current_dir().unwrap()
    );
    assert!(!app.state.busy());
}

#[test]
fn counts_each_tree_once_and_never_selects_root() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("node_modules");
    file(
        dir.join("app/node_modules/lib/node_modules/dep/index.js"),
        "123",
    );
    file(dir.join("app/node_modules/.venv/other"), "4567");
    file(dir.join("app/node_modules_old/unrelated"), "hi");
    file(dir.join(".git/archive/.venv/file"), "hi");
    file(dir.join("node_modules"), "ordinary file");
    let rows = collect(&dir);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].bytes, 7);
    assert!(rows[0].path.ends_with("app/node_modules"));
    assert!(rows[0].remove(&rows[0].path).is_err());
    assert!(rows[0].remove(&dir.join("other")).is_err());
}

#[test]
fn stale_result_does_not_remove_replacement() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join(".venv");
    fs::create_dir(&path).unwrap();
    let rows = collect(tmp.path());
    fs::rename(&path, tmp.path().join("old")).unwrap();
    file(path.join("important"), "keep");
    assert!(rows[0].remove(&tmp.path().canonicalize().unwrap()).is_err());
    assert!(path.join("important").exists());
}

#[test]
fn links_do_not_expand_scope() {
    let tmp = tempdir().unwrap();
    let outside = tempdir().unwrap();
    file(outside.path().join(".venv/keep"), "keep");
    let target = tmp.path().join("node_modules");
    file(target.join("regular"), "123");
    for link in [
        tmp.path().join(".venv"),
        tmp.path().join("alias"),
        target.join("inner"),
    ] {
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), link).unwrap();
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd.exe")
                .args(["/D", "/C", "mklink", "/J"])
                .arg(&link)
                .arg(outside.path())
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let rows = collect(tmp.path());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].bytes, 3);
    rows[0].remove(&tmp.path().canonicalize().unwrap()).unwrap();
    assert!(outside.path().join(".venv/keep").exists());
}

fn wait_until_idle(state: &mut State) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while state.busy() {
        assert!(Instant::now() < deadline);
        state.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn removes_only_checked_rows_and_reports_failures() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for dir in [
        "one/node_modules",
        "two/.venv",
        "three/.pytest_cache",
        "four/.next",
        "five/target",
    ] {
        file(root.join(dir).join("file"), "abc");
    }
    let mut state = State::default();
    state.input = root.display().to_string();
    state.scan();
    wait_until_idle(&mut state);
    assert_eq!(state.rows.len(), 4);
    for row in &mut state.rows {
        row.selected = !row.item.path.ends_with(".next");
    }
    assert_eq!(state.selection(), (3, 9));
    fs::rename(root.join("two/.venv"), root.join("two/renamed")).unwrap();
    state.remove_selected();
    wait_until_idle(&mut state);
    assert_eq!(
        state
            .rows
            .iter()
            .filter(|r| r.status == Status::Removed)
            .count(),
        2
    );
    assert!(
        state
            .rows
            .iter()
            .any(|r| matches!(r.status, Status::Failed(_)))
    );
    assert!(!root.join("one/node_modules").exists());
    assert!(!root.join("three/.pytest_cache").exists());
    for name in ["two/renamed", "four/.next", "five/target"] {
        assert!(root.join(name).join("file").exists());
    }
}

#[test]
fn handles_cancellation_and_invalid_roots() {
    let tmp = tempdir().unwrap();
    fs::create_dir(tmp.path().join(".venv")).unwrap();
    let progress = scan::Progress::default();
    progress.cancelled.store(true, Ordering::Relaxed);
    scan::run(tmp.path(), &[".venv"], &progress, |_| panic!()).unwrap();
    assert_eq!(progress.visited.load(Ordering::Relaxed), 0);
    assert!(scan::run(&tmp.path().join("missing"), &[], &progress, |_| panic!()).is_err());
}

#[test]
fn gui_requires_confirmation_and_can_cancel() {
    use egui::{Context, Event, RawInput, Rect, Shape, vec2};
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("node_modules");
    file(path.join("index.js"), "sample");
    let ctx = Context::default();
    crate::theme::setup(&ctx);
    let mut app = crate::gui::App::default();
    app.state.input = tmp.path().display().to_string();
    let frame = |app: &mut crate::gui::App, events| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(960., 660.))),
                events,
                ..Default::default()
            },
            |ctx| app.show(ctx),
        )
    };
    let click = |app: &mut crate::gui::App, label: &str| {
        frame(app, vec![]);
        let output = frame(app, vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
            .unwrap_or_else(|| panic!("Cannot find {label}"));
        for pressed in [true, false] {
            frame(
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    };
    click(&mut app, "Scan");
    wait_until_idle(&mut app.state);
    click(&mut app, "node_modules");
    assert_eq!(app.state.selection(), (1, 6));
    click(&mut app, "Remove");
    click(&mut app, "Cancel");
    assert!(path.exists());
    click(&mut app, "Remove");
    click(&mut app, "Remove permanently");
    wait_until_idle(&mut app.state);
    assert!(!path.exists());
    assert!(app.state.rows[0].status == Status::Removed);
}
