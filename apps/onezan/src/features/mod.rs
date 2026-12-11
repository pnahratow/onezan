//! The app's features: what onezan is for at a time, picked with the purple button. Each is a
//! module of its own that keeps all of its state and settings; the shell around it (the bar, the
//! keyboard, the chord line, the instrument and its editor) knows none of them by name.
//!
//! The shell's shared controls ask the feature shown what they mean, by one rule each:
//!
//! - Tempo (BPM, Tap, the metronome): each feature with a [`Feature::tempo`] keeps its own; the
//!   metronome takes it when the feature is entered, and the feature keeps what it is set to.
//! - Start, Space, Wait for me, Play the notes, the score: there when [`Feature::practice`] is.
//!   Space starts and stops the run; without a run it starts and stops the metronome.
//! - Falling notes or Staff: there when [`Feature::view`] is.
//! - The fingering on the keys: [`Feature::fingering`]; the practice history counts the notes
//!   played for its scale.
//! - A file dropped on the window: opened by the first feature that [`Feature::opens`] it, which
//!   is then shown.
//!
//! A new feature implements [`Feature`] and is added to [`all`]; removing one is the reverse.

pub mod free;
pub mod practice;
pub mod scales;
pub mod sight_reading;
pub mod song;

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use onezan_engine::Metronome;
use onezan_vst3_host::MidiEvent;
use serde::{Deserialize, Serialize};

use crate::progress::Recorder;
use crate::session::Session;
use crate::settings::Settings;
use onezan_music::fingering::{Exercise, Preview};
use onezan_music::song::Run;
pub use practice::Practice;

/// The features in the purple button's menu, in its order.
pub fn all() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(song::SongFeature::default()),
        Box::new(scales::Scales::default()),
        Box::new(sight_reading::SightReading::default()),
        Box::new(free::FreePlay::default()),
    ]
}

/// How the notes are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    /// Falling onto the keys.
    #[default]
    Falling,
    /// In music notation, a page at a time.
    Staff,
}

/// A key struck since the last frame.
#[derive(Debug, Clone, Copy)]
pub struct Press {
    pub key: u8,
    /// How hard (`None`: with the mouse).
    pub velocity: Option<u8>,
    /// How long ago it arrived, in beats at the tempo of the moment (the calibrated delay is
    /// not taken off: see [`Cx::key_delay_secs`]).
    pub ago: f64,
}

/// What a feature may use of the app around it, for one call.
pub struct Cx<'a> {
    pub ctx: &'a egui::Context,
    pub metronome: Option<Arc<Metronome>>,
    /// The instrument, to play notes through (`None`: no audio).
    pub session: Option<&'a mut Session>,
    /// The practice history (`None`: none kept this run).
    pub recorder: Option<&'a Recorder>,
    pub progress_path: Option<&'a Path>,
    /// The keys down now: on the keyboard and with the mouse.
    pub held: Vec<u8>,
    /// The window's clock, seconds.
    pub time: f64,
    /// The metronome's tempo.
    pub bpm: f64,
    /// How late the player's keys arrive after the click heard, in seconds (negative: early):
    /// the timing calibration, for judging timing against the metronome.
    pub key_delay_secs: f64,
    /// Sight reading: each note got past lets its name fall (Options).
    pub falling_names: bool,
    /// The feature is in sight (not behind the instrument's editor).
    pub shown: bool,
}

impl Cx<'_> {
    pub fn play(&mut self, event: MidiEvent) {
        if let Some(s) = self.session.as_mut() {
            s.play(event);
        }
    }

    pub fn set_bpm(&self, bpm: u32) {
        if let Some(m) = &self.metronome {
            m.set_bpm(bpm);
        }
    }
}

/// One of the app's features. Everything but [`Feature::tick`], [`Feature::draw`] and the
/// names has a default: a feature takes only the shared controls it answers for.
pub trait Feature {
    /// Its name in the settings.
    fn id(&self) -> &'static str;
    /// Its name in the purple button's menu, in the UI's language.
    fn name(&self) -> String;
    /// What it is for, when the menu's entry is hovered.
    fn hint(&self) -> String;

    /// Takes its settings: `saved`, its own section (`None`: none yet), else what the settings
    /// kept before features had sections (`old`).
    fn load(&mut self, saved: Option<&serde_json::Value>, old: &Settings);
    /// Its settings section.
    fn save(&self) -> serde_json::Value;

    /// It is shown, after another one (or at the start).
    fn enter(&mut self, _cx: &mut Cx<'_>) {}
    /// Another one is shown: the run stops.
    fn leave(&mut self, cx: &mut Cx<'_>) {
        if let Some(p) = self.practice_mut() {
            p.stop(cx);
        }
    }
    /// Every frame while it is the feature (in sight or behind the instrument's editor): the
    /// keys struck since the last frame.
    fn tick(&mut self, cx: &mut Cx<'_>, presses: &[Press]);
    /// Its own controls, in the row above the notes after the shared ones.
    fn controls(&mut self, _ui: &mut egui::Ui, _cx: &mut Cx<'_>) {}
    /// The notes, in `area` above the keys (`spans`: each key's left and right edge).
    fn draw(&self, painter: &egui::Painter, area: egui::Rect, spans: &[(u8, f32, f32)], cx: &Cx<'_>);
    /// Its windows of their own, while it is the feature.
    fn windows(&mut self, _cx: &mut Cx<'_>) {}

    /// How the notes are shown, when the player chooses (`None`: always the same).
    fn view(&mut self) -> Option<&mut View> {
        None
    }
    /// Its tempo (`None`: it has none and leaves the metronome's).
    fn tempo(&mut self) -> Option<&mut u32> {
        None
    }
    /// Its runs, when it has any.
    fn practice(&self) -> Option<&Practice> {
        None
    }
    fn practice_mut(&mut self) -> Option<&mut Practice> {
        None
    }
    /// A new run to play through (`wait`: the notes wait for the player).
    fn new_run(&mut self, _wait: bool, _cx: &mut Cx<'_>) -> Option<Run> {
        None
    }
    /// The fingering the keys show.
    fn fingering(&self) -> (Preview, Exercise) {
        (Preview::Off, Exercise::default())
    }
    /// The keyboard's keys widened to what it shows.
    fn widen(&self, range: RangeInclusive<u8>) -> RangeInclusive<u8> {
        range
    }
    /// Whether it opens the file at `path`.
    fn opens(&self, _path: &Path) -> bool {
        false
    }
    /// Opens the file at `path`; whether it did.
    fn open(&mut self, _path: PathBuf, _cx: &mut Cx<'_>) -> bool {
        false
    }
}

/// Starts a run of `feature`, or stops the one going.
pub fn toggle_run(feature: &mut dyn Feature, cx: &mut Cx<'_>) {
    let Some(p) = feature.practice_mut() else { return };
    let was = p.running();
    p.stop(cx);
    if was {
        return;
    }
    let wait = p.wait;
    let Some(run) = feature.new_run(wait, cx) else { return };
    if let Some(p) = feature.practice_mut() {
        p.start(run, cx);
    }
}

/// A tempo where none is saved, as the metronome starts.
pub const DEFAULT_BPM: u32 = 100;

/// A saved tempo, [`DEFAULT_BPM`] for none (0).
pub const fn saved_bpm(bpm: u32) -> u32 {
    if bpm == 0 { DEFAULT_BPM } else { bpm }
}

/// A section of the settings as `T`, else `old` for settings from before sections.
pub fn section<T: serde::de::DeserializeOwned>(saved: Option<&serde_json::Value>, old: impl FnOnce() -> T) -> T {
    saved
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_else(old)
}

/// `value` as a settings section.
pub fn to_section(value: &impl Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or_default()
}

/// A key going down, at `velocity`.
pub const fn note_on(key: u8, velocity: u8) -> MidiEvent {
    MidiEvent::NoteOn {
        channel: 0,
        key,
        velocity,
    }
}

pub const fn note_off(key: u8) -> MidiEvent {
    MidiEvent::NoteOff {
        channel: 0,
        key,
        velocity: 64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature(id: &str) -> Box<dyn Feature> {
        all().into_iter().find(|f| f.id() == id).unwrap()
    }

    #[test]
    fn each_feature_has_an_id_of_its_own() {
        let mut ids: Vec<&str> = all().iter().map(|f| f.id()).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }

    #[test]
    fn each_feature_keeps_its_settings() {
        for f in all() {
            let mut changed = feature(f.id());
            changed.load(None, &Settings::default());
            if let Some(t) = changed.tempo() {
                *t = 123;
            }
            if let Some(v) = changed.view() {
                *v = View::Staff;
            }
            let saved = changed.save();
            let mut again = feature(f.id());
            again.load(Some(&saved), &Settings::default());
            assert_eq!(again.save(), saved, "{}", f.id());
            assert_eq!(again.tempo().map(|t| *t), changed.tempo().map(|t| *t));
        }
    }

    #[test]
    fn settings_from_before_sections_start_each_feature_as_it_was_left() {
        let old = Settings {
            metronome: crate::settings::MetronomeSettings {
                bpm: Some(90),
                ..Default::default()
            },
            scale: Some("D major".into()),
            staff: true,
            wait: true,
            exercise_octaves: Some(1),
            ..Settings::default()
        };
        let mut scales = feature("scales");
        scales.load(None, &old);
        assert_eq!(scales.fingering().0.name(), "D major");
        assert_eq!(scales.fingering().1.octaves, 1);
        assert_eq!(scales.tempo().map(|t| *t), Some(90));
        assert_eq!(scales.view().copied(), Some(View::Staff));
        assert!(scales.practice().is_some_and(|p| p.wait));
        let mut free = feature("free");
        free.load(None, &old);
        assert_eq!(free.tempo().map(|t| *t), Some(90));
        assert!(free.practice().is_none(), "free play has no runs");
    }

    #[test]
    fn a_first_start_shows_c_major_at_the_metronomes_tempo() {
        let mut scales = feature("scales");
        scales.load(None, &Settings::default());
        assert_eq!(scales.fingering().0.name(), "C major");
        assert_eq!(scales.tempo().map(|t| *t), Some(DEFAULT_BPM));
    }
}
