use eframe::egui::*;

pub const INK: Color32 = Color32::from_rgb(28, 40, 58);
pub const MUTED: Color32 = Color32::from_rgb(92, 107, 126);
pub const LINE: Color32 = Color32::from_rgb(214, 223, 231);
pub const BG: Color32 = Color32::from_rgb(245, 248, 251);
pub const TEAL: Color32 = Color32::from_rgb(0, 115, 104);
pub const MINT: Color32 = Color32::from_rgb(222, 245, 239);
pub const RED: Color32 = Color32::from_rgb(191, 48, 65);
pub const WHITE: Color32 = Color32::WHITE;

pub fn setup(ctx: &Context) {
    let mut visuals = Visuals::light();
    visuals.override_text_color = Some(INK);
    visuals.panel_fill = BG;
    visuals.window_fill = WHITE;
    visuals.faint_bg_color = BG;
    visuals.extreme_bg_color = WHITE;
    visuals.selection.bg_fill = Color32::from_rgb(180, 226, 218);
    visuals.selection.stroke = Stroke::new(1.6_f32, TEAL);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, LINE);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, LINE);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, TEAL);
    visuals.widgets.active.bg_stroke = Stroke::new(1_f32, TEAL);
    visuals.widgets.inactive.weak_bg_fill = WHITE;
    visuals.widgets.hovered.weak_bg_fill = MINT;
    visuals.widgets.active.weak_bg_fill = MINT;
    visuals.widgets.inactive.bg_fill = WHITE;
    visuals.widgets.hovered.bg_fill = MINT;
    visuals.widgets.active.bg_fill = MINT;
    visuals.interact_cursor = Some(CursorIcon::PointingHand);
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(10., 8.);
        s.spacing.icon_width = 17.;
        s.spacing.icon_width_inner = 12.;
        s.spacing.button_padding = vec2(12., 6.);
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(22.));
    });
}

pub fn card() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1_f32, LINE))
        .corner_radius(12)
}

pub fn action(ui: &mut Ui, text: &str, width: f32, color: Color32, enabled: bool) -> Response {
    let filled = color != WHITE;
    let (fill, label) = if !enabled && filled {
        (Color32::from_rgb(228, 234, 240), MUTED)
    } else if filled {
        (color, WHITE)
    } else {
        (WHITE, INK)
    };
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(text).size(15.).color(label).strong())
            .fill(fill)
            .stroke(Stroke::new(1_f32, if filled { fill } else { LINE }))
            .corner_radius(8)
            .min_size(vec2(width, 38.)),
    )
}

pub fn logo(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10, TEAL);
    let c = rect.center();
    for y in [6., 1.] {
        p.add(Shape::line(
            vec![c + vec2(-11., y), c + vec2(0., y + 5.5), c + vec2(11., y)],
            Stroke::new(2_f32, Color32::from_rgb(153, 235, 214)),
        ));
    }
    p.add(Shape::convex_polygon(
        vec![
            c + vec2(-12., -5.),
            c + vec2(0., -11.),
            c + vec2(12., -5.),
            c + vec2(0., 1.),
        ],
        WHITE,
        Stroke::NONE,
    ));
}

pub fn folder(ui: &mut Ui, large: bool) {
    let scale = if large { 2.8 } else { 1. };
    let (rect, _) = ui.allocate_exact_size(vec2(26., 24.) * scale, Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let at = |x, y| c + vec2(x, y) * scale;
    let block = |x, y, w, h, fill| {
        p.rect_filled(
            Rect::from_min_size(at(x, y), vec2(w, h) * scale),
            2. * scale,
            fill,
        );
    };
    block(-11., -8., 10., 7., TEAL);
    block(-11., -5.5, 22., 14., TEAL);
    block(-9., -4., 18., 10., WHITE);
    block(-11., -2., 22., 11., Color32::from_rgb(85, 193, 172));
    if large {
        let center = at(9., 6.);
        p.line_segment([center, at(16., 13.)], Stroke::new(5_f32, INK));
        p.circle(center, 14., WHITE, Stroke::new(4_f32, INK));
        p.circle_filled(center, 8., MINT);
    }
}
