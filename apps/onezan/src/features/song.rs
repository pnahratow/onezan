//! Learn a song: a MIDI file falls onto the keys (or shows on the staff), to play along with or
//! to play at the player's own pace.

use std::borrow::Cow;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use egui::RichText;
use serde::{Deserialize, Serialize};

use super::practice::{self, Practice, Stage};
use super::{Cx, Feature, Press, View};
use crate::i18n::tr;
use crate::names;
use onezan_music::fingering::{Exercise, Hand, Preview};
use onezan_music::song::{Key, MidiError, Run, Song};

#[derive(Default)]
pub struct SongFeature {
    /// The song opened, and its file.
    song: Option<(Song, PathBuf)>,
    /// Why the last song did not open.
    note: Option<String>,
    /// The answer of a file dialog open on a thread of its own.
    picking: Option<mpsc::Receiver<Option<PathBuf>>>,
    /// The song's key shows its scale's fingering on the keys.
    show_key: bool,
    /// Which key the song is written in: the file's, guessed from the notes, or chosen.
    key: KeyChoice,
    /// The key the file gives, and the one its notes suggest, for the choice.
    file_key: Option<Key>,
    guessed: Option<Key>,
    /// The hand practised (`None`: both): the other is not waited for, and the app plays it.
    hand: Option<Hand>,
    practice: Practice,
    view: View,
    bpm: u32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches, as the file keeps them"
)]
struct Saved {
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<PathBuf>,
    bpm: u32,
    view: View,
    wait: bool,
    play: bool,
    silent: bool,
    show_key: bool,
    /// "guess", or a key's name ("Bb major"); none: the file's key, else the guess.
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    /// The hand practised: "right" or "left"; none: both.
    #[serde(skip_serializing_if = "Option::is_none")]
    hand: Option<String>,
}

/// Which key a song is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum KeyChoice {
    /// The file's key signature; a guess when it gives none.
    #[default]
    File,
    /// Guessed from the notes.
    Guess,
    /// Chosen by the player.
    Set(Key),
}

impl KeyChoice {
    fn from_saved(saved: Option<&str>) -> Self {
        match saved {
            Some("guess") => Self::Guess,
            Some(name) => Key::from_name(name).map_or(Self::File, Self::Set),
            None => Self::File,
        }
    }

    fn saved(self) -> Option<String> {
        match self {
            Self::File => None,
            Self::Guess => Some("guess".to_owned()),
            Self::Set(k) => Some(k.name()),
        }
    }
}

impl Feature for SongFeature {
    fn id(&self) -> &'static str {
        "song"
    }

    fn name(&self) -> String {
        tr!("song-name")
    }

    fn hint(&self) -> String {
        tr!("song-hint")
    }

    fn load(&mut self, saved: Option<&serde_json::Value>, old: &crate::settings::Settings) {
        let s: Saved = super::section(saved, || Saved {
            path: old.song.clone(),
            bpm: old.metronome.bpm.unwrap_or(super::DEFAULT_BPM),
            view: if old.staff { View::Staff } else { View::Falling },
            wait: old.wait,
            play: old.play_notes,
            silent: old.notes_silent,
            show_key: false,
            key: None,
            hand: None,
        });
        self.hand = match s.hand.as_deref() {
            Some("right") => Some(Hand::Right),
            Some("left") => Some(Hand::Left),
            _ => None,
        };
        if let Some(path) = s.path {
            match read_song(&path) {
                Ok(song) => {
                    // From before sections: the key was shown when its scale was.
                    let legacy = saved.is_none() && song.key.map(|k| Preview::Scale(k.scale()).name()) == old.scale;
                    self.show_key = s.show_key || legacy;
                    self.take_song(song, path, KeyChoice::from_saved(s.key.as_deref()));
                }
                Err(e) => self.note = Some(e),
            }
        }
        self.bpm = super::saved_bpm(s.bpm);
        self.view = s.view;
        self.practice.wait = s.wait;
        self.practice.play = s.play;
        self.practice.silent = s.silent;
    }

    fn save(&self) -> serde_json::Value {
        super::to_section(&Saved {
            path: self.song.as_ref().map(|(_, p)| p.clone()),
            bpm: self.bpm,
            view: self.view,
            wait: self.practice.wait,
            play: self.practice.play,
            silent: self.practice.silent,
            show_key: self.show_key,
            key: self.key.saved(),
            hand: self.hand.map(|h| {
                match h {
                    Hand::Right => "right",
                    Hand::Left => "left",
                }
                .to_owned()
            }),
        })
    }

    fn tick(&mut self, cx: &mut Cx<'_>, presses: &[Press]) {
        let picked = self.picking.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(answer) = picked {
            self.picking = None;
            if let Some(path) = answer
                && self.open(path, cx)
            {
                cx.set_bpm(self.bpm);
            }
        }
        let ahead = self.view == View::Staff;
        if self.practice.step(cx, presses, ahead, |_| false)
            && let Some(run) = self.practice.run.as_mut()
        {
            // A song is not judged beyond its score.
            run.verdict.get_or_insert_with(String::new);
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if let Some((song, path)) = &self.song {
            ui.label(RichText::new(tr!("song-label", name = song.name.clone())).strong())
                .on_hover_text(path.display().to_string());
            let shown = song.key;
            if let Some(choice) = self.key_menu(ui, shown) {
                self.key = choice;
                self.write_key();
            }
            if self.hand_menu(ui) {
                self.practice.stop(cx);
                if let Some((song, _)) = &mut self.song {
                    song.only = self.hand;
                }
            }
            if shown.is_some() {
                crate::widgets::toggle(ui, &mut self.show_key, tr!("song-fingering"))
                    .on_hover_text(tr!("song-fingering-hint"));
            }
            let mut heard = !self.practice.silent;
            if crate::widgets::toggle(ui, &mut heard, tr!("song-click"))
                .on_hover_text(tr!("song-click-hint"))
                .clicked()
            {
                self.practice.silent = !heard;
            }
            if ui
                .button(tr!("song-close"))
                .on_hover_text(tr!("song-close-hint"))
                .clicked()
            {
                self.practice.stop(cx);
                self.song = None;
            }
        }
        if ui
            .button(tr!("song-open"))
            .on_hover_text(tr!("song-open-hint"))
            .clicked()
        {
            self.pick(cx.ctx);
        }
        if let Some(note) = &self.note {
            ui.label(RichText::new(note).color(crate::palette::of(ui.visuals().dark_mode).bad));
        } else if self.song.is_none() {
            ui.label(RichText::new(tr!("song-or-drop")).weak());
        }
    }

    fn draw(&self, painter: &egui::Painter, area: egui::Rect, spans: &[(u8, f32, f32)], cx: &Cx<'_>) {
        let Some((song, _)) = &self.song else {
            practice::nothing(painter, area, &tr!("song-nothing"));
            return;
        };
        let stage = Stage {
            song: Cow::Borrowed(song),
            view: self.view,
            // The key the file gives (none: C major's).
            sig: song.key.map_or(0, |k| k.sharps),
            bottom: 0.0,
            start: tr!("key-space"),
            idle: false,
            live: None,
            names: false,
        };
        practice::draw(painter, area, spans, &self.practice, &stage, cx);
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
        self.song.as_ref().map(|(song, _)| Run::new(song.clone(), wait))
    }

    fn fingering(&self) -> (Preview, Exercise) {
        let key = self.song.as_ref().and_then(|(s, _)| s.key).filter(|_| self.show_key);
        (
            key.map_or(Preview::Off, |k| Preview::Scale(k.scale())),
            Exercise::default(),
        )
    }

    fn widen(&self, range: RangeInclusive<u8>) -> RangeInclusive<u8> {
        let notes = self.song.as_ref().map_or(&[][..], |(s, _)| s.notes.as_slice());
        notes.iter().fold(range, |r, n| crate::keyboard::widen(&r, n.key))
    }

    fn opens(&self, path: &Path) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["mid", "midi", "kar"].iter().any(|m| e.eq_ignore_ascii_case(m)))
    }

    /// Reads the song at `path`, shows it, and takes its tempo.
    fn open(&mut self, path: PathBuf, cx: &mut Cx<'_>) -> bool {
        match read_song(&path) {
            Ok(song) => {
                self.practice.stop(cx);
                if let Some(bpm) = song.bpm {
                    self.bpm = bpm;
                }
                self.show_key = false;
                self.take_song(song, path, KeyChoice::File);
                self.note = None;
                true
            }
            Err(e) => {
                self.note = Some(e);
                false
            }
        }
    }
}

impl SongFeature {
    /// Shows `song`, written in the key `choice` gives.
    fn take_song(&mut self, mut song: Song, path: PathBuf, choice: KeyChoice) {
        song.only = self.hand;
        self.file_key = song.key;
        self.guessed = song.guess_key();
        self.key = choice;
        self.song = Some((song, path));
        self.write_key();
    }

    /// Writes the song in the key chosen: the signature on the staff, the notes spelled by it.
    fn write_key(&mut self) {
        let key = match self.key {
            KeyChoice::File => self.file_key.or(self.guessed),
            KeyChoice::Guess => self.guessed,
            KeyChoice::Set(k) => Some(k),
        };
        if let Some((song, _)) = &mut self.song {
            song.set_key(key);
        }
    }

    /// The hands menu: both, or one to practise. Returns whether the choice changed.
    fn hand_menu(&mut self, ui: &mut egui::Ui) -> bool {
        let name = |h: Option<Hand>| match h {
            None => tr!("hands-together"),
            Some(Hand::Right) => tr!("hands-right"),
            Some(Hand::Left) => tr!("hands-left"),
        };
        let before = self.hand;
        egui::ComboBox::from_id_salt("song hands")
            .selected_text(tr!("song-hands", hands = name(self.hand)))
            .show_ui(ui, |ui| {
                for h in [None, Some(Hand::Right), Some(Hand::Left)] {
                    ui.selectable_value(&mut self.hand, h, name(h));
                }
            })
            .response
            .on_hover_text(tr!("song-hands-hint"));
        self.hand != before
    }

    /// The key menu: the file's key, the guess, or any key. Returns the choice made.
    fn key_menu(&self, ui: &mut egui::Ui, shown: Option<Key>) -> Option<KeyChoice> {
        let mut picked = None;
        let name = shown.map_or_else(|| tr!("song-key-none"), names::key);
        egui::ComboBox::from_id_salt("song key")
            .selected_text(tr!("song-key", key = name))
            .show_ui(ui, |ui| {
                if let Some(k) = self.file_key {
                    let r = ui.selectable_label(self.key == KeyChoice::File, tr!("song-key-file", key = names::key(k)));
                    if r.clicked() {
                        picked = Some(KeyChoice::File);
                    }
                }
                if let Some(k) = self.guessed {
                    // Without a key in the file, its default is the guess.
                    let current =
                        self.key == KeyChoice::Guess || (self.key == KeyChoice::File && self.file_key.is_none());
                    if ui
                        .selectable_label(current, tr!("song-key-guessed", key = names::key(k)))
                        .clicked()
                    {
                        picked = Some(KeyChoice::Guess);
                    }
                }
                ui.separator();
                // The keys with fewest accidentals first: C, G, F, D, Bb, ...; majors, then minors.
                let mut keys: Vec<Key> = Key::all().collect();
                keys.sort_by_key(|k| (k.minor, k.sharps.unsigned_abs(), k.sharps < 0));
                for k in keys {
                    if ui
                        .selectable_label(self.key == KeyChoice::Set(k), names::key(k))
                        .clicked()
                    {
                        picked = Some(KeyChoice::Set(k));
                    }
                }
            })
            .response
            .on_hover_text(tr!("song-key-hint"));
        picked
    }

    /// Asks for a song in the system's file dialog, on a thread of its own so the window keeps
    /// drawing; [`Feature::tick`] receives the answer.
    fn pick(&mut self, ctx: &egui::Context) {
        if self.picking.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let started = std::thread::Builder::new().name("song dialog".into()).spawn(move || {
            let path = rfd::FileDialog::new()
                .set_title(tr!("song-dialog-title"))
                .add_filter(tr!("song-dialog-filter"), &["mid", "midi", "kar"])
                .pick_file();
            let _ = tx.send(path);
            ctx.request_repaint();
        });
        match started {
            Ok(_) => self.picking = Some(rx),
            Err(e) => self.note = Some(tr!("song-no-dialog", why = e.to_string())),
        }
    }
}

/// Reads a MIDI file as a song, named after the file.
fn read_song(path: &Path) -> Result<Song, String> {
    let name = path
        .file_stem()
        .map_or_else(|| "song".to_owned(), |s| s.to_string_lossy().into_owned());
    let bytes = std::fs::read(path).map_err(|e| {
        tr!(
            "song-cannot-read",
            path = path.display().to_string(),
            why = e.to_string()
        )
    })?;
    Song::from_midi(&bytes, &name).map_err(|e| match e {
        MidiError::NotMidi(why) => tr!("song-not-midi", name = name.clone(), why = why),
        MidiError::NoNotes => tr!("song-no-notes", name = name.clone()),
    })
}
