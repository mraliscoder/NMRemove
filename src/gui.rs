use crate::{
    scan::TARGETS,
    state::{Sort, State, Status, size},
    theme::*,
};
use eframe::egui::*;
use egui_extras::{Column, TableBuilder};
use std::{sync::atomic::Ordering::Relaxed, time::Duration};

#[derive(Default)]
pub struct App {
    pub state: State,
    options: Option<Vec<bool>>,
    confirm: bool,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.show(ctx);
    }
}

impl App {
    pub fn show(&mut self, ctx: &Context) {
        let s = &mut self.state;
        s.poll();
        if s.busy() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if s.removing() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                s.message = "Finishing removal before you can close the window…".into();
            } else if let Some(p) = &s.progress {
                p.cancelled.store(true, Relaxed);
            }
        }

        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(24))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    logo(ui);
                    ui.label(RichText::new("NMRemove").size(24.).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let count = s.targets.iter().filter(|&&b| b).count();
                        if action(
                            ui,
                            &format!("Scan targets  ·  {count}"),
                            146.,
                            WHITE,
                            !s.busy(),
                        )
                        .clicked()
                        {
                            self.options = Some(s.targets.clone());
                        }
                    });
                });
                ui.add_space(12.);
                controls(ui, s);
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Results").size(18.).strong());
                    let total = s
                        .rows
                        .iter()
                        .filter(|r| r.status == Status::Ready)
                        .fold(0u64, |sum, r| sum.saturating_add(r.item.bytes));
                    ui.label(
                        RichText::new(format!("{} found  ·  {} ready", s.rows.len(), size(total)))
                            .size(14.)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            Label::new(RichText::new(&s.message).size(14.).color(if s.error {
                                RED
                            } else {
                                MUTED
                            }))
                            .truncate(),
                        )
                        .on_hover_text(&s.message);
                        if s.busy() {
                            ui.add(Spinner::new().size(15.).color(TEAL));
                        }
                    });
                });
                ui.add_space(3.);
                let height = ui.available_height() - 62.;
                card()
                    .inner_margin(Margin::symmetric(14, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.set_height(height - 14.);
                        results(ui, s);
                    });
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    let (n, bytes) = s.selection();
                    ui.label(RichText::new(format!("{n} selected")).strong());
                    ui.label(RichText::new(size(bytes)).color(if n > 0 { TEAL } else { MUTED }));
                    if n > 0 && ui.link("Clear selection").clicked() {
                        for row in &mut s.rows {
                            row.selected = false;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action(ui, "Remove", 118., RED, n > 0 && !s.busy()).clicked() {
                            self.confirm = true;
                        }
                    });
                });
            });

        if let Some(targets) = &mut self.options {
            let response = modal("targets").show(ctx, |ui| target_picker(ui, targets));
            if response.should_close() || response.inner == Some(false) {
                self.options = None;
            } else if response.inner == Some(true) {
                if *targets != s.targets {
                    s.targets = targets.clone();
                    s.clear();
                }
                self.options = None;
            }
        } else if self.confirm {
            let response = modal("confirm").show(ctx, |ui| confirm(ui, s));
            if response.should_close() || response.inner.is_some() {
                self.confirm = false;
                if response.inner == Some(true) {
                    s.remove_selected();
                }
            }
        }
    }
}

fn browse(input: &str) -> Option<std::path::PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title("Choose a directory to scan");
    if std::path::Path::new(input).is_dir() {
        dialog = dialog.set_directory(input);
    }
    dialog.pick_folder()
}

fn controls(ui: &mut Ui, s: &mut State) {
    ui.horizontal(|ui| {
        let width = ui.available_width() - 238.;
        let input = ui.add_enabled(
            !s.busy(),
            TextEdit::singleline(&mut s.input)
                .hint_text("Enter a directory path or browse…")
                .desired_width(width - 24.)
                .min_size(vec2(width, 38.))
                .margin(Margin::symmetric(12, 0))
                .vertical_align(Align::Center),
        );
        if input.changed() {
            s.clear();
        }
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if action(ui, "Browse…", 100., WHITE, !s.busy()).clicked()
            && let Some(path) = browse(&s.input)
        {
            s.clear();
            if let Some(text) = path.to_str() {
                s.input = text.to_owned();
            } else {
                s.input.clear();
                s.error = true;
                s.message = "This path is not valid Unicode.".into();
            }
        }
        if let Some(progress) = &s.progress {
            if action(ui, "Stop", 118., WHITE, !progress.cancelled.load(Relaxed)).clicked() {
                progress.cancelled.store(true, Relaxed);
            }
        } else if action(
            ui,
            "Scan",
            118.,
            TEAL,
            !s.busy() && !s.input.trim().is_empty(),
        )
        .clicked()
            || enter
        {
            s.scan();
        }
    });
}

fn results(ui: &mut Ui, s: &mut State) {
    let selectable = !s.busy();
    let mut sort = None;
    let empty_rect = ui.available_rect_before_wrap();
    let header_rect = Rect::from_min_size(empty_rect.min, vec2(empty_rect.width(), 36.));
    ui.painter().hline(
        header_rect.x_range(),
        header_rect.bottom(),
        Stroke::new(1_f32, LINE),
    );
    ui.spacing_mut().item_spacing.y = 2.;
    TableBuilder::new(ui)
        .striped(false)
        .auto_shrink([false, false])
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::exact(25.))
        .column(Column::remainder().clip(true))
        .column(Column::exact(114.))
        .column(Column::exact(110.))
        .header(36., |mut head| {
            head.col(|ui| {
                let ready = s.rows.iter().filter(|r| r.status == Status::Ready).count();
                let selected = s.rows.iter().filter(|r| r.selected).count();
                let mut all = ready > 0 && ready == selected;
                if ui
                    .add_enabled(
                        selectable && ready > 0,
                        Checkbox::without_text(&mut all)
                            .indeterminate(selected > 0 && selected < ready),
                    )
                    .on_hover_text("Select all ready directories")
                    .changed()
                {
                    for r in &mut s.rows {
                        r.selected = all && r.status == Status::Ready;
                    }
                }
            });
            for (key, name) in [
                (Sort::Directory, "Directory"),
                (Sort::Size, "Size"),
                (Sort::Status, "Status"),
            ] {
                head.col(|ui| {
                    let label = RichText::new(name).size(14.).strong().color(MUTED);
                    let response =
                        ui.add_enabled(selectable, Label::new(label).sense(Sense::click()));
                    if s.sort == key {
                        let c = response.rect.right_center() + vec2(12., 0.);
                        let dy = if s.descending { 2. } else { -2. };
                        ui.painter().add(Shape::line(
                            vec![c + vec2(-4., -dy), c + vec2(0., dy), c + vec2(4., -dy)],
                            Stroke::new(1.6_f32, TEAL),
                        ));
                    }
                    if response.clicked() {
                        sort = Some(key);
                    }
                });
            }
        })
        .body(|body| {
            body.rows(55., s.rows.len(), |mut row| {
                let entry = &mut s.rows[row.index()];
                let can_check = selectable && entry.status == Status::Ready;
                row.set_selected(entry.selected);
                row.col(|ui| {
                    ui.add_enabled(can_check, Checkbox::without_text(&mut entry.selected));
                });
                row.col(|ui| {
                    let cell = ui.max_rect();
                    ui.style_mut().interaction.selectable_labels = false;
                    folder(ui, false);
                    ui.vertical(|ui| {
                        ui.add_space(9.);
                        let name = entry
                            .item
                            .path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy();
                        ui.label(RichText::new(name).strong());
                        ui.add(
                            Label::new(RichText::new(&entry.path).size(13.).color(MUTED))
                                .truncate(),
                        )
                        .on_hover_text(&entry.path);
                    });
                    if can_check
                        && ui
                            .interact(cell, ui.id().with("toggle"), Sense::click())
                            .on_hover_text(&entry.path)
                            .clicked()
                    {
                        entry.selected = !entry.selected;
                    }
                });
                row.col(|ui| {
                    if entry.status == Status::Incomplete {
                        ui.label("—");
                    } else {
                        ui.label(size(entry.item.bytes));
                    }
                });
                row.col(|ui| {
                    let (label, color, detail) = match &entry.status {
                        Status::Ready => ("Ready", TEAL, None),
                        Status::Removing => ("Removing", MUTED, None),
                        Status::Incomplete => ("Incomplete", RED, entry.item.error.as_deref()),
                        Status::Failed(err) => ("Failed", RED, Some(err.as_str())),
                        Status::Removed => ("Removed", MUTED, None),
                    };
                    let fill = if color == TEAL {
                        MINT
                    } else if color == RED {
                        Color32::from_rgb(255, 235, 237)
                    } else {
                        BG
                    };
                    let text =
                        ui.painter()
                            .layout_no_wrap(label.into(), FontId::proportional(13.), color);
                    let (rect, response) =
                        ui.allocate_exact_size(text.size() + vec2(20., 9.), Sense::hover());
                    ui.painter().rect_filled(rect, 12, fill);
                    ui.painter().galley(rect.min + vec2(10., 4.5), text, color);
                    if let Some(err) = detail {
                        response.on_hover_text(err);
                    }
                });
            });
        });
    if let Some(key) = sort {
        s.descending = if s.sort == key {
            !s.descending
        } else {
            key == Sort::Size
        };
        s.sort = key;
        s.sort_rows();
    }
    if s.rows.is_empty() {
        let center = empty_rect.center() + vec2(0., 18.);
        let rect = Rect::from_center_size(center, vec2(empty_rect.width(), 146.));
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.vertical_centered(|ui| {
                folder(ui, true);
                ui.add_space(9.);
                let (title, hint) = if s.busy() {
                    (
                        "Scanning directories…",
                        "Matches appear here as their sizes are calculated.",
                    )
                } else if s.error {
                    (
                        "Couldn’t scan this directory",
                        "Check the path and read permissions, then try again.",
                    )
                } else if !s.message.is_empty() {
                    (
                        "No matches found",
                        "Try a different folder or change the scan targets.",
                    )
                } else if s.input.trim().is_empty() {
                    (
                        "Choose a directory to scan",
                        "Find dependencies and caches like node_modules and .venv.",
                    )
                } else {
                    (
                        "Ready to scan",
                        "Click Scan to search the selected directory.",
                    )
                };
                ui.label(RichText::new(title).size(19.).strong());
                ui.label(RichText::new(hint).size(14.).color(MUTED));
            });
        });
    }
}

fn modal(name: &str) -> Modal {
    Modal::new(Id::new(name)).frame(card().inner_margin(22))
}

fn target_picker(ui: &mut Ui, targets: &mut [bool]) -> Option<bool> {
    ui.set_width(440.);
    ui.heading("Scan targets");
    ui.label(
        RichText::new("Match exact directory names. Changes clear the current results.")
            .color(MUTED),
    );
    ui.add_space(4.);
    ScrollArea::vertical()
        .max_height(ui.ctx().screen_rect().height() - 230.)
        .show(ui, |ui| {
            for ((name, detail, _), on) in TARGETS.iter().zip(targets.iter_mut()) {
                ui.horizontal(|ui| {
                    ui.checkbox(on, RichText::new(*name).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(*detail).size(14.).color(MUTED));
                    });
                });
            }
        });
    ui.separator();
    ui.horizontal(|ui| {
        if ui.link("Reset defaults").clicked() {
            for (on, t) in targets.iter_mut().zip(TARGETS) {
                *on = t.2;
            }
        }
        buttons(ui, "Apply", TEAL, targets.iter().any(|b| *b))
    })
    .inner
}

fn confirm(ui: &mut Ui, s: &State) -> Option<bool> {
    ui.set_width(510.);
    let (n, bytes) = s.selection();
    ui.heading(format!(
        "Remove {}?",
        if n == 1 {
            "1 directory".into()
        } else {
            format!("{n} directories")
        }
    ));
    ui.label(format!("This permanently deletes the selected directories and all their contents ({}). This cannot be undone.", size(bytes)));
    ui.add_space(5.);
    ScrollArea::vertical()
        .max_height(ui.ctx().screen_rect().height() * 0.45)
        .show(ui, |ui| {
            for row in s.rows.iter().filter(|row| row.selected) {
                ui.add(Label::new(RichText::new(&row.path).monospace().size(14.)).wrap());
            }
        });
    ui.separator();
    buttons(ui, "Remove permanently", RED, true)
}

fn buttons(ui: &mut Ui, text: &str, color: Color32, enabled: bool) -> Option<bool> {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if action(ui, text, 98., color, enabled).clicked() {
            Some(true)
        } else if action(ui, "Cancel", 90., WHITE, true).clicked() {
            Some(false)
        } else {
            None
        }
    })
    .inner
}
