//! Learn scales: the chosen scale with its fingering on the keys, falling or on the staff, in
//! an exercise (hands, octaves, notes to a click), up a tempo ladder; the scales window to choose
//! one, with the practice of each.

use std::borrow::Cow;
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::RichText;
use serde::{Deserialize, Serialize};

use super::practice::{self, Practice, Stage};
use super::{Cx, Feature, Press, View};
use crate::fit::Fit;
use crate::i18n::tr;
use crate::names;
use crate::progress::Practice as History;
use onezan_music::fingering::{Exercise, Hands, Preview, Scale};
use onezan_music::song::{self, Run, Song};

/// How often the scales window reads the practice history again.
const PRACTICE_REFRESH: Duration = Duration::from_secs(3);

/// The fastest clean speed per scale name: (clicks a minute, notes to a click).
type CleanTempos = HashMap<String, (u32, u8)>;

pub struct Scales {
    /// The scale chosen (`Off`: none).
    preview: Preview,
    exercise: Exercise,
    /// The scale and the exercise's hands and octaves at the last frame: a change starts the
    /// tempo ladder again (`None` before the first frame).
    last_mode: Option<(Preview, Hands, u8)>,
    /// The keyboard held the scale's I chord at the last frame (playing it starts a run).
    tonic_held: bool,
    /// The starred scales (by name, in the order starred); listed first in the window.
    favorites: Vec<String>,
    order: ScaleOrder,
    /// Practice per scale and the fastest clean tempos, as last read for the window, and when.
    history: HashMap<String, History>,
    clean: CleanTempos,
    read: Option<Instant>,
    /// The scales window.
    window: bool,
    fit: Fit,
    practice: Practice,
    view: View,
    bpm: u32,
}

impl Default for Scales {
    fn default() -> Self {
        Self {
            // A first start shows C major, so the fingering is there from the start.
            preview: Preview::from_name("C major").unwrap_or_default(),
            exercise: Exercise::default(),
            last_mode: None,
            tonic_held: false,
            favorites: Vec::new(),
            order: ScaleOrder::Learning,
            history: HashMap::new(),
            clean: HashMap::new(),
            read: None,
            window: false,
            fit: Fit::default(),
            practice: Practice::default(),
            view: View::Falling,
            bpm: onezan_music::ladder::START.bpm,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// By name ("D major", or "none").
    #[serde(skip_serializing_if = "Option::is_none")]
    scale: Option<String>,
    bpm: u32,
    view: View,
    wait: bool,
    play: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    hands: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    octaves: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    per_beat: Option<u8>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    favorites: Vec<String>,
}

impl Feature for Scales {
    fn id(&self) -> &'static str {
        "scales"
    }

    fn name(&self) -> String {
        tr!("scales-name")
    }

    fn hint(&self) -> String {
        tr!("scales-hint")
    }

    fn load(&mut self, saved: Option<&serde_json::Value>, old: &crate::settings::Settings) {
        let s: Saved = super::section(saved, || Saved {
            scale: old.scale.clone(),
            bpm: old.metronome.bpm.unwrap_or(super::DEFAULT_BPM),
            view: if old.staff { View::Staff } else { View::Falling },
            wait: old.wait,
            play: old.play_notes,
            hands: old.exercise_hands.clone(),
            octaves: old.exercise_octaves,
            per_beat: old.exercise_per_beat,
            favorites: old.favorite_scales.clone(),
        });
        if let Some(p) = s.scale.as_deref().and_then(Preview::from_name) {
            self.preview = p;
        }
        self.exercise = Exercise {
            hands: s.hands.as_deref().and_then(Hands::from_name).unwrap_or_default(),
            octaves: s.octaves.unwrap_or_else(|| Exercise::default().octaves),
            per_beat: s.per_beat.unwrap_or(1).clamp(1, 4),
        };
        self.favorites = s.favorites;
        self.bpm = super::saved_bpm(s.bpm);
        self.view = s.view;
        self.practice.wait = s.wait;
        self.practice.play = s.play;
    }

    fn save(&self) -> serde_json::Value {
        let e = self.exercise;
        super::to_section(&Saved {
            scale: Some(self.preview.name()),
            bpm: self.bpm,
            view: self.view,
            wait: self.practice.wait,
            play: self.practice.play,
            hands: (e.hands != Hands::default()).then(|| e.hands.name().to_owned()),
            octaves: (e.octaves != Exercise::default().octaves).then_some(e.octaves),
            per_beat: (e.per_beat != 1).then_some(e.per_beat),
            favorites: self.favorites.clone(),
        })
    }

    fn tick(&mut self, cx: &mut Cx<'_>, presses: &[Press]) {
        self.follow_mode(cx);
        if self.arm(cx, presses) {
            // Started by the scale's first key: that key plays the first note.
            if let Some(run) = self.practice.run.as_mut() {
                run.start_now();
            }
        }
        // The scale's I chord, newly played, starts a run as Space does (not during one).
        let tonic = match self.preview {
            Preview::Scale(s) => s.is_tonic_chord(&cx.held),
            Preview::Off => false,
        };
        let by_chord = tonic && !self.tonic_held && cx.shown && !self.practice.running();
        self.tonic_held = tonic;
        let presses = if by_chord {
            super::toggle_run(self, cx);
            // The chord itself is not judged.
            &[]
        } else {
            presses
        };
        let ahead = self.view == View::Staff;
        if self.practice.step(cx, presses, ahead, |_| false) {
            self.judge(cx);
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let shown = match self.preview {
            Preview::Scale(s) => names::scale(s),
            Preview::Off => tr!("scales-none"),
        };
        crate::widgets::window_button(ui, &mut self.window, "scales", tr!("scales-button", scale = shown))
            .on_hover_text(tr!("scales-button-hint"));
        if self.preview == Preview::Off {
            return;
        }
        let before = self.exercise;
        exercise_controls(ui, &mut self.exercise);
        if self.exercise != before {
            self.practice.stop(cx);
            // The window's "Clean at" is per exercise.
            self.read = None;
        }
    }

    fn draw(&self, painter: &egui::Painter, area: egui::Rect, spans: &[(u8, f32, f32)], cx: &Cx<'_>) {
        let Preview::Scale(s) = self.preview else {
            practice::nothing(painter, area, &tr!("scales-choose"));
            return;
        };
        let stage = Stage {
            song: Cow::Owned(Song::scale(s, self.exercise)),
            view: self.view,
            sig: s.key_signature(),
            bottom: 0.0,
            start: tr!("scales-start", chord = names::tonic_chord(s)),
            idle: false,
            live: None,
            names: false,
        };
        practice::draw(painter, area, spans, &self.practice, &stage, cx);
    }

    fn windows(&mut self, cx: &mut Cx<'_>) {
        if self.window {
            self.scales_window(cx);
        }
    }

    fn view(&mut self) -> Option<&mut View> {
        Some(&mut self.view)
    }

    fn tempo(&mut self) -> Option<&mut u32> {
        Some(&mut self.bpm)
    }

    fn practice(&self) -> Option<&Practice> {
        Some(&self.practice)
    }

    fn practice_mut(&mut self) -> Option<&mut Practice> {
        Some(&mut self.practice)
    }

    fn new_run(&mut self, wait: bool, _cx: &mut Cx<'_>) -> Option<Run> {
        match self.preview {
            Preview::Scale(s) => Some(Run::new(Song::scale(s, self.exercise), wait)),
            Preview::Off => None,
        }
    }

    fn fingering(&self) -> (Preview, Exercise) {
        (self.preview, self.exercise)
    }
}

impl Scales {
    /// Another scale, other hands or octaves: the run stops and the metronome goes back to the
    /// tempo ladder's start, one note to a click. Not at the first frame: the tempo saved last
    /// time stays.
    fn follow_mode(&mut self, cx: &mut Cx<'_>) {
        let mode = (self.preview, self.exercise.hands, self.exercise.octaves());
        let before = self.last_mode.replace(mode);
        if before.is_none_or(|b| b == mode) || self.preview == Preview::Off {
            return;
        }
        self.practice.stop(cx);
        self.exercise.per_beat = onezan_music::ladder::START.per_beat;
        self.bpm = onezan_music::ladder::START.bpm;
        cx.set_bpm(self.bpm);
    }

    /// Once a run is played through: played along with the metronome, it is recorded, and a
    /// clean one moves the metronome up the ladder (see `ladder`).
    /// Waiting, the scale is always ready to play, as in sight reading: a run starts by itself,
    /// and once one is played through (its results showing), the scale's first key starts the
    /// next. Returns whether that key started it.
    fn arm(&mut self, cx: &mut Cx<'_>, presses: &[Press]) -> bool {
        let Preview::Scale(s) = self.preview else { return false };
        if !cx.shown || !self.practice.wait {
            return false;
        }
        match &self.practice.run {
            None => {
                super::toggle_run(self, cx);
                false
            }
            Some(run) if run.finished() => {
                let song = Song::scale(s, self.exercise);
                let first = song.notes.first().map(|n| n.beat);
                let starts = presses
                    .iter()
                    .any(|p| song.notes.iter().any(|n| Some(n.beat) == first && n.key == p.key));
                if starts {
                    super::toggle_run(self, cx);
                }
                starts
            }
            Some(_) => false,
        }
    }

    fn judge(&mut self, cx: &Cx<'_>) {
        let bpm = cx.metronome.as_ref().map(|m| m.bpm());
        let exercise = self.exercise;
        let Some(run) = self.practice.run.as_mut().filter(|r| r.verdict.is_none()) else {
            return;
        };
        let (Preview::Scale(scale), Some(bpm), false) = (self.preview, bpm, run.wait) else {
            run.verdict = Some(String::new());
            return;
        };
        let e = run.evenness();
        let clean = onezan_music::ladder::clean(&e);
        let speed = onezan_music::ladder::Speed {
            bpm,
            per_beat: exercise.per_beat,
        };
        let next = onezan_music::ladder::after(&e, speed);
        run.verdict = Some(verdict(clean, speed, next));
        if let Some(r) = cx.recorder {
            r.record_run(crate::progress::RunRecord {
                scale: scale.name(),
                exercise: exercise.id(),
                bpm,
                per_beat: exercise.per_beat,
                played: u32::try_from(e.played).unwrap_or(u32::MAX),
                notes: u32::try_from(e.notes).unwrap_or(u32::MAX),
                spread_ms: e.spread_ms,
                loudness: e.loudness,
                clean,
            });
            // The window shows it at its next look.
            self.read = None;
        }
        self.bpm = next.bpm;
        cx.set_bpm(next.bpm);
        // Past the fastest click, more notes to a click. The finished run takes the new name.
        self.exercise.per_beat = next.per_beat;
        run.song.name = song::exercise_name(scale, self.exercise);
        // The mode is the same: no new start of the ladder.
        self.last_mode = Some((self.preview, self.exercise.hands, self.exercise.octaves()));
    }

    /// The scales, in a window of their own: the plugin's editor covers anything drawn over the
    /// main window.
    fn scales_window(&mut self, cx: &Cx<'_>) {
        let ctx = cx.ctx;
        // The practice figures are read again every few seconds while the window is open.
        if self.read.is_none_or(|t| t.elapsed() >= PRACTICE_REFRESH)
            && let Some(path) = cx.progress_path
        {
            self.history = crate::progress::practice(path);
            self.clean = crate::progress::clean_tempos(path, &self.exercise.id());
            self.read = Some(Instant::now());
        }
        ctx.request_repaint_after(PRACTICE_REFRESH);
        let fit = &mut self.fit;
        let builder = fit.sized(crate::widgets::window("onezan scales"), [640.0, 640.0]);
        let (preview, order, history) = (&mut self.preview, &mut self.order, &self.history);
        let (clean, exercise) = (&self.clean, self.exercise);
        let favorites = &mut self.favorites;
        let kept = cx.recorder.is_some();
        let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("scales"), builder, |ui, _| {
            egui::CentralPanel::default().show(ui, |ui| {
                crate::widgets::row(ui, |ui| {
                    ui.label(tr!("scales-order"));
                    let names = ScaleOrder::ALL.map(|o| (o, o.name()));
                    let options = names.each_ref().map(|(o, name)| (*o, name.as_str(), ""));
                    crate::widgets::segmented(ui, order, &options);
                });
                ui.add_space(4.0);
                crate::widgets::row(ui, |ui| {
                    if ui
                        .add_enabled(*preview != Preview::Off, egui::Button::new(tr!("scales-no-scale")))
                        .clicked()
                    {
                        *preview = Preview::Off;
                    }
                    if !kept {
                        ui.label(RichText::new(tr!("history-off")).weak());
                    }
                });
                ui.separator();
                fit.show(ui, |ui| {
                    scale_list(ui, preview, *order, (history, clean, exercise), favorites);
                });
            });
            ui.ctx().input(|i| i.viewport().close_requested())
        });
        if close {
            self.window = false;
            self.fit.closed();
            self.read = None;
        }
    }
}

/// How the scales window lists the scales.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScaleOrder {
    /// By type, then C, G, D, A, E, B, F, Db, Gb, Bb, Eb, Ab.
    Learning,
    /// Alphabetical: "A harmonic minor", "A major", ...
    Name,
}

impl ScaleOrder {
    const ALL: [Self; 2] = [Self::Learning, Self::Name];

    fn name(self) -> String {
        match self {
            Self::Learning => tr!("scales-order-learning"),
            Self::Name => tr!("scales-order-name"),
        }
    }
}
/// The scale exercise's choices: which hands (and how), and how many octaves.
fn exercise_controls(ui: &mut egui::Ui, exercise: &mut Exercise) {
    egui::ComboBox::from_id_salt("exercise hands")
        .selected_text(names::hands(exercise.hands))
        .show_ui(ui, |ui| {
            for h in Hands::ALL {
                ui.selectable_value(&mut exercise.hands, h, names::hands(h));
            }
        })
        .response
        .on_hover_text(tr!("scales-hands-hint"));
    let n = exercise.octaves();
    egui::ComboBox::from_id_salt("exercise octaves")
        .selected_text(tr!("scales-octaves", n = n))
        .show_ui(ui, |ui| {
            let max = if exercise.hands == Hands::Contrary {
                2
            } else {
                Exercise::MAX_OCTAVES
            };
            for o in 1..=max {
                ui.selectable_value(&mut exercise.octaves, o, tr!("scales-octaves", n = o));
            }
        })
        .response
        .on_hover_text(tr!("scales-octaves-hint"));
    exercise.octaves = exercise.octaves();
    let per_beat_text = |n: u8| tr!("scales-per-beat", n = n);
    egui::ComboBox::from_id_salt("exercise per beat")
        .selected_text(per_beat_text(exercise.per_beat))
        .show_ui(ui, |ui| {
            for n in 1..=4u8 {
                ui.selectable_value(&mut exercise.per_beat, n, per_beat_text(n));
            }
        })
        .response
        .on_hover_text(tr!("scales-per-beat-hint"));
}

/// The scales in `order`, starred ones first, as a table: star, name, time spent, last
/// played, clean at. Clicking a name chooses it; clicking the star (un)marks it as a favorite.
/// `history`: the practice per scale, and the fastest clean tempo per scale in `exercise`.
fn scale_list(
    ui: &mut egui::Ui,
    preview: &mut Preview,
    order: ScaleOrder,
    history: (&HashMap<String, History>, &CleanTempos, Exercise),
    favorites: &mut Vec<String>,
) {
    let (practice, clean, exercise) = history;
    // Each scale with its id (the history's and the favorites' key) and its practice.
    let mut scales: Vec<(Scale, String, History)> = Scale::all()
        .map(|s| {
            let name = s.name();
            let p = practice.get(&name).copied().unwrap_or_default();
            (s, name, p)
        })
        .collect();
    match order {
        ScaleOrder::Learning => {}
        ScaleOrder::Name => scales.sort_by_cached_key(|a| names::scale(a.0)),
    }
    let (starred, rest): (Vec<_>, Vec<_>) = scales.into_iter().partition(|(_, name, _)| favorites.contains(name));
    let grouped = !starred.is_empty();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok());
    let mut toggle = None;
    ui.vertical(|ui| {
        egui::Grid::new("scales")
            .num_columns(6)
            .striped(true)
            .spacing([18.0, 6.0])
            .show(ui, |ui| {
                ui.label("");
                ui.label(RichText::new(tr!("scales-col-key")).strong());
                ui.label(RichText::new(tr!("scales-col-scale")).strong());
                ui.label(RichText::new(tr!("scales-col-time")).strong());
                ui.label(RichText::new(tr!("scales-col-last")).strong());
                ui.label(RichText::new(tr!("scales-col-clean")).strong())
                    .on_hover_text(tr!(
                        "scales-col-clean-hint",
                        hands = names::hands(exercise.hands),
                        octaves = tr!("scales-octaves", n = exercise.octaves()),
                        ms = format!("{:.0}", onezan_music::ladder::CLEAN_SPREAD_MS)
                    ));
                ui.end_row();
                for (title, list, is_fav) in [
                    (tr!("scales-favorites"), starred, true),
                    (tr!("scales-all"), rest, false),
                ] {
                    if list.is_empty() {
                        continue;
                    }
                    if grouped {
                        ui.label("");
                        ui.label("");
                        ui.label(RichText::new(title).weak());
                        ui.end_row();
                    }
                    for (scale, name, p) in list {
                        if crate::widgets::star(ui, is_fav) {
                            toggle = Some(name.clone());
                        }
                        crate::staff::key_signature(ui, scale.key_signature())
                            .on_hover_text(signature_name(scale.key_signature()));
                        let selected = *preview == Preview::Scale(scale);
                        if ui.selectable_label(selected, names::scale(scale)).clicked() {
                            *preview = Preview::Scale(scale);
                        }
                        ui.label(spent(p.time));
                        ui.label(
                            p.last_ms
                                .zip(now)
                                .map_or_else(|| "–".to_owned(), |(t, n)| ago(n.saturating_sub(t))),
                        );
                        ui.label(clean.get(&name).map_or_else(
                            || "–".to_owned(),
                            |&(bpm, per_beat)| speed_short(onezan_music::ladder::Speed { bpm, per_beat }),
                        ));
                        ui.end_row();
                    }
                }
            });
    });
    if let Some(name) = toggle {
        crate::widgets::toggle_favorite(favorites, &name);
    }
}

/// "No sharps or flats", "1 sharp", "3 flats".
fn signature_name(sig: i8) -> String {
    let n = sig.unsigned_abs();
    match sig {
        0 => tr!("signature-none"),
        1.. => tr!("signature-sharps", n = n),
        _ => tr!("signature-flats", n = n),
    }
}

/// "45 s", "12 min", "1 h 05 min"; "–" for none.
fn spent(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0 => "–".to_owned(),
        1..60 => tr!("spent-secs", s = s),
        60..3600 => tr!("spent-mins", min = s / 60),
        _ => tr!("spent-hours", h = s / 3600, min = format!("{:02}", s % 3600 / 60)),
    }
}

/// How long ago, from milliseconds: "just now", "5 min ago", "3 h ago", "2 days ago".
fn ago(ms: i64) -> String {
    let min = ms / 60_000;
    match min {
        ..1 => tr!("ago-now"),
        1..60 => tr!("ago-mins", min = min),
        60..1440 => tr!("ago-hours", h = min / 60),
        1440..2880 => tr!("ago-yesterday"),
        _ => tr!("ago-days", days = min / 1440),
    }
}

/// A tempo of the ladder, short: "88", or "112 ×2" for two notes a click.
fn speed_short(s: onezan_music::ladder::Speed) -> String {
    match s.per_beat {
        0 | 1 => s.bpm.to_string(),
        n => format!("{} ×{n}", s.bpm),
    }
}

/// A tempo of the ladder, in words: "88", or "112, two notes a click".
fn speed_long(s: onezan_music::ladder::Speed) -> String {
    match s.per_beat {
        0 | 1 => s.bpm.to_string(),
        n => tr!("speed-per-beat", bpm = s.bpm, n = n),
    }
}

/// What the end of a run says about the ladder: clean or not, and the speed of the next run.
fn verdict(clean: bool, s: onezan_music::ladder::Speed, next: onezan_music::ladder::Speed) -> String {
    let (now, then) = (speed_long(s), speed_long(next));
    match (clean, next.notes_per_minute().cmp(&s.notes_per_minute())) {
        (true, std::cmp::Ordering::Greater) => tr!("verdict-next", now = now, next = then),
        (true, _) => tr!("verdict-top", now = now),
        (false, std::cmp::Ordering::Less) => tr!("verdict-down", next = then),
        (false, _) => tr!(
            "verdict-again",
            now = now,
            ms = format!("{:.0}", onezan_music::ladder::CLEAN_SPREAD_MS)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_naturally() {
        assert_eq!(spent(Duration::ZERO), "–");
        assert_eq!(spent(Duration::from_secs(45)), "45 s");
        assert_eq!(spent(Duration::from_secs(12 * 60 + 30)), "12 min");
        assert_eq!(spent(Duration::from_mins(65)), "1 h 05 min");
        assert_eq!(ago(20_000), "just now");
        assert_eq!(ago(5 * 60_000), "5 min ago");
        assert_eq!(ago(3 * 3_600_000), "3 h ago");
        assert_eq!(ago(30 * 3_600_000), "yesterday");
        assert_eq!(ago(3 * 86_400_000), "3 days ago");
    }

    #[test]
    fn the_ladder_says_what_comes_next() {
        use onezan_music::ladder::Speed;
        let at = |bpm, per_beat| Speed { bpm, per_beat };
        assert_eq!(verdict(true, at(88, 1), at(92, 1)), "Clean at 88: next 92");
        assert_eq!(
            verdict(true, at(208, 1), at(108, 2)),
            "Clean at 208: next 108, two notes a click"
        );
        assert_eq!(verdict(false, at(92, 1), at(88, 1)), "Many notes missed: down to 88");
        assert!(verdict(false, at(88, 1), at(88, 1)).ends_with("again at 88"));
        assert!(verdict(true, at(160, 4), at(160, 4)).contains("top of the ladder"));
        assert_eq!(speed_short(at(112, 2)), "112 ×2");
        crate::i18n::set(crate::i18n::Lang::German);
        assert_eq!(verdict(true, at(88, 1), at(92, 1)), "Sauber bei 88: als Nächstes 92");
        assert_eq!(signature_name(-3), "3 b");
        assert_eq!(signature_name(1), "1 Kreuz");
    }
}
