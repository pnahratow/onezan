//! The colours onezan paints itself (the notes area: falling notes, the staff, the strips, the
//! results card; marks in the windows), for the dark and the light theme, and the light
//! theme's widget fills.
//!
//! Light is paper, not screen white: a warm off-white with brown-grey ink, easier on the eyes
//! over a long practice than egui's near-white. Its greens, ambers and reds are deeper than the
//! dark theme's, which would be too faint on paper.

use egui::Color32;

pub struct Palette {
    /// The notes area's background.
    pub paper: Color32,
    /// Noteheads, clefs, the main text over the music.
    pub ink: Color32,
    /// Text that matters less, empty stars, labels.
    pub weak: Color32,
    /// Staff lines and bar lines.
    pub lines: Color32,
    /// The falling notes' grid: each C, each F, each beat.
    pub octave_line: Color32,
    pub fifth_line: Color32,
    pub beat_line: Color32,
    /// The line the falling notes are played at.
    pub hit_line: Color32,
    /// A falling note that was missed.
    pub missed_note: Color32,
    /// The empty part of a bar or gauge; a light that is off.
    pub track: Color32,
    pub cursor: Color32,
    pub good: Color32,
    pub fair: Color32,
    pub bad: Color32,
    /// The results card over the music, and its edge.
    pub card: Color32,
    pub card_edge: Color32,
    /// A switch that is on ([`crate::widgets::toggle`]): its fill, edge and text.
    pub switch_on: Color32,
    pub switch_on_edge: Color32,
    pub switch_on_text: Color32,
    pub star: Color32,
}

pub const DARK: Palette = Palette {
    paper: Color32::from_rgb(24, 24, 30),
    ink: Color32::from_gray(228),
    weak: Color32::from_gray(150),
    lines: Color32::from_gray(150),
    octave_line: Color32::from_rgb(52, 52, 62),
    fifth_line: Color32::from_rgb(36, 36, 44),
    beat_line: Color32::from_rgb(34, 34, 42),
    hit_line: Color32::from_rgb(190, 190, 205),
    missed_note: Color32::from_rgb(78, 78, 88),
    track: Color32::from_gray(64),
    cursor: Color32::from_rgb(96, 165, 250),
    good: Color32::from_rgb(74, 222, 128),
    fair: Color32::from_rgb(251, 191, 36),
    bad: Color32::from_rgb(239, 68, 68),
    card: Color32::from_rgba_premultiplied(13, 13, 18, 238),
    card_edge: Color32::from_gray(70),
    switch_on: Color32::from_rgb(37, 99, 200),
    switch_on_edge: Color32::from_rgb(96, 150, 240),
    switch_on_text: Color32::WHITE,
    star: Color32::from_rgb(250, 204, 21),
};

pub const LIGHT: Palette = Palette {
    paper: Color32::from_rgb(244, 239, 229),
    ink: Color32::from_rgb(46, 41, 36),
    weak: Color32::from_rgb(122, 113, 101),
    lines: Color32::from_rgb(132, 124, 112),
    octave_line: Color32::from_rgb(214, 205, 189),
    fifth_line: Color32::from_rgb(228, 220, 206),
    beat_line: Color32::from_rgb(232, 225, 212),
    hit_line: Color32::from_rgb(110, 101, 90),
    missed_note: Color32::from_rgb(200, 192, 178),
    track: Color32::from_rgb(218, 210, 196),
    cursor: Color32::from_rgb(37, 99, 235),
    good: Color32::from_rgb(21, 128, 61),
    fair: Color32::from_rgb(180, 83, 9),
    bad: Color32::from_rgb(185, 28, 28),
    card: Color32::from_rgba_premultiplied(236, 231, 220, 244),
    card_edge: Color32::from_rgb(200, 190, 174),
    switch_on: Color32::from_rgb(46, 96, 178),
    switch_on_edge: Color32::from_rgb(29, 62, 128),
    switch_on_text: Color32::from_rgb(250, 247, 240),
    star: Color32::from_rgb(202, 138, 4),
};

/// The palette for the theme `dark` or light.
pub const fn of(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

/// The palette for the theme a painter draws in.
pub fn of_painter(painter: &egui::Painter) -> &'static Palette {
    of(painter.ctx().global_style().visuals.dark_mode)
}

/// The light theme's widgets on paper: panels, windows, fields and buttons in warm off-whites
/// instead of egui's near-white greys.
pub fn paper_widgets(visuals: &mut egui::Visuals) {
    let rgb = Color32::from_rgb;
    visuals.panel_fill = rgb(238, 232, 220);
    visuals.window_fill = rgb(242, 237, 227);
    visuals.extreme_bg_color = rgb(248, 244, 236);
    visuals.faint_bg_color = rgb(232, 225, 212);
    visuals.code_bg_color = rgb(230, 223, 210);
    visuals.window_stroke.color = rgb(200, 190, 174);
    // Selected buttons and text in a soft blue, not egui's bright sky blue.
    visuals.selection.bg_fill = rgb(193, 211, 234);
    visuals.selection.stroke.color = rgb(29, 62, 128);
    let w = &mut visuals.widgets;
    // Labels in the ink's brown-grey rather than neutral grey.
    w.noninteractive.fg_stroke.color = rgb(58, 52, 45);
    w.inactive.fg_stroke.color = rgb(52, 46, 40);
    w.noninteractive.bg_fill = visuals.window_fill;
    w.noninteractive.weak_bg_fill = visuals.window_fill;
    w.noninteractive.bg_stroke.color = rgb(214, 205, 189);
    for (v, fill) in [
        (&mut w.inactive, rgb(228, 221, 207)),
        (&mut w.hovered, rgb(236, 230, 218)),
        (&mut w.active, rgb(216, 207, 191)),
        (&mut w.open, rgb(228, 221, 207)),
    ] {
        v.bg_fill = fill;
    }
}
