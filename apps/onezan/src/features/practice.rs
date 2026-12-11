//! What the features with runs share: a run played through (the metronome's time or waiting
//! for the player), the app playing its notes, the switches for both, and how a run is drawn:
//! falling or on the staff, what to do before it, the count-in, and the results after.

use std::borrow::Cow;

use egui::{Color32, RichText};

use super::{Cx, Press, View, note_off, note_on};
use crate::i18n::tr;
use crate::note_names::NoteNames;
use crate::staff::Shown;
use crate::waterfall;
use onezan_music::song::{self, Run, Song};

/// The strip above the staff for what to do (start, the count-in), in points.
pub const STAFF_STRIP: f32 = 44.0;

/// A feature's runs: the one going (or just played through), and how they go.
#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "independent switches")]
pub struct Practice {
    pub run: Option<Run>,
    /// The notes wait at the keys until played; otherwise they keep the metronome's time.
    pub wait: bool,
    /// The app plays the notes through the instrument (for fun: normally you hear only what you
    /// play).
    pub play: bool,
    /// Played along without hearing the metronome (it keeps the time, silently).
    pub silent: bool,
    /// The run switched the metronome on, so it switches it off at its end.
    started_metronome: bool,
    /// The notes the app is playing now, as (key, velocity).
    sounding: Vec<(u8, u8)>,
    /// The run's beat at the last frame, to find the notes it passed since.
    last_beat: Option<f64>,
    /// The window's clock at the last frame, seconds.
    last_time: Option<f64>,
    /// The names falling from the notes just played, where the feature wants them
    /// ([`Stage::names`]).
    names: NoteNames,
}

impl Practice {
    /// The run while it goes (not yet played through).
    pub fn live(&self) -> Option<&Run> {
        self.run.as_ref().filter(|r| !r.finished())
    }

    pub fn running(&self) -> bool {
        self.live().is_some()
    }

    /// Whether the metronome should keep the time unheard now.
    pub fn silent_now(&self) -> bool {
        self.silent && self.live().is_some_and(|r| !r.wait)
    }

    /// The notes the app is playing now, as (key, velocity).
    pub fn sounding(&self) -> &[(u8, u8)] {
        &self.sounding
    }

    /// Starts `run`; playing along, with the metronome.
    pub fn start(&mut self, run: Run, cx: &Cx<'_>) {
        let wait = run.wait;
        self.run = Some(run);
        self.names.new_page();
        if !wait && let Some(m) = &cx.metronome {
            self.started_metronome = !m.is_on();
            // Before it starts, or its first click would sound.
            m.set_silent(self.silent_now());
            m.set_on(true);
        }
    }

    pub fn stop(&mut self, cx: &mut Cx<'_>) {
        self.end_metronome(cx);
        self.release_notes(cx);
        self.run = None;
    }

    /// Moves the run on by the frame: the metronome's time (a run played along stops with the
    /// metronome), the keys `presses`, the notes the app plays. `ahead`: the music is read ahead
    /// (the staff). `also` looks at the run going and says whether it stops. Returns whether
    /// the run is played through, to be judged.
    pub fn step(
        &mut self,
        cx: &mut Cx<'_>,
        presses: &[Press],
        ahead: bool,
        also: impl FnOnce(&mut Run) -> bool,
    ) -> bool {
        let dt = self.last_time.map_or(0.0, |t| (cx.time - t).clamp(0.0, 0.25));
        self.last_time = Some(cx.time);
        let mut stopped = false;
        if let Some(run) = self.run.as_mut().filter(|r| !r.finished()) {
            run.ahead = ahead;
            run.delay_secs = cx.key_delay_secs;
            let m = cx.metronome.as_ref();
            stopped = !run.wait && m.is_some_and(|m| !m.is_on());
            self.names.before(run);
            run.look(cx.time);
            run.advance(m.and_then(|m| m.beat_now()), dt * cx.bpm / 60.0, cx.bpm);
            for p in presses {
                run.press(p.key, p.velocity, p.ago, cx.bpm, cx.time);
            }
            self.names.after(run, cx.time);
            stopped |= also(run);
            cx.ctx.request_repaint();
        }
        if stopped {
            self.stop(cx);
        }
        self.play_notes(cx);
        if self.run.as_ref().is_some_and(Run::finished) {
            self.end_metronome(cx);
            self.release_notes(cx);
            return true;
        }
        false
    }

    /// Plays the notes the run passed since the last frame, when the app plays them (all of
    /// them, or the hand not practised): the ones ending first, so a repeated key sounds again.
    fn play_notes(&mut self, cx: &mut Cx<'_>) {
        let beat = self.live().map(Run::beat);
        let last = std::mem::replace(&mut self.last_beat, beat);
        let (Some(run), Some(now), Some(from)) = (&self.run, beat, last) else {
            return;
        };
        let (all, only) = (self.play, run.song.only);
        if !all && only.is_none() {
            return;
        }
        let (starts, ends) = run
            .song
            .between(from, now, |n| all || only.is_some_and(|h| h != n.hand));
        for key in ends {
            if let Some(i) = self.sounding.iter().position(|&(k, _)| k == key) {
                self.sounding.swap_remove(i);
                cx.play(note_off(key));
            }
        }
        for (key, velocity) in starts {
            self.sounding.push((key, velocity));
            cx.play(note_on(key, velocity));
        }
    }

    /// Stops every note the app is playing.
    fn release_notes(&mut self, cx: &mut Cx<'_>) {
        self.last_beat = None;
        for (key, _) in std::mem::take(&mut self.sounding) {
            cx.play(note_off(key));
        }
    }

    /// Switches the metronome off if the run switched it on.
    fn end_metronome(&mut self, cx: &Cx<'_>) {
        if std::mem::take(&mut self.started_metronome)
            && let Some(m) = &cx.metronome
        {
            m.set_on(false);
        }
    }

    /// Wait for me, and Play the notes.
    pub fn switches(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if crate::widgets::toggle(ui, &mut self.wait, tr!("practice-wait"))
            .on_hover_text(tr!("practice-wait-hint"))
            .clicked()
        {
            self.stop(cx);
        }
        if crate::widgets::toggle(ui, &mut self.play, tr!("practice-play"))
            .on_hover_text(tr!("practice-play-hint"))
            .clicked()
            && !self.play
        {
            self.release_notes(cx);
        }
    }

    /// The run's score, for the end of the controls row.
    pub fn score(&self) -> Option<RichText> {
        let r = self.run.as_ref()?;
        let (hit, all) = r.score();
        Some(RichText::new(tr!("practice-score", hit = hit, all = all, streak = r.streak)).monospace())
    }
}

/// How a feature's run is drawn.
pub struct Stage<'a> {
    /// What falls before a run starts (a run shows its own).
    pub song: Cow<'a, Song>,
    pub view: View,
    /// The key signature, on the staff.
    pub sig: i8,
    /// Room kept at the bottom of the staff's page, for the feature's own strip.
    pub bottom: f32,
    /// How a run starts: "Space", or "Space or a C major chord".
    pub start: String,
    /// The last run stopped for want of playing.
    pub idle: bool,
    /// What to say while a run goes (`None`: nothing).
    pub live: Option<String>,
    /// On the staff, each note got past lets its name fall (see `note_names`).
    pub names: bool,
}

/// Draws `practice`'s run (or `stage.song` before one) in `area` with what to do over it.
/// Returns the strip kept at the bottom of the staff's page, and the staff's lines shown (see
/// [`page`]).
pub fn draw(
    painter: &egui::Painter,
    area: egui::Rect,
    spans: &[(u8, f32, f32)],
    practice: &Practice,
    stage: &Stage<'_>,
    cx: &Cx<'_>,
) -> (egui::Rect, Vec<(f64, egui::Rect)>) {
    let run = practice.run.as_ref();
    let song = run.map_or_else(|| stage.song.as_ref(), |r| &r.song);
    let beat = run.map_or(-song::COUNT_IN, Run::beat);
    let staff = stage.view == View::Staff;
    let (strip, lines) = if staff {
        let (strip, shown) = page(painter, area, song, run, stage.sig, beat, stage.bottom);
        if stage.names {
            practice.names.drawn(shown.heads);
            practice.names.draw(painter, cx.time);
        }
        (strip, shown.lines)
    } else {
        waterfall::draw(painter, area, spans, song, run, beat, cx.bpm, cx.time, false);
        (egui::Rect::NOTHING, Vec::new())
    };
    let pal = crate::palette::of_painter(painter);
    // Over the falling notes in the middle; in the strip above the staff, smaller.
    let at = if staff {
        egui::pos2(area.center().x, STAFF_STRIP.mul_add(0.5, area.top()))
    } else {
        area.center()
    };
    let big = |text: String, size: f32| {
        painter.text(
            at,
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(if staff { size.min(24.0) } else { size }),
            pal.ink,
        );
    };
    let start = &stage.start;
    match run {
        None => big(
            if stage.idle {
                tr!("practice-stopped-idle", start = start)
            } else if practice.wait && staff {
                tr!("practice-start-wait-staff", start = start)
            } else if practice.wait {
                tr!("practice-start-wait", start = start)
            } else if practice.silent {
                tr!("practice-start-silent", start = start)
            } else {
                tr!("practice-start", start = start)
            },
            20.0,
        ),
        Some(r) if r.finished() => results_card(painter, area, r, start),
        Some(r) if !r.wait && r.beat() < 0.0 => {
            #[expect(clippy::cast_possible_truncation, reason = "a count-in of a few beats")]
            #[expect(clippy::as_conversions, reason = "no as-free f64 to i64 conversion")]
            let left = (-r.beat()).ceil() as i64;
            big(left.to_string(), 72.0);
        }
        Some(_) => {
            if let Some(text) = &stage.live {
                big(text.clone(), 18.0);
            }
        }
    }
    (strip, lines)
}

/// A message in the middle of `area` (over the staff: in the strip above it).
pub fn say(painter: &egui::Painter, area: egui::Rect, view: View, text: &str) {
    let at = match view {
        View::Staff => egui::pos2(area.center().x, STAFF_STRIP.mul_add(0.5, area.top())),
        View::Falling => area.center(),
    };
    painter.text(
        at,
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(20.0),
        crate::palette::of_painter(painter).ink,
    );
}

/// An empty area with `text` in the middle, where there is nothing to show.
pub fn nothing(painter: &egui::Painter, area: egui::Rect, text: &str) {
    let pal = crate::palette::of_painter(painter);
    painter.rect_filled(area, 0.0, pal.paper);
    painter.text(
        area.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(18.0),
        pal.weak,
    );
}

/// `song` on the staff as a page in key `sig`, with the strip above it for messages and
/// `bottom` points kept below it. Returns that bottom strip, and what is where on the page.
pub fn page(
    painter: &egui::Painter,
    area: egui::Rect,
    song: &Song,
    run: Option<&Run>,
    sig: i8,
    beat: f64,
    bottom: f32,
) -> (egui::Rect, Shown) {
    let pal = crate::palette::of_painter(painter);
    let colours = crate::staff::Colours {
        paper: pal.paper,
        ink: pal.ink,
        lines: pal.lines,
        cursor: pal.cursor,
        hit: pal.good,
        retry: pal.fair,
        missed: pal.bad,
    };
    painter.rect_filled(area, 0.0, pal.paper);
    let page = egui::Rect::from_min_max(
        egui::pos2(area.left(), area.top() + STAFF_STRIP),
        egui::pos2(area.right(), area.bottom() - bottom),
    );
    let shown = crate::staff::draw(painter, page, song, run, sig, beat, &colours);
    let strip = egui::Rect::from_min_max(egui::pos2(area.left(), area.bottom() - bottom), area.max);
    (strip, shown)
}
/// A grade's colour in the palette `pal`.
const fn grade_colour(pal: &crate::palette::Palette, g: song::Grade) -> Color32 {
    match g {
        song::Grade::Good => pal.good,
        song::Grade::Fair => pal.fair,
        song::Grade::Poor => pal.bad,
    }
}

/// The end of a run, over the falling notes: stars (as the tempo ladder rates it), how many
/// notes were on time and what the ladder does, a gauge per measure, and how to go again.
fn results_card(painter: &egui::Painter, area: egui::Rect, run: &Run, again: &str) {
    let e = run.evenness();
    let gauges = e.gauges();
    let rows = f32::from(u16::try_from(gauges.len()).unwrap_or(0));
    let width = (area.width() - 32.0).min(560.0);
    let height = 30.0f32.mul_add(rows, 168.0).min(area.height() - 8.0);
    let card = egui::Rect::from_center_size(area.center(), egui::vec2(width, height));
    let pal = crate::palette::of_painter(painter);
    painter.rect_filled(card, 12.0, pal.card);
    painter.rect_stroke(
        card,
        12.0,
        egui::Stroke::new(1.0, pal.card_edge),
        egui::StrokeKind::Inside,
    );
    let centre = |y: f32, text: String, size: f32, colour: Color32| {
        painter.text(
            egui::pos2(card.center().x, y),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(size),
            colour,
        );
    };
    let mut y = card.top() + 32.0;
    // Stars: as many lit as earned, of five (playing along; waiting has no timing to rate).
    if !run.wait {
        let earned = onezan_music::ladder::stars(&e);
        let max = onezan_music::ladder::MAX_STARS;
        for i in 0..max {
            let x = (f32::from(i) - f32::from(max - 1) / 2.0).mul_add(36.0, card.center().x);
            let (star, colour) = if i < earned {
                ("★", pal.star)
            } else {
                ("☆", pal.weak)
            };
            painter.text(
                egui::pos2(x, y),
                egui::Align2::CENTER_CENTER,
                star,
                egui::FontId::proportional(34.0),
                colour,
            );
        }
        y += 38.0;
    }
    let (played, notes) = (e.played, e.notes);
    let line = if run.wait {
        tr!("practice-played", played = played, notes = notes)
    } else {
        tr!("practice-on-time", played = played, notes = notes)
    };
    centre(y, line, 18.0, pal.ink);
    y += 24.0;
    if let Some(v) = run.verdict.as_deref().filter(|v| !v.is_empty()) {
        centre(y, v.to_owned(), 15.0, pal.weak);
        y += 22.0;
    }
    y += 8.0;
    // A gauge per measure: label, a track with its good / fair / poor zones and a marker,
    // the value.
    let (left, right) = (card.left() + 20.0, card.right() - 20.0);
    for g in &gauges {
        gauge_row(painter, g, y, (left, right));
        y += 30.0;
    }
    y += 10.0;
    centre(
        y,
        tr!("practice-best-streak", streak = run.best_streak, again = again),
        14.0,
        pal.weak,
    );
}

/// One gauge of [`results_card`] at height `y` between `left` and `right`: its label, a track
/// with its good / fair / poor zones and a marker at the value, and the value in its grade's
/// colour.
fn gauge_row(painter: &egui::Painter, g: &song::Gauge, y: f32, (left, right): (f32, f32)) {
    let track = egui::Rangef::new(left + 150.0, right - 110.0);
    let pal = crate::palette::of_painter(painter);
    painter.text(
        egui::pos2(left, y),
        egui::Align2::LEFT_CENTER,
        gauge_label(g.measure),
        egui::FontId::proportional(14.0),
        pal.ink,
    );
    let x_of = |v: f64| {
        #[expect(clippy::cast_possible_truncation, reason = "a fraction of a gauge, small")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
        let f = (v / g.max) as f32;
        if g.centred {
            (track.span() / 2.0).mul_add(f.clamp(-1.0, 1.0), track.center())
        } else {
            track.span().mul_add(f.clamp(0.0, 1.0), track.min)
        }
    };
    let zone = |from: f64, to: f64, colour: Color32| {
        let r = egui::Rect::from_x_y_ranges(x_of(from)..=x_of(to), (y - 4.0)..=(y + 4.0));
        painter.rect_filled(r, 2.0, colour.gamma_multiply(0.35));
    };
    let zones = [
        (0.0, g.good, pal.good),
        (g.good, g.fair, pal.fair),
        (g.fair, g.max, pal.bad),
    ];
    for (from, to, colour) in zones {
        zone(from, to, colour);
        if g.centred {
            zone(-to, -from, colour);
        }
    }
    if g.centred {
        painter.vline(track.center(), (y - 8.0)..=(y + 8.0), egui::Stroke::new(1.0, pal.lines));
    }
    let colour = grade_colour(pal, g.grade());
    let x = x_of(g.value);
    painter.circle_filled(egui::pos2(x, y), 6.0, colour);
    painter.circle_stroke(egui::pos2(x, y), 6.0, egui::Stroke::new(1.5, pal.paper));
    painter.text(
        egui::pos2(right, y),
        egui::Align2::RIGHT_CENTER,
        gauge_text(g),
        egui::FontId::proportional(14.0),
        colour,
    );
}

/// What a gauge measures: "Timing evenness".
fn gauge_label(m: song::Measure) -> String {
    match m {
        song::Measure::Timing => tr!("gauge-timing"),
        song::Measure::Lean => tr!("gauge-lean"),
        song::Measure::Loudness => tr!("gauge-loudness"),
        song::Measure::HandsApart => tr!("gauge-hands"),
    }
}

/// A gauge's value: "±12 ms", "18 ms early", "on the beat".
fn gauge_text(g: &song::Gauge) -> String {
    let v = format!("{:.0}", g.value.abs());
    match g.measure {
        song::Measure::Timing => tr!("gauge-timing-value", ms = v),
        song::Measure::Lean if g.value.abs() < song::LEAN_MS => tr!("gauge-lean-on-beat"),
        song::Measure::Lean if g.value > 0.0 => tr!("gauge-lean-late", ms = v),
        song::Measure::Lean => tr!("gauge-lean-early", ms = v),
        song::Measure::Loudness => tr!("gauge-loudness-value", v = v),
        song::Measure::HandsApart => tr!("gauge-hands-value", ms = v),
    }
}
