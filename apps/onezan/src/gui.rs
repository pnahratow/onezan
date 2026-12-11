//! The window: the instrument at the top, a status bar, the keyboard at the bottom.
//!
//! The top shows the plugin's own editor ([`crate::embed`]). It is a native window over ours,
//! so nothing of ours can be drawn over it: the bar's menus and tooltips open downwards, over
//! the keyboard. On Linux that needs X11, so the
//! window runs on X11 (XWayland under a Wayland desktop).

use crate::embed::{Embedded, PixelRect};
use crate::features::{Cx, Feature, Practice, Press, View, note_off, note_on};
use crate::fit::Fit;
use crate::i18n::{self, Lang, tr};
use crate::keyboard::{self, KeyLook};
use crate::names::{self, Naming};
use crate::profiles::Profiles;
use crate::progress::Recorder;
use crate::session::{Options, Remembered, Section, Session, port_name};
use crate::settings::{Files, MetronomeSettings, Settings};
use crate::tips::{self, Tip};
use crate::widgets::{star, toggle_favorite, window, window_button};
use anyhow::{Result, anyhow, bail};
use egui::{Color32, RichText};
use onezan_engine::metronome::{MAX_BPM, MIN_BPM};
use onezan_engine::{Click, Keys, Metronome, MidiChange, MidiTiming, Output, Verdict};
use onezan_music::chords::{self, Chord, Reading};
use onezan_music::fingering::Hand;
use onezan_music::fingering::{Preview, Shown};
use onezan_vst3_host::PluginInfo;
use onezan_vst3_host::{Editor, MidiEvent};
use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How often the plugin's editor is serviced (its timers and X11 connection) while it is open.
const EDITOR_IDLE: Duration = Duration::from_millis(4);

/// How long settings stay unchanged before they are saved (a tempo drag saves once, at its end).
const SAVE_DELAY: Duration = Duration::from_secs(1);

/// The window's size at the first start.
const DEFAULT_SIZE: [f32; 2] = [1200.0, 760.0];
const MIN_SIZE: [f32; 2] = [640.0, 420.0];
/// Room left on the screen around the window (its frame and title bar aside), in points: a
/// little at the sides, the task bar's height and some below.
const SCREEN_MARGIN: [f32; 2] = [16.0, 64.0];

/// The window's inner size `want`, made smaller where the window (with its `frame`: title bar
/// and borders) would not fit on a `monitor` of that size; never below [`MIN_SIZE`].
fn fit_on_screen(want: egui::Vec2, frame: egui::Vec2, monitor: egui::Vec2) -> egui::Vec2 {
    let room = egui::vec2(
        monitor.x - frame.x - SCREEN_MARGIN[0],
        monitor.y - frame.y - SCREEN_MARGIN[1],
    );
    want.min(room).max(egui::Vec2::from(MIN_SIZE))
}

/// The size of the window's frame (outer minus inner size) and of its monitor, in points, once
/// the system has told them.
fn frame_and_monitor(ctx: &egui::Context) -> Option<(egui::Vec2, egui::Vec2)> {
    ctx.input(|i| {
        let v = i.viewport();
        let monitor = v.monitor_size.filter(|m| m.x > 1.0 && m.y > 1.0)?;
        let (outer, inner) = (v.outer_rect?.size(), v.inner_rect?.size());
        Some((egui::vec2(outer.x - inner.x, outer.y - inner.y), monitor))
    })
}

/// The embedded editor, shared by the window and the loop that services it (UI thread only).
type Shared = Rc<RefCell<Option<Embedded>>>;

/// Opens the window and runs until it is closed. When no window can be opened, a message box
/// says why (onezan is usually started with a double click, where nobody sees stderr).
///
/// # Errors
///
/// When no window can be opened.
pub fn run(opts: Options) -> Result<()> {
    let result = open(opts);
    if let Err(e) = &result {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(tr!("start-failed-title"))
            .set_description(cannot_start(&format!("{e:#}")))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
    result
}

/// The message for a window that cannot be opened because of `reason`.
fn cannot_start(reason: &str) -> String {
    let mut text = tr!("start-failed", reason = reason);
    if reason.to_lowercase().contains("opengl") {
        text.push_str("\n\n");
        text.push_str(&tr!("start-failed-opengl"));
    }
    text
}

fn open(mut opts: Options) -> Result<()> {
    let profiles = Profiles::open();
    let (store, settings) = Files::open(&profiles.current);
    let (language, note_names) = language_of(&settings);
    apply_language(language, note_names);
    opts.profile.clone_from(&profiles.current);
    opts.remembered = Remembered {
        plugin: settings.instrument.clone(),
        midi: settings.midi.clone(),
        output: settings.audio.clone().map(Into::into),
        timing: settings.midi_timing.as_deref().and_then(MidiTiming::from_name),
    };
    let size = settings
        .window
        .filter(|s| s.iter().all(|v| v.is_finite()))
        .map_or(DEFAULT_SIZE, |[w, h]| [w.max(MIN_SIZE[0]), h.max(MIN_SIZE[1])]);
    let native = eframe::NativeOptions {
        viewport: window("onezan").with_inner_size(size).with_min_inner_size(MIN_SIZE),
        ..Default::default()
    };
    let mut event_loop = {
        let mut b = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event();
        #[cfg(target_os = "linux")]
        {
            use winit::platform::x11::EventLoopBuilderExtX11;
            // VST3 editors embed only in X11 windows.
            b.with_x11();
        }
        b.build().map_err(|e| anyhow!("cannot open the window: {e}"))?
    };
    let embedded: Shared = Rc::default();
    let shared = Rc::clone(&embedded);
    // Set once the window (and its OpenGL context) exists and the app is made.
    let created = Rc::new(std::cell::Cell::new(false));
    let made = Rc::clone(&created);
    let mut app = eframe::create_native(
        "onezan",
        native,
        Box::new(move |cc| {
            made.set(true);
            let tempo = opts.metronome.is_none();
            let mut app = App::new(&cc.egui_ctx, &opts, shared, (profiles, store), settings);
            // The feature comes back as it was left, at its tempo (unless one was asked for).
            app.with_feature(&cc.egui_ctx, |f, cx| f.enter(cx));
            if tempo {
                app.take_tempo();
            }
            Ok(Box::new(app))
        }),
        &event_loop,
    );
    // Our own loop rather than eframe's: while the plugin's editor is open it is serviced every
    // few milliseconds without repainting the window (the plugin's timers fire 60+ times a second).
    loop {
        let timeout = embedded.borrow().is_some().then_some(EDITOR_IDLE);
        if let eframe::EframePumpStatus::Exit(_) = app.pump_eframe_app(&mut event_loop, timeout) {
            break;
        }
        if let Some(e) = embedded.borrow().as_ref() {
            e.editor().idle();
        }
    }
    if !created.get() {
        // eframe only logs why (see `last_error`).
        let why = crate::last_error::last().unwrap_or_else(|| "no reason was given".to_owned());
        bail!("{}", why.trim_start_matches("Exiting because of error: "));
    }
    Ok(())
}

/// The windows the bar's buttons open, each an OS window of its own (the plugin's editor would
/// cover anything drawn inside the main window).
/// The features' own windows are theirs.
#[derive(Default)]
struct OpenWindows {
    options: bool,
    instruments: bool,
    fit: Fits,
}

/// How each window sizes itself to its content.
#[derive(Default)]
struct Fits {
    options: Fit,
    instruments: Fit,
}

/// The features (see `features`): the one shown, and the others as they were left.
struct Features {
    active: Box<dyn Feature>,
    rest: Vec<Box<dyn Feature>>,
    /// Their ids in the purple button's order.
    order: Vec<&'static str>,
}

impl Features {
    /// All of them, as saved; `id` shown (else the first).
    fn new(saved: &Settings, id: &str) -> Self {
        let mut rest = crate::features::all();
        for f in &mut rest {
            f.load(saved.features.get(f.id()), saved);
        }
        let order = rest.iter().map(|f| f.id()).collect();
        let i = rest.iter().position(|f| f.id() == id).unwrap_or(0);
        let active = rest.swap_remove(i);
        Self { active, rest, order }
    }

    /// The ones in the menu, in order.
    fn listed(&self) -> impl Iterator<Item = &dyn Feature> {
        self.order.iter().filter_map(|id| self.get(id))
    }

    fn get(&self, id: &str) -> Option<&dyn Feature> {
        std::iter::once(&self.active)
            .chain(&self.rest)
            .find(|f| f.id() == id)
            .map(AsRef::as_ref)
    }

    /// `id` becomes the feature shown, the one before goes back with the others (the caller
    /// leaves it first and enters the new one). Whether there is such a feature.
    fn swap(&mut self, id: &str) -> bool {
        let Some(i) = self.rest.iter().position(|f| f.id() == id) else {
            return false;
        };
        let new = self.rest.swap_remove(i);
        let old = std::mem::replace(&mut self.active, new);
        self.rest.push(old);
        true
    }

    /// Each one's settings section.
    fn save(&self) -> std::collections::BTreeMap<String, serde_json::Value> {
        std::iter::once(&self.active)
            .chain(&self.rest)
            .map(|f| (f.id().to_owned(), f.save()))
            .collect()
    }
}

/// The feature shown, from the settings: saved, else from older settings (what was learned,
/// free play; the song when one was open).
fn feature_from(s: &Settings) -> &str {
    match (&s.feature, s.free_play, s.learn.as_deref()) {
        (Some(id), ..) => id,
        (None, true, _) => "free",
        (None, false, Some("song")) => "song",
        (None, false, Some("reading")) => "reading",
        (None, false, None) if s.song.is_some() => "song",
        _ => "scales",
    }
}

/// A choice made in one of the bar's menus, applied after the bar is drawn.
enum Pick {
    /// The MIDI port (a query for [`Session::choose_midi`]); `None`: the automatic choice.
    Midi(Option<String>),
    /// The audio output; `None`: the automatic choice.
    Output(Option<Output>),
    Timing(MidiTiming),
}

/// What the bar's menus list, read when a menu opens (listing audio outputs takes a moment).
#[derive(Default)]
struct MenuLists {
    ports: Option<Vec<String>>,
    outputs: Option<Vec<Output>>,
}

/// The MIDI keyboard as the bar shows it.
#[derive(Clone)]
enum MidiState {
    Connected(String),
    Waiting,
    Failed(String),
}

#[expect(clippy::struct_excessive_bools, reason = "independent switches")]
struct App {
    // Dropped in this order: the editor (removed from its window), then the plugin.
    /// The editor, until it is embedded at the first frame.
    editor: Option<Editor>,
    embedded: Shared,
    /// Why the middle shows no editor.
    editor_note: Option<String>,
    /// The window was sized to the editor once (or has a saved size, which wins).
    sized: bool,
    /// The window was checked against the screen's size once (and made smaller if too big).
    fitted: bool,
    session: Option<Session>,
    /// Why there is no session.
    error: Option<String>,
    keys: Arc<Keys>,
    midi: Arc<Mutex<MidiState>>,
    range: RangeInclusive<u8>,
    /// The key held down with the mouse on the on-screen keyboard.
    mouse_key: Option<u8>,
    /// The sustain pedal as pressed with the mouse (the bar's Pedal light).
    mouse_pedal: MousePedal,
    /// The metronome's tap tempo.
    tap: TapTempo,
    features: Features,
    /// The instrument's own window is shown, over the feature (which goes on behind it).
    editing: bool,
    /// The mouse's key at the last frame, to see when it is pressed.
    mouse_before: Option<u8>,
    /// Where the keyboard was drawn, and its keys: the notes fall onto them.
    keyboard_at: Option<(egui::Rect, RangeInclusive<u8>)>,
    /// The last chord played, shown dimmed once the keys are up.
    last_chord: Option<Chord>,
    /// Which of the windows of their own are open.
    open: OpenWindows,
    /// The installed instruments, scanned when that window first opens (and on "Rescan").
    instruments: Option<crate::known_plugins::Scan>,
    /// The starred instruments (class ids, in the order starred); listed first in that window.
    favorite_instruments: Vec<String>,
    /// Why the last switch of instrument did not work.
    instrument_note: Option<String>,
    /// Why the last audio output chosen did not work.
    audio_note: Option<String>,
    menus: MenuLists,
    /// What the app was started with; a switch of instrument starts again from it.
    opts: Options,
    /// Records the notes played (`None`: no practice history this run).
    recorder: Option<Recorder>,
    /// Where the keyboard's notes go: the recorder of the profile in use (the keyboard is told
    /// once, at the start, so a switch of profile changes what is in here).
    note_sink: NoteSink,
    /// The people using onezan here, and the one in use.
    profiles: Profiles,
    /// The Options window's profile section, between frames.
    profile_form: ProfileForm,
    /// The scale the recorder was last told about.
    recorded_scale: Option<String>,
    progress_path: Option<PathBuf>,
    /// Its size at the last frame: a desktop that resizes it gets it repainted.
    options_size: Option<egui::Rect>,
    /// The settings files of the profile in use.
    store: Files,
    /// The settings as read at the start: what cannot be read back now (the metronome without
    /// audio, the keyboard while unplugged) keeps its saved value.
    saved: Settings,
    /// The main window's inner size at the last frame, in points.
    window_size: Option<[f32; 2]>,
    /// When the settings first differed from the saved ones.
    changed_at: Option<Instant>,
    /// The built-in piano's volume (1.0: its own level), kept while another instrument plays.
    piano_volume: f32,
    /// Dark (the default) or light.
    theme: egui::ThemePreference,
    /// The UI's language and how notes are named, as chosen (`None`: automatic).
    language: Option<Lang>,
    note_names: Option<Naming>,
    /// Sight reading: each note got past lets its name fall.
    falling_names: bool,
    /// The tips done (see `tips`), kept in the settings.
    tips_done: Vec<String>,
    /// The keyboard's keys held at the last frame, to count the notes played.
    held_before: Vec<u8>,
    /// Notes played on the keyboard with a scale shown, for the scale's tip.
    scale_notes: u32,
    /// When a key was last struck, and the request keeping the screen on while onezan is played.
    last_note: Option<Instant>,
    awake: crate::awake::Awake,
    /// How late the player's notes arrive after the click heard (ms), from the timing
    /// calibration: taken off every note when judging.
    timing_offset_ms: f64,
    /// The timing calibration while it goes, with the metronome's tempo and on/off before it.
    calibrating: Option<(crate::calibration::Calibration, u32, bool)>,
    /// What the last calibration said, when it did not give an offset.
    calibration_note: Option<String>,
}

/// The built-in piano's volume as saved (1.0: its own level).
fn piano_volume(settings: &Settings) -> f32 {
    settings
        .piano_volume
        .filter(|v| v.is_finite())
        .map_or(1.0, |v| v.clamp(0.0, onezan_engine::MAX_PIANO_VOLUME))
}

/// What every note played on the keyboard is told to, on the MIDI thread: (key, velocity).
type NoteSink = Arc<Mutex<Option<Box<dyn Fn(u8, u8) + Send + Sync>>>>;

/// Starts recording into the history of the profile `profile`, the keyboard's notes going to
/// it through `sink`. The recorder and its file (`None`: no history this time; logged).
fn start_recorder(profile: &str, sink: &NoteSink) -> (Option<Recorder>, Option<PathBuf>) {
    let path = crate::progress::default_path(profile);
    let recorder = path.as_deref().and_then(Recorder::start);
    *sink.lock().unwrap_or_else(PoisonError::into_inner) = recorder
        .as_ref()
        .map(|r| -> Box<dyn Fn(u8, u8) + Send + Sync> { Box::new(r.note_sink()) });
    (recorder, path)
}

/// The Options window's profile section between frames: what is being typed or asked.
#[derive(Default)]
struct ProfileForm {
    /// The name typed for a new profile.
    new_name: String,
    /// The profile being renamed, and the name typed.
    renaming: Option<(String, String)>,
    /// The rename field is to take the keyboard (once: asked every frame, it gets no text).
    focus_rename: bool,
    /// The profile whose deletion waits to be confirmed.
    deleting: Option<String>,
}

/// A change asked for in the profile section or the bar's profile menu.
enum ProfileAction {
    Switch(String),
    Add(String),
    Rename(String, String),
    Delete(String),
}

fn midi_state(c: &MidiChange) -> MidiState {
    match c {
        MidiChange::Connected(p) => MidiState::Connected(p.clone()),
        MidiChange::Disconnected(_) => MidiState::Waiting,
        MidiChange::Failed { port, error } => MidiState::Failed(format!("cannot open {port}: {error}")),
    }
}

impl App {
    fn new(
        ctx: &egui::Context,
        opts: &Options,
        embedded: Shared,
        (profiles, store): (Profiles, Files),
        settings: Settings,
    ) -> Self {
        style_buttons(ctx);
        let theme = theme_from_name(settings.theme.as_deref());
        ctx.set_theme(theme);
        let (language, note_names) = language_of(&settings);
        apply_language(language, note_names);
        crate::staff::install(ctx);
        let keys = Arc::new(Keys::default());
        let note_sink = NoteSink::default();
        let sink = Arc::clone(&note_sink);
        keys.set_note_listener(move |key, velocity| {
            if let Some(f) = &*sink.lock().unwrap_or_else(PoisonError::into_inner) {
                f(key, velocity);
            }
        });
        let (recorder, progress_path) = start_recorder(&profiles.current, &note_sink);
        let repaint = ctx.clone();
        keys.set_waker(move || repaint.request_repaint());
        let midi = Arc::new(Mutex::new(MidiState::Waiting));
        let (session, error) = match start_session(ctx, opts, &keys, &midi) {
            Ok(s) => (Some(s), None),
            Err(e) => (None, Some(e)),
        };
        let (editor, editor_note) = session.as_ref().map_or((None, None), |s| make_editor(ctx, s));
        if let Some(m) = session.as_ref().map(Session::metronome) {
            apply_metronome(m, &settings.metronome, opts.metronome.is_none());
        }
        let piano_volume = piano_volume(&settings);
        let falling_names = settings.falling_names.unwrap_or(true);
        apply_piano_volume(session.as_ref(), piano_volume);
        Self {
            editor,
            embedded,
            editor_note,
            sized: settings.window.is_some(),
            fitted: false,
            session,
            error,
            keys,
            midi,
            range: keyboard::DEFAULT_RANGE,
            mouse_key: None,
            mouse_pedal: MousePedal::default(),
            tap: TapTempo::default(),
            features: Features::new(&settings, feature_from(&settings)),
            // Free play was shown in place of the instrument's window.
            editing: !settings.notes_view && !settings.free_play,
            mouse_before: None,
            keyboard_at: None,
            last_chord: None,
            open: OpenWindows::default(),
            instruments: None,
            favorite_instruments: settings.favorite_instruments.clone(),
            instrument_note: None,
            audio_note: None,
            menus: MenuLists::default(),
            opts: opts.clone(),
            recorder,
            note_sink,
            profiles,
            profile_form: ProfileForm::default(),
            recorded_scale: None,
            progress_path,
            options_size: None,
            store,
            window_size: settings.window,
            tips_done: settings.tips_done.clone(),
            timing_offset_ms: settings.timing_offset_ms.unwrap_or(0.0),
            calibrating: None,
            calibration_note: None,
            saved: settings,
            changed_at: None,
            piano_volume,
            falling_names,
            theme,
            language,
            note_names,
            held_before: Vec::new(),
            scale_notes: 0,
            last_note: None,
            awake: crate::awake::Awake::new(),
        }
    }

    /// The settings as they are now.
    fn settings(&self) -> Settings {
        let metronome = self.session.as_ref().map_or_else(
            || self.saved.metronome.clone(),
            |s| {
                let m = s.metronome();
                MetronomeSettings {
                    bpm: Some(m.bpm()),
                    volume: Some(m.volume()),
                    sound: Some(m.click().name().to_owned()),
                }
            },
        );
        let midi = match &*self.midi.lock().unwrap_or_else(PoisonError::into_inner) {
            MidiState::Connected(p) => Some(port_name(p).to_owned()),
            _ => self.saved.midi.clone(),
        };
        let (audio, midi_timing) = self.session.as_ref().map_or_else(
            || (self.saved.audio.clone(), self.saved.midi_timing.clone()),
            |s| {
                (
                    s.chosen_output().cloned().map(Into::into),
                    s.timing().map(|t| t.name().to_owned()),
                )
            },
        );
        Settings {
            audio,
            midi_timing,
            metronome,
            // "none" too: only a first start has none saved (and shows C major).
            feature: Some(self.features.active.id().to_owned()),
            features: self.features.save(),
            window: self.window_size,
            instrument: self.session.as_ref().map_or_else(
                || self.saved.instrument.clone(),
                // The built-in piano standing in is not a choice: keep the one saved.
                |s| {
                    if s.is_fallback() {
                        self.saved.instrument.clone()
                    } else {
                        Some(s.instrument().id().to_owned())
                    }
                },
            ),
            midi,
            favorite_instruments: self.favorite_instruments.clone(),
            notes_view: !self.editing,
            theme: theme_name(self.theme).map(str::to_owned),
            language: self.language.map(|l| l.id().to_owned()),
            note_names: self.note_names.map(|n| n.id().to_owned()),
            falling_names: (!self.falling_names).then_some(false),
            piano_volume: Some(self.piano_volume).filter(|v| (v - 1.0).abs() > f32::EPSILON),
            tips_done: self.tips_done.clone(),
            timing_offset_ms: (self.timing_offset_ms != 0.0).then_some(self.timing_offset_ms),
            ..Settings::default()
        }
    }

    /// Saves the settings once they have stayed the same for [`SAVE_DELAY`].
    fn keep_settings(&mut self, ctx: &egui::Context) {
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
            self.window_size = Some([r.width().round(), r.height().round()]);
        }
        let now = self.settings();
        if !self.store.changed(&now) {
            self.changed_at = None;
            return;
        }
        let since = *self.changed_at.get_or_insert_with(Instant::now);
        let waited = since.elapsed();
        if waited >= SAVE_DELAY {
            self.store.save(&now);
            self.changed_at = None;
        } else {
            ctx.request_repaint_after(SAVE_DELAY.saturating_sub(waited));
        }
    }

    fn bar(&mut self, ui: &mut egui::Ui) {
        let pal = crate::palette::of(ui.visuals().dark_mode);
        let notes_label = self.mode_label();
        let has_tempo = self.features.active.tempo().is_some();
        let (session, midi, keys) = (self.session.as_ref(), &self.midi, &self.keys);
        let lists = &mut self.menus;
        let (mut pick, mut pedal_clicked) = (None, false);
        let (options, instruments) = (&mut self.open.options, &mut self.open.instruments);
        // The tempo is the feature's: without one, no tempo to set.
        let metronome = session.map(|s| Arc::clone(s.metronome())).filter(|_| has_tempo);
        let tap = &mut self.tap;
        // Only with more than one profile: for one person there is nothing to switch.
        let profiles = Some(&self.profiles).filter(|p| p.list.len() > 1);
        let mut profile_pick = None;
        let editing = self.editing;
        let current = if editing {
            Choice::Instrument
        } else {
            Choice::Feature(self.features.active.id())
        };
        let menu: Vec<(&'static str, String, String)> =
            self.features.listed().map(|f| (f.id(), f.name(), f.hint())).collect();
        let mut choice = None;
        // The left part gives way (truncated) when the window is narrow; the picker stays whole.
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| {
                ui.label(RichText::new("onezan").strong().size(18.0));
                ui.separator();
                let section = |label| session.and_then(|s| s.section(label));
                let none = tr!("bar-none");
                let short = |label| section(label).map_or(none.as_str(), |s: &Section| s.short.as_str());
                // The built-in piano by its name in the UI's language (the report keeps the id).
                let instrument = match short("plugin") {
                    n if n == crate::piano::NAME => tr!("piano-name"),
                    n => n.to_owned(),
                };
                let text = tr!("bar-instrument", name = shorten(&instrument));
                let r = window_button(ui, instruments, "instruments", text);
                if let Some(s) = section("plugin") {
                    r.on_hover_text(tr!("bar-instrument-hint", about = explain(s)));
                }
                ui.separator();

                let midi = midi.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let (text, dot) = match &midi {
                    MidiState::Connected(p) => (p.clone(), pal.good),
                    MidiState::Waiting => (tr!("bar-midi-waiting"), Color32::GRAY),
                    MidiState::Failed(e) => (e.clone(), pal.bad),
                };
                let connected = match &midi {
                    MidiState::Connected(p) => Some(p.as_str()),
                    _ => None,
                };
                let r = menu_item(ui, "MIDI", &shorten(&text), Some(dot), section("MIDI in"));
                let shown = egui::Popup::menu(&r)
                    .align(egui::RectAlign::BOTTOM_START)
                    .align_alternatives(&[egui::RectAlign::BOTTOM_END])
                    .show(|ui| {
                        let ports = lists
                            .ports
                            .get_or_insert_with(|| onezan_engine::midi_input_ports().unwrap_or_default());
                        midi_menu(ui, ports, connected, session.and_then(Session::chosen_midi), &mut pick);
                    });
                if shown.is_none() {
                    lists.ports = None;
                }
                // Always there, lit while the pedal is down: the layout does not move. A click
                // presses or releases it.
                let pedal = if keys.sustain() { pal.fair } else { pal.track };
                pedal_clicked = pedal_item(ui, pedal);
                // What onezan is for now, chosen from its features.
                let r = mode_button(ui, !editing, &notes_label).on_hover_text(tr!("bar-mode-hint"));
                egui::Popup::menu(&r)
                    .align(egui::RectAlign::BOTTOM_START)
                    .show(|ui| feature_menu(ui, &menu, current, &mut choice));
                ui.separator();
            },
            |ui| {
                if let Some(p) = profiles {
                    profile_pick = profile_menu(ui, p);
                    ui.separator();
                }
                window_button(ui, options, "options", tr!("bar-options")).on_hover_text(tr!("bar-options-hint"));
                if let Some(m) = &metronome {
                    ui.separator();
                    metronome_controls(ui, m, tap);
                }
            },
        );
        if let Some(p) = pick {
            self.apply(p);
        }
        if let Some(a) = profile_pick {
            self.profile_action(ui.ctx(), a);
        }
        match choice {
            Some(Choice::Feature(id)) => self.show_feature(ui.ctx(), id),
            Some(Choice::Instrument) => self.editing = true,
            None => {}
        }
        if pedal_clicked {
            let event = self.mouse_pedal.click(self.keys.sustain());
            self.keys.set_sustain(self.mouse_pedal.pressed);
            if let Some(s) = self.session.as_mut() {
                s.play(event);
            }
        }
    }

    /// Releases the pedal the mouse pressed once the keyboard's pedal is released.
    fn follow_pedal(&mut self) {
        if let Some(event) = self.mouse_pedal.follow(self.keys.sustain())
            && let Some(s) = self.session.as_mut()
        {
            s.play(event);
        }
    }

    /// Applies a choice from the bar's menus.
    fn apply(&mut self, pick: Pick) {
        let Some(s) = self.session.as_mut() else { return };
        match pick {
            Pick::Midi(query) => s.choose_midi(query),
            Pick::Timing(t) => s.set_timing(t),
            Pick::Output(o) => {
                self.audio_note = s.set_output(o.as_ref()).err().map(|e| {
                    let name = o.as_ref().map_or_else(|| tr!("audio-automatic-choice"), Output::label);
                    tr!("audio-failed", name = name, why = format!("{e:#}"))
                });
                crate::report::print_report(s);
            }
        }
    }

    /// The options, in a window of their own: the plugin's editor covers anything drawn over
    /// the main window.
    fn options_window(&mut self, ctx: &egui::Context) {
        let metronome = self.metronome().cloned();
        let fit = &mut self.open.fit.options;
        let builder = fit.sized(window("onezan options"), [420.0, 560.0]);
        let size = &mut self.options_size;
        let (session, audio_note, lists) = (self.session.as_ref(), self.audio_note.as_deref(), &mut self.menus);
        let theme = &mut self.theme;
        let (language, note_names) = (&mut self.language, &mut self.note_names);
        let falling_names = &mut self.falling_names;
        let mut pick = None;
        let calibration_state = CalibrationState {
            measured: self.calibrating.as_ref().map(|(c, ..)| c.offsets_ms.len()),
            offset_ms: self.timing_offset_ms,
            note: self.calibration_note.as_deref(),
        };
        let calibration_action = &mut None;
        let (profiles, form, profile_action) = (&self.profiles, &mut self.profile_form, &mut None);
        let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("options"), builder, |ui, _| {
            let now = ui.ctx().input(|i| i.viewport().inner_rect);
            if now != *size {
                // Tiling desktops resize new windows at once; seen once without a repaint.
                *size = now;
                ui.ctx().request_repaint();
            }
            egui::CentralPanel::default().show(ui, |ui| {
                fit.show(ui, |ui| {
                    ui.heading(tr!("options-metronome"));
                    ui.add_space(6.0);
                    match &metronome {
                        Some(m) => metronome_options(ui, m),
                        None => {
                            ui.label(tr!("options-no-audio"));
                        }
                    }
                    if let Some(s) = session {
                        let in_use = |label| {
                            s.section(label)
                                .map_or_else(String::new, |sec: &Section| sec.short.clone())
                        };
                        ui.add_space(12.0);
                        ui.heading(tr!("options-audio"));
                        ui.label(RichText::new(tr!("options-in-use", what = in_use("audio out"))).weak())
                            .on_hover_text(s.section("audio out").map_or_else(String::new, explain));
                        ui.add_space(4.0);
                        // Listed when the window opens (it takes a moment), again after it is reopened.
                        let outputs = lists.outputs.get_or_insert_with(onezan_engine::audio_outputs);
                        output_menu(ui, outputs, s, audio_note, &mut pick);
                        ui.add_space(12.0);
                        ui.heading(tr!("options-timing"));
                        ui.label(RichText::new(tr!("options-in-use", what = in_use("timing"))).weak())
                            .on_hover_text(s.section("timing").map_or_else(String::new, explain));
                        ui.add_space(4.0);
                        timing_menu(ui, s.timing(), &mut pick);
                        ui.add_space(12.0);
                        ui.heading(tr!("options-calibration"));
                        *calibration_action = calibration_section(ui, &calibration_state, s.output_delay());
                    }
                    ui.add_space(12.0);
                    reading_options(ui, falling_names);
                    ui.add_space(12.0);
                    ui.heading(tr!("options-language"));
                    language_options(ui, language, note_names);
                    ui.add_space(12.0);
                    ui.heading(tr!("options-appearance"));
                    crate::widgets::row(ui, |ui| {
                        for (choice, label) in [
                            (egui::ThemePreference::Dark, tr!("options-dark")),
                            (egui::ThemePreference::Light, tr!("options-light")),
                        ] {
                            if ui.radio_value(theme, choice, label).clicked() {
                                ui.ctx().set_theme(choice);
                            }
                        }
                    });
                    ui.add_space(12.0);
                    ui.heading(tr!("options-profiles"));
                    *profile_action = profile_section(ui, profiles, form);
                });
            });
            ui.ctx().input(|i| i.viewport().close_requested())
        });
        if let Some(p) = pick {
            self.apply(p);
        }
        if let Some(a) = profile_action.take() {
            self.profile_action(ctx, a);
        }
        match calibration_action.take() {
            Some(CalibrationAction::Start) => self.start_calibration(ctx),
            Some(CalibrationAction::Stop) => self.end_calibration(),
            Some(CalibrationAction::Reset) => {
                self.timing_offset_ms = 0.0;
                self.calibration_note = None;
            }
            None => {}
        }
        if close {
            self.open.options = false;
            self.open.fit.options.closed();
            self.options_size = None;
            self.menus.outputs = None;
        }
    }

    /// Switches to the instrument `class_id`: the current one's sound is saved, its editor
    /// removed and audio stopped; then the new one starts (with its own saved sound) on the same
    /// keyboard, metronome and scale. If it fails, the previous instrument comes back.
    fn switch_instrument(&mut self, ctx: &egui::Context, class_id: &str) {
        self.restart_instrument(ctx, Some(class_id));
    }

    /// Starts the instrument again, as [`App::switch_instrument`]: `class_id`, else (`None`) the
    /// profile's own (the one in `saved`, else the automatic choice), with the profile's sound.
    fn restart_instrument(&mut self, ctx: &egui::Context, class_id: Option<&str>) {
        let now = self.settings();
        let ticking = self.session.as_ref().is_some_and(|s| s.metronome().is_on());
        let chosen_midi = self.session.as_ref().and_then(|s| s.chosen_midi().map(str::to_owned));
        let previous = self.session.as_ref().map(|s| s.instrument().id().to_owned());
        // In this order: the editor leaves its window, then the plugin goes.
        drop(self.embedded.borrow_mut().take());
        drop(self.editor.take());
        if let Some(s) = self.session.take() {
            s.save_sound();
            s.stop();
        }
        let mut opts = self.opts.clone();
        opts.plugin = class_id.map(str::to_owned);
        opts.remembered.plugin.clone_from(&self.saved.instrument);
        opts.metronome = None;
        // The keyboard in use now, if any (else the usual choice); the output and timing in use.
        opts.remembered.midi.clone_from(&now.midi);
        opts.remembered.output = now.audio.clone().map(Into::into);
        opts.remembered.timing = now.midi_timing.as_deref().and_then(MidiTiming::from_name);
        opts.midi = chosen_midi;
        let session = match start_session(ctx, &opts, &self.keys, &self.midi) {
            Ok(s) => {
                self.instrument_note = None;
                Some(s)
            }
            Err(e) => {
                self.instrument_note = Some(tr!("instrument-switch-failed", why = e));
                previous.and_then(|p| {
                    opts.plugin = Some(p);
                    start_session(ctx, &opts, &self.keys, &self.midi).ok()
                })
            }
        };
        if let Some(m) = session.as_ref().map(Session::metronome) {
            apply_metronome(m, &now.metronome, true);
            m.set_on(ticking);
        }
        apply_piano_volume(session.as_ref(), self.piano_volume);
        self.error = session.is_none().then(|| tr!("instrument-none-started"));
        (self.editor, self.editor_note) = session.as_ref().map_or((None, None), |s| make_editor(ctx, s));
        self.session = session;
    }

    /// Once, as soon as the screen's size is known: a window bigger than the screen (the default
    /// size on a small screen, or a size saved on a bigger one) is made to fit and moved to the
    /// top, centred, so the bar and the keyboard are on screen.
    fn fit_window(&mut self, ctx: &egui::Context) {
        let Some((frame, monitor)) = frame_and_monitor(ctx) else {
            return;
        };
        self.fitted = true;
        let Some(inner) = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size())) else {
            return;
        };
        let fitted = fit_on_screen(inner, frame, monitor);
        if fitted == inner {
            return;
        }
        log::info!("the window ({inner:?}) does not fit on the screen ({monitor:?}): now {fitted:?}");
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(fitted));
        let x = ((monitor.x - fitted.x - frame.x) / 2.0).max(0.0);
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, 0.0)));
    }

    /// The installed instruments, in a window of their own: click one to switch to it.
    fn instruments_window(&mut self, ctx: &egui::Context) {
        let scan = self.instruments.get_or_insert_with(|| {
            let mut scan = crate::plugins::installed();
            scan.plugins.retain(PluginInfo::is_instrument);
            scan
        });
        let list = &scan.plugins;
        let current = self.session.as_ref().map(|s| s.instrument().id().to_owned());
        let note = self.instrument_note.clone();
        let fit = &mut self.open.fit.instruments;
        let builder = fit.sized(window("onezan instruments"), [440.0, 420.0]);
        let (mut pick, mut rescan, mut toggle_star) = (None, false, None::<String>);
        let mut retry = None::<std::path::PathBuf>;
        let favorites = &self.favorite_instruments;
        let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("instruments"), builder, |ui, _| {
            egui::CentralPanel::default().show(ui, |ui| {
                if let Some(n) = &note {
                    ui.label(RichText::new(n).color(crate::palette::of(ui.visuals().dark_mode).bad));
                    ui.separator();
                }
                crate::widgets::row(ui, |ui| {
                    if ui
                        .button(tr!("instruments-rescan"))
                        .on_hover_text(tr!("instruments-rescan-hint"))
                        .clicked()
                    {
                        rescan = true;
                    }
                    ui.label(RichText::new(tr!("instruments-installed", n = list.len())).weak());
                });
                ui.separator();
                if list.is_empty() {
                    let dirs = onezan_vst3_host::default_search_paths();
                    let dirs: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
                    ui.label(tr!("instruments-none-found", dirs = dirs.join("\n")));
                    ui.separator();
                }
                // Starred ones in a group above.
                let rows = instrument_rows(scan);
                let (starred, rest): (Vec<_>, Vec<_>) = rows.iter().partition(|(id, ..)| favorites.contains(id));
                let mut row = |ui: &mut egui::Ui, (id, text, hover): &(String, RichText, String)| {
                    crate::widgets::row(ui, |ui| {
                        if star(ui, favorites.contains(id)) {
                            toggle_star = Some(id.clone());
                        }
                        let selected = current.as_deref() == Some(id.as_str());
                        let r = ui.selectable_label(selected, text.clone()).on_hover_text(hover);
                        if r.clicked() && !selected {
                            pick = Some(id.clone());
                        }
                    });
                };
                fit.show(ui, |ui| {
                    if !starred.is_empty() {
                        ui.label(RichText::new(tr!("scales-favorites")).strong());
                        for r in &starred {
                            row(ui, r);
                        }
                        ui.separator();
                        ui.label(RichText::new(tr!("instruments-all")).strong());
                    }
                    for r in &rest {
                        row(ui, r);
                    }
                    skipped_bundles(ui, &scan.crashed, &mut retry);
                });
            });
            ui.ctx().input(|i| i.viewport().close_requested())
        });
        if let Some(id) = toggle_star {
            toggle_favorite(&mut self.favorite_instruments, &id);
        }
        if let Some(bundle) = retry {
            crate::known_plugins::forgive(&bundle);
            rescan = true;
        }
        if rescan {
            self.instruments = None;
        }
        if let Some(id) = pick {
            self.switch_instrument(ctx, &id);
            // A plugin that crashed before and loads now is no longer marked.
            self.instruments = None;
        }
        if close {
            self.open.instruments = false;
            self.open.fit.instruments.closed();
        }
    }

    /// The middle: the plugin's editor, embedded at the first frame and kept in place.
    fn instrument(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let ppp = ui.ctx().pixels_per_point();
        let r = ui.max_rect();
        let px = |v: f32| (v * ppp).round();
        let area = PixelRect {
            x: to_i32(px(r.left())),
            y: to_i32(px(r.top())),
            w: to_u32(px(r.width())),
            h: to_u32(px(r.height())),
        };
        if let Some(editor) = self.editor.take() {
            let _busy = self
                .session
                .as_ref()
                .and_then(|s| s.instrument().plugin())
                .map(|p| crate::known_plugins::guard(p.bundle(), crate::known_plugins::Activity::OpeningEditor));
            match window_id(frame).and_then(|parent| Embedded::new(editor, parent, area)) {
                Ok(e) => *self.embedded.borrow_mut() = Some(e),
                Err(why) => {
                    log::warn!("plugin editor not shown: {why}");
                    self.editor_note = Some(why);
                }
            }
        }
        if let Some(e) = self.embedded.borrow_mut().as_mut() {
            if !self.sized {
                // Once: make the window fit the editor (a tiling desktop may not allow it).
                self.sized = true;
                let (w, h) = (f32::from(to_u16(e.size.0)) / ppp, f32::from(to_u16(e.size.1)) / ppp);
                let other = ui.ctx().content_rect().height() - r.height();
                let mut size = egui::vec2(w.max(640.0), h + other);
                if let Some((frame, monitor)) = frame_and_monitor(ui.ctx()) {
                    size = fit_on_screen(size, frame, monitor);
                }
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
            e.place(area);
            return;
        }
        self.placeholder(ui);
    }

    fn placeholder(&mut self, ui: &mut egui::Ui) {
        if self.error.is_none() && self.session.as_ref().is_some_and(|s| s.instrument().piano().is_some()) {
            self.piano_page(ui);
            return;
        }
        ui.centered_and_justified(|ui| match (&self.session, &self.error) {
            (_, Some(e)) => {
                ui.label(RichText::new(e).color(crate::palette::of(ui.visuals().dark_mode).bad));
            }
            (Some(s), None) => {
                let name = s.section("plugin").map_or("", |p| p.short.as_str());
                let why = self.editor_note.as_deref().unwrap_or("");
                ui.label(RichText::new(tr!("instrument-no-window", name = name, why = why)).weak());
            }
            (None, None) => {}
        });
    }

    /// The built-in piano's page in place of a plugin's window: a drawing of an upright piano,
    /// what it is, and its volume.
    fn piano_page(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.session.as_ref() else { return };
        let Some(piano) = s.instrument().piano() else { return };
        let fallback = s.is_fallback();
        let volume = &mut self.piano_volume;
        let grey = ui.visuals().weak_text_color();
        let free = ui.available_height();
        ui.vertical_centered(|ui| {
            // The drawing, name, credit and slider together, about 330 points high, centred.
            let size = egui::vec2(220.0, 190.0);
            let height = if fallback { 370.0 } else { 330.0 };
            ui.add_space(((free - height) / 2.0).max(8.0));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            upright_piano(ui.painter(), rect, grey);
            ui.add_space(16.0);
            ui.label(RichText::new(tr!("piano-name")).size(18.0).color(grey));
            ui.label(RichText::new(tr!("piano-credit")).weak());
            if fallback {
                ui.label(RichText::new(tr!("piano-fallback")).weak());
            }
            ui.add_space(16.0);
            // A row of its own, centred under the text (a slider alone keeps to the left).
            let row = egui::Rect::from_center_size(
                egui::pos2(ui.max_rect().center().x, ui.cursor().top() + 12.0),
                egui::vec2(280.0, 24.0),
            );
            ui.spacing_mut().slider_width = 170.0;
            crate::widgets::controls_line_up(ui);
            let r = ui.put(
                row,
                percent_slider(volume, onezan_engine::MAX_PIANO_VOLUME).text("Volume"),
            );
            if r.changed() {
                piano.set_volume(*volume);
            }
        });
    }

    fn keyboard(&mut self, ui: &mut egui::Ui) {
        // A key played outside the range widens it, so every played key stays visible.
        for key in 0..=127u8 {
            if self.keys.held(key) && !self.range.contains(&key) {
                self.range = keyboard::widen(&self.range, key);
            }
        }
        // The fingering shown widens it too, but only while it is shown; so does what the
        // feature shows, while it is in sight.
        let f = &self.features.active;
        let (preview, exercise) = f.fingering();
        let shown = preview.shown(exercise);
        let mut range = shown.keys().fold(self.range.clone(), |r, key| keyboard::widen(&r, key));
        if !self.editing {
            range = f.widen(range);
        }
        self.keyboard_at = Some((ui.available_rect_before_wrap(), range.clone()));
        let sounding = f.practice().map_or(&[][..], Practice::sounding);
        let (keys, mouse) = (&self.keys, self.mouse_key);
        let looks = KeyLooks::new(&shown, &self.held_keys());
        let held = keyboard::show(ui, range, |key| {
            let velocity = keys
                .velocity(key)
                .or_else(|| (mouse == Some(key)).then_some(MOUSE_VELOCITY))
                .or_else(|| sounding.iter().find(|&&(k, _)| k == key).map(|&(_, v)| v));
            looks.look(key, velocity)
        });
        self.play_mouse(held);
    }

    /// Marks the tips done that were (see `tips`): notes played on the keyboard with a scale
    /// shown, the metronome started, the falling notes opened.
    fn follow_tips(&mut self) {
        let done = |t: Tip| self.tips_done.iter().any(|d| d == t.id());
        if !done(Tip::Scale) && self.features.active.fingering().0 != Preview::Off {
            let held: Vec<u8> = (0..=127u8).filter(|&k| self.keys.held(k)).collect();
            let new = held.iter().filter(|k| !self.held_before.contains(k)).count();
            self.scale_notes = self.scale_notes.saturating_add(u32::try_from(new).unwrap_or(u32::MAX));
            self.held_before = held;
            if self.scale_notes >= tips::SCALE_NOTES {
                tips::mark(&mut self.tips_done, Tip::Scale);
            }
        }
        if self.metronome().is_some_and(|m| m.is_on()) {
            tips::mark(&mut self.tips_done, Tip::Metronome);
        }
        if !self.editing {
            tips::mark(&mut self.tips_done, Tip::LearnSong);
        }
    }

    /// The tip for the line above the keyboard, if any.
    fn tip(&self) -> Option<Tip> {
        let keyboard = matches!(
            *self.midi.lock().unwrap_or_else(PoisonError::into_inner),
            MidiState::Connected(_)
        );
        tips::next(&tips::Facts {
            keyboard,
            scale: self.features.active.fingering().0 != Preview::Off,
            done: &self.tips_done,
        })
    }

    fn held_keys(&self) -> Vec<u8> {
        (0..=127u8)
            .filter(|&k| self.keys.held(k) || self.mouse_key == Some(k))
            .collect()
    }

    /// The line above the keyboard: the chord held (its symbol, name and notes), the notes when
    /// they make no chord; with the keys up, a tip for someone new (see `tips`), else the last
    /// chord, dimmed.
    fn chord_line(&mut self, ui: &mut egui::Ui) {
        let reading = chords::read(&self.held_keys());
        if let Some(Reading::Chord(c)) = &reading {
            self.last_chord = Some(c.clone());
        }
        let tip = if reading.is_none() { self.tip() } else { None };
        if let Some(t) = tip {
            let scale = match self.features.active.fingering().0 {
                Preview::Scale(s) => names::scale(s),
                Preview::Off => tr!("scales-none"),
            };
            let text = t.text(&scale);
            ui.horizontal_centered(|ui| ui.label(text));
            return;
        }
        ui.horizontal_centered(|ui| match (&reading, &self.last_chord) {
            (Some(Reading::Chord(c)), _) => {
                ui.label(RichText::new(names::chord_symbol(c)).strong().size(22.0));
                ui.label(RichText::new(names::chord_name(c)).size(15.0));
                ui.label(RichText::new(names::notes(&c.tones)).weak().size(15.0));
            }
            (Some(Reading::Notes { tones, interval, .. }), _) => {
                ui.label(RichText::new(names::notes(tones)).size(15.0));
                if let Some(i) = interval {
                    ui.label(RichText::new(names::interval(*i)).weak().size(15.0));
                }
            }
            (None, Some(c)) => {
                ui.label(RichText::new(names::chord_symbol(c)).weak().size(22.0));
                ui.label(RichText::new(names::chord_name(c)).weak().size(15.0));
                ui.label(RichText::new(names::notes(&c.tones)).weak().size(15.0));
            }
            (None, None) => {
                ui.label(RichText::new(tr!("chord-line-empty")).weak());
            }
        });
    }

    /// Plays the key the mouse holds on the on-screen keyboard: a note at full velocity, released
    /// when the button goes up or the mouse slides to another key.
    fn play_mouse(&mut self, held: Option<u8>) {
        if held == self.mouse_key {
            return;
        }
        if let Some(s) = self.session.as_mut() {
            if let Some(key) = self.mouse_key {
                s.play(note_off(key));
            }
            if let Some(key) = held {
                s.play(note_on(key, MOUSE_VELOCITY));
            }
        }
        self.mouse_key = held;
    }
}

/// The shell around the features (see `features`): what it gives them, and the shared controls
/// that ask them what they mean.
impl App {
    fn metronome(&self) -> Option<&Arc<Metronome>> {
        self.session.as_ref().map(Session::metronome)
    }

    /// The metronome's tempo (the default without audio).
    fn bpm(&self) -> f64 {
        f64::from(self.metronome().map_or(crate::features::DEFAULT_BPM, |m| m.bpm()))
    }

    /// Calls `f` with the feature shown and what it may use of the app.
    fn with_feature<R>(&mut self, ctx: &egui::Context, f: impl FnOnce(&mut dyn Feature, &mut Cx<'_>) -> R) -> R {
        let held = self.held_keys();
        let bpm = self.bpm();
        let mut cx = Cx {
            ctx,
            metronome: self.metronome().cloned(),
            session: self.session.as_mut(),
            recorder: self.recorder.as_ref(),
            progress_path: self.progress_path.as_deref(),
            held,
            time: ctx.input(|i| i.time),
            bpm,
            key_delay_secs: self.timing_offset_ms / 1000.0,
            falling_names: self.falling_names,
            shown: !self.editing,
        };
        f(self.features.active.as_mut(), &mut cx)
    }

    /// The metronome takes the feature's tempo.
    fn take_tempo(&mut self) {
        let bpm = self.features.active.tempo().map(|t| *t);
        if let (Some(bpm), Some(m)) = (bpm, self.metronome()) {
            m.set_bpm(bpm);
        }
    }

    /// The feature keeps the tempo the metronome is set to (not the calibration's).
    fn keep_tempo(&mut self) {
        let Some(bpm) = self.metronome().map(|m| m.bpm()) else {
            return;
        };
        if self.calibrating.is_none()
            && let Some(t) = self.features.active.tempo()
        {
            *t = bpm;
        }
    }

    /// Shows the feature `id`: the one before is left (its run stops), the new one entered at its
    /// tempo; the instrument's window goes.
    fn show_feature(&mut self, ctx: &egui::Context, id: &str) {
        self.editing = false;
        if self.features.active.id() == id {
            return;
        }
        self.with_feature(ctx, |f, cx| f.leave(cx));
        if self.features.swap(id) {
            self.with_feature(ctx, |f, cx| f.enter(cx));
            self.take_tempo();
        }
    }

    /// Applies a change to the profiles. The list is saved at once.
    fn profile_action(&mut self, ctx: &egui::Context, action: ProfileAction) {
        let (config, data) = (crate::settings::config_dir(), crate::settings::data_dir());
        match action {
            ProfileAction::Switch(id) => {
                self.switch_profile(ctx, &id);
                return;
            }
            ProfileAction::Add(name) => {
                let id = self.profiles.add(&name, config.as_deref(), data.as_deref());
                self.profile_form.new_name.clear();
                // Someone adding a profile is about to use it.
                self.switch_profile(ctx, &id);
            }
            ProfileAction::Rename(id, name) => {
                self.profiles.rename(&id, &name);
                self.profile_form.renaming = None;
            }
            ProfileAction::Delete(id) => {
                self.profiles.delete(&id, config.as_deref(), data.as_deref());
                self.profile_form.deleting = None;
            }
        }
        self.profiles.save();
    }

    /// Changes to the profile `id`: what is going on stops and the settings are saved, then
    /// its own settings, history and instrument (with its sound) come in. What the computer's
    /// profiles share (audio, keyboard) stays as it is.
    fn switch_profile(&mut self, ctx: &egui::Context, id: &str) {
        if id == self.profiles.current || self.profiles.get(id).is_none() {
            return;
        }
        if self.calibrating.is_some() {
            self.end_calibration();
        }
        self.with_feature(ctx, |f, cx| f.leave(cx));
        let now = self.settings();
        self.store.save(&now);
        self.changed_at = None;
        id.clone_into(&mut self.profiles.current);
        self.profiles.save();
        let (store, settings) = Files::open(id);
        let settings = settings.with_shared(&now);
        self.store = store;
        // Writes the last notes into the history of the one before.
        drop(self.recorder.take());
        (self.recorder, self.progress_path) = start_recorder(id, &self.note_sink);
        self.recorded_scale = None;
        self.theme = theme_from_name(settings.theme.as_deref());
        ctx.set_theme(self.theme);
        (self.language, self.note_names) = language_of(&settings);
        apply_language(self.language, self.note_names);
        self.features = Features::new(&settings, feature_from(&settings));
        self.tips_done.clone_from(&settings.tips_done);
        self.scale_notes = 0;
        // Their own instrument with their own sound (the same plugin may sound different).
        self.favorite_instruments.clone_from(&settings.favorite_instruments);
        self.piano_volume = piano_volume(&settings);
        self.falling_names = settings.falling_names.unwrap_or(true);
        self.saved = settings.clone();
        id.clone_into(&mut self.opts.profile);
        self.restart_instrument(ctx, None);
        if let Some(m) = self.metronome() {
            // What this profile never set is the metronome's default, not the last person's.
            let d = Metronome::default();
            let saved = &settings.metronome;
            let metronome = MetronomeSettings {
                bpm: saved.bpm,
                volume: saved.volume.or_else(|| Some(d.volume())),
                sound: saved.sound.clone().or_else(|| Some(d.click().name().to_owned())),
            };
            apply_metronome(m, &metronome, true);
        }
        self.with_feature(ctx, |f, cx| f.enter(cx));
        self.take_tempo();
    }

    /// The purple button's text: the feature, or the instrument's window with the score of a run
    /// going on behind it.
    fn mode_label(&self) -> String {
        let f = &self.features.active;
        if !self.editing {
            return f.name();
        }
        f.practice().and_then(Practice::live).map_or_else(
            || tr!("edit-instrument"),
            |r| {
                let (hit, all) = r.score();
                format!("{} · {} ▶ {hit}/{all}", tr!("edit-instrument"), f.name())
            },
        )
    }

    /// Tells the recorder the scale whose fingering is shown, when it changes: the notes
    /// played count for it.
    fn record_scale(&mut self) {
        let (preview, _) = self.features.active.fingering();
        let now = (preview != Preview::Off).then(|| preview.name());
        if now != self.recorded_scale {
            if let Some(r) = &self.recorder {
                r.set_scale(now.clone());
            }
            self.recorded_scale = now;
        }
    }

    /// Space: the feature's run starts or stops; without one (or behind the instrument's
    /// window, with none going), the metronome.
    fn space(&mut self, ctx: &egui::Context) {
        let practice = self.features.active.practice();
        if practice.is_some_and(|p| !self.editing || p.running()) {
            self.with_feature(ctx, crate::features::toggle_run);
        } else if let Some(m) = self.metronome() {
            m.set_on(!m.is_on());
        }
    }

    /// Opens a file dropped on the window in the feature that opens it, which is then shown.
    fn take_file(&mut self, ctx: &egui::Context) {
        let Some(path) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) else {
            return;
        };
        let Some(id) = self.features.listed().find(|f| f.opens(&path)).map(Feature::id) else {
            return;
        };
        self.show_feature(ctx, id);
        if self.with_feature(ctx, |f, cx| f.open(path, cx)) {
            self.take_tempo();
        }
    }

    /// Keeps the screen on while onezan is played (see `awake`); while that rests on the last
    /// note alone, a frame comes when it runs out, so the screen may sleep then.
    fn keep_awake(&mut self, ctx: &egui::Context) {
        let going = self.metronome().is_some_and(|m| m.is_on())
            || self.features.active.practice().is_some_and(Practice::running);
        let (on, until) = crate::awake::wanted(self.last_note, Instant::now(), going);
        self.awake.set(on);
        if let Some(d) = until {
            ctx.request_repaint_after(d);
        }
    }

    /// The feature's frame: the keys struck since the last one (the keyboard's with when they
    /// arrived, to the millisecond; the mouse's now). The calibrated delay goes in [`Cx`].
    fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let struck = self.keys.take_presses();
        if !struck.is_empty() {
            self.last_note = Some(now);
        }
        let mouse = std::mem::replace(&mut self.mouse_before, self.mouse_key);
        if self.calibrating.is_some() {
            self.calibrate(&struck, now, ctx);
            return;
        }
        let bpm = self.bpm();
        let mut presses: Vec<Press> = struck
            .into_iter()
            .map(|p| Press {
                key: p.key,
                velocity: Some(p.velocity),
                ago: now.saturating_duration_since(p.at).as_secs_f64() * bpm / 60.0,
            })
            .collect();
        if let Some(key) = self.mouse_key.filter(|&k| mouse != Some(k)) {
            presses.push(Press {
                key,
                velocity: None,
                ago: 0.0,
            });
        }
        self.with_feature(ctx, |f, cx| f.tick(cx, &presses));
        self.keep_tempo();
        let silent = self.features.active.practice().is_some_and(Practice::silent_now);
        if let Some(m) = self.metronome() {
            m.set_silent(silent);
        }
    }

    /// The feature in place of the instrument's window: the controls row, and its notes above
    /// the keys.
    fn feature_view(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 4))
            .fill(ui.visuals().panel_fill)
            .show(ui, |ui| self.controls_row(ui));
        // What is in sight: a controls row wider than the window widens the space below it.
        let area = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        ui.allocate_rect(area, egui::Sense::hover());
        let painter = ui.painter_at(area);
        let spans = self
            .keyboard_at
            .as_ref()
            .map_or_else(Vec::new, |(r, range)| keyboard::key_spans(*r, range.clone()));
        self.with_feature(ui.ctx(), |f, cx| f.draw(&painter, area, &spans, cx));
    }

    /// The row above the notes: Start, the view and the run's switches where the feature has
    /// them, then its own controls; the score at the end.
    fn controls_row(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        crate::widgets::row(ui, |ui| {
            ui.set_min_width(ui.available_width());
            self.with_feature(&ctx, |f, cx| {
                if let Some(p) = f.practice() {
                    let label = if p.running() { tr!("run-stop") } else { tr!("run-start") };
                    if ui.button(label).on_hover_text(tr!("key-space")).clicked() {
                        crate::features::toggle_run(f, cx);
                    }
                }
                if let Some(view) = f.view() {
                    crate::widgets::segmented(
                        ui,
                        view,
                        &[
                            (View::Falling, &tr!("view-falling"), &tr!("view-falling-hint")),
                            (View::Staff, &tr!("view-staff"), &tr!("view-staff-hint")),
                        ],
                    );
                    ui.separator();
                }
                if let Some(p) = f.practice_mut() {
                    p.switches(ui, cx);
                    ui.separator();
                }
                f.controls(ui, cx);
                if let Some(score) = f.practice().and_then(Practice::score) {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(score);
                    });
                }
            });
        });
    }

    /// Starts the timing calibration: the metronome clicks at [`crate::calibration::BPM`] from
    /// its first beat, the player plays a key on each click.
    fn start_calibration(&mut self, ctx: &egui::Context) {
        self.with_feature(ctx, |f, cx| {
            if let Some(p) = f.practice_mut() {
                p.stop(cx);
            }
        });
        let Some(m) = self.metronome().cloned() else { return };
        self.calibrating = Some((crate::calibration::Calibration::default(), m.bpm(), m.is_on()));
        self.calibration_note = None;
        m.set_on(false);
        m.set_bpm(crate::calibration::BPM);
        m.set_silent(false);
        m.set_on(true);
    }

    /// Ends the calibration (done or not): the metronome as it was before.
    fn end_calibration(&mut self) {
        if let Some((_, bpm, was_on)) = self.calibrating.take()
            && let Some(m) = self.metronome()
        {
            m.set_bpm(bpm);
            m.set_on(was_on);
        }
    }

    /// Measures the notes against the clicks heard; when there are enough, keeps the offset.
    fn calibrate(&mut self, presses: &[onezan_engine::Press], now: Instant, ctx: &egui::Context) {
        ctx.request_repaint();
        let Some(m) = self.metronome().cloned() else {
            self.end_calibration();
            return;
        };
        let bpm = f64::from(m.bpm());
        let Some((cal, ..)) = self.calibrating.as_mut() else {
            return;
        };
        if let Some(beat) = m.beat_now() {
            for p in presses {
                let ago = now.saturating_duration_since(p.at).as_secs_f64() * bpm / 60.0;
                cal.note(beat - ago, bpm);
            }
        }
        if !cal.done() {
            return;
        }
        match cal.outcome() {
            Some(crate::calibration::Outcome::Offset(ms)) => self.timing_offset_ms = ms,
            Some(crate::calibration::Outcome::Uneven(spread)) => {
                self.calibration_note = Some(tr!("calibration-uneven", ms = format!("{spread:.0}")));
            }
            None => {}
        }
        self.end_calibration();
    }
}

/// What the keyboard shows on each key: the scale shown, and over it the chord held.
struct KeyLooks<'a> {
    scale: &'a Shown,
    /// The held chord's fingering (empty when the keys make no chord, or nothing is agreed).
    chord: Vec<(u8, Hand, u8)>,
}

impl<'a> KeyLooks<'a> {
    fn new(scale: &'a Shown, held: &[u8]) -> Self {
        let chord = if matches!(chords::read(held), Some(Reading::Chord(_))) {
            chords::fingering(held)
        } else {
            Vec::new()
        };
        Self { scale, chord }
    }

    /// `key`, struck with `velocity` (`None`: up). A key with a chord finger shows the chord's
    /// fingers (outlined) in place of the scale's; every other key shows the scale's.
    fn look(&self, key: u8, velocity: Option<u8>) -> KeyLook {
        let mut fingers = self.chord.iter().filter(|&&(k, _, _)| k == key).peekable();
        let chord = fingers.peek().is_some();
        let (left, right) = if chord {
            fingers.fold((None, None), |(l, r), &(_, hand, finger)| match hand {
                Hand::Left => (Some(finger), r),
                Hand::Right => (l, Some(finger)),
            })
        } else {
            self.scale.fingers(key)
        };
        KeyLook {
            velocity,
            in_scale: self.scale.in_scale(key),
            left,
            right,
            chord,
        }
    }
}

/// How hard a key played with the mouse is struck: full velocity.
const MOUSE_VELOCITY: u8 = 127;

/// The sustain pedal pressed with the mouse: a click presses it, the next click releases it,
/// and so does releasing the keyboard's own pedal. The light shows one pedal state for both
/// ([`Keys::sustain`]); this only remembers that the mouse pressed it, so that a release on the
/// keyboard also releases what the mouse sent (on channel 0, like the mouse's notes).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct MousePedal {
    pressed: bool,
}

impl MousePedal {
    /// A click on the light, with the pedal as shown now: what to play.
    const fn click(&mut self, down: bool) -> MidiEvent {
        self.pressed = !down;
        pedal_event(!down)
    }

    /// The pedal as shown now; a release (from the keyboard, or the keyboard unplugged) while
    /// the mouse holds the pedal gives the release to play for the mouse's channel.
    fn follow(&mut self, down: bool) -> Option<MidiEvent> {
        (self.pressed && !down).then(|| {
            self.pressed = false;
            pedal_event(false)
        })
    }
}

const fn pedal_event(down: bool) -> MidiEvent {
    MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: if down { 127 } else { 0 },
    }
}

/// Starts the instrument, keyboard and audio with `opts`; the bar's MIDI state follows the
/// keyboard. Prints the startup report. The error as text when nothing could be started.
fn start_session(
    ctx: &egui::Context,
    opts: &Options,
    keys: &Arc<Keys>,
    midi: &Arc<Mutex<MidiState>>,
) -> Result<Session, String> {
    let (shared, repaint) = (Arc::clone(midi), ctx.clone());
    let on_midi = move |c: MidiChange| {
        println!("{:<10}{}", "MIDI in", crate::report::midi_change(&c));
        *shared.lock().unwrap_or_else(PoisonError::into_inner) = midi_state(&c);
        repaint.request_repaint();
    };
    match Session::start(opts, Vec::new(), Arc::clone(keys), on_midi) {
        Ok(s) => {
            crate::report::print_report(&s);
            *midi.lock().unwrap_or_else(PoisonError::into_inner) =
                s.first_midi.as_ref().map_or(MidiState::Waiting, midi_state);
            Ok(s)
        }
        Err(e) => {
            eprintln!("error: {e:#}");
            Err(format!("{e:#}"))
        }
    }
}

/// The rows of the instruments window: (id, text, hover). The built-in piano first, then the
/// plugins; one that crashed onezan is greyed out, and clicking it tries it again.
fn instrument_rows(scan: &crate::known_plugins::Scan) -> Vec<(String, RichText, String)> {
    let mut rows = Vec::new();
    if crate::piano::available() {
        rows.push((
            onezan_engine::BUILT_IN_PIANO.to_owned(),
            RichText::new(format!("{}   FreePats Upright Piano KW", tr!("piano-name"))),
            tr!("piano-built-in-hint"),
        ));
    }
    rows.extend(scan.plugins.iter().map(|p| {
        let text = format!("{}   {}", p.name, p.vendor);
        let path = p.bundle.display();
        match scan.crash(&p.bundle) {
            None => (p.class_id.clone(), RichText::new(text), path.to_string()),
            Some(during) => (
                p.class_id.clone(),
                RichText::new(tr!("instrument-crashed", name = text)).weak(),
                tr!(
                    "instrument-crashed-hint",
                    path = path.to_string(),
                    during = during.describe()
                ),
            ),
        }
    }));
    rows
}

/// Bundles that crashed onezan while they were scanned (not even their names are known), each
/// with a button that sets `retry` to it.
fn skipped_bundles(
    ui: &mut egui::Ui,
    crashed: &[(std::path::PathBuf, crate::known_plugins::Activity)],
    retry: &mut Option<std::path::PathBuf>,
) {
    let skipped: Vec<_> = crashed
        .iter()
        .filter(|(_, during)| *during == crate::known_plugins::Activity::Scanning)
        .collect();
    if skipped.is_empty() {
        return;
    }
    ui.separator();
    ui.label(RichText::new(tr!("instruments-skipped")).strong())
        .on_hover_text(tr!("instruments-skipped-hint"));
    for (bundle, _) in skipped {
        crate::widgets::row(ui, |ui| {
            let name = bundle.file_name().map_or_default(|n| n.to_string_lossy().into_owned());
            ui.label(RichText::new(name).weak())
                .on_hover_text(tr!("instruments-skipped-one", path = bundle.display().to_string()));
            if ui
                .small_button(tr!("instruments-try-again"))
                .on_hover_text(tr!("instruments-try-again-hint"))
                .clicked()
            {
                *retry = Some(bundle.clone());
            }
        });
    }
}

/// The instrument's own editor, to embed at the next frame; or why there is none.
fn make_editor(ctx: &egui::Context, session: &Session) -> (Option<Editor>, Option<String>) {
    let Some(plugin) = session.instrument().plugin() else {
        return (None, None);
    };
    let editor = {
        let _busy = crate::known_plugins::guard(plugin.bundle(), crate::known_plugins::Activity::OpeningEditor);
        plugin.editor()
    };
    match editor {
        Ok(e) => {
            let repaint = ctx.clone();
            e.set_waker(move || repaint.request_repaint());
            (Some(e), None)
        }
        Err(e) => (None, Some(e.to_string())),
    }
}

/// Gives a newly started built-in piano its volume (a plugin has its own).
fn apply_piano_volume(session: Option<&Session>, volume: f32) {
    if let Some(p) = session.and_then(|s| s.instrument().piano()) {
        p.set_volume(volume);
    }
}

/// Sets the metronome from saved settings; the tempo only when `tempo` (not given on the
/// command line). A sound that no longer exists keeps the default.
fn apply_metronome(m: &Metronome, s: &MetronomeSettings, tempo: bool) {
    if let Some(bpm) = s.bpm.filter(|_| tempo) {
        m.set_bpm(bpm);
    }
    if let Some(v) = s.volume {
        m.set_volume(v);
    }
    if let Some(c) = s
        .sound
        .as_deref()
        .and_then(|n| Click::ALL.into_iter().find(|c| c.name() == n))
    {
        m.set_click(c);
    }
}

/// The metronome's controls, right to left (the bar's right side is laid out that way): Tap,
/// the tempo, then the switch. Its sound and volume are in the options window.
///
/// In the notes view (`silent` given) the button switches the click on and off instead: playing
/// along keeps the metronome's time whether it is heard or not.
fn metronome_controls(ui: &mut egui::Ui, m: &Metronome, tap: &mut TapTempo) {
    if ui
        .button(tr!("metronome-tap"))
        .on_hover_text(tr!("metronome-tap-hint"))
        .clicked()
    {
        tap_tempo(ui.ctx(), m, tap);
    }
    let mut bpm = m.bpm();
    let r = ui
        .add(egui::DragValue::new(&mut bpm).range(MIN_BPM..=MAX_BPM).suffix(" BPM"))
        .on_hover_text(tr!("metronome-tempo-hint"));
    if r.changed() {
        m.set_bpm(bpm);
    }
    let on = m.is_on();
    let icon_id = egui::Id::new("metronome icon");
    let h = ui.text_style_height(&egui::TextStyle::Button);
    let icon = egui::Atom::custom(icon_id, egui::vec2(h * 1.4, h));
    let (layout, colour) = crate::widgets::switch(ui, on, icon);
    let r = layout.response.clone().on_hover_text(tr!("metronome-switch-hint"));
    if let Some(rect) = layout.rect(icon_id) {
        // As tall as the button: a line of text is too small for it.
        metronome_icon(ui.painter(), rect.expand(ui.spacing().button_padding.y), colour);
    }
    if r.clicked() {
        m.set_on(!on);
    }
}

/// One tap, now: sets the tempo once there are two taps in a row.
fn tap_tempo(ctx: &egui::Context, m: &Metronome, tap: &mut TapTempo) {
    if let Some(bpm) = tap.tap(ctx.input(|i| i.time)) {
        m.set_bpm(bpm);
    }
}

/// Tap tempo: the beats per minute of the last few taps.
#[derive(Debug, Default)]
struct TapTempo {
    /// The recent taps, in seconds, oldest first; at most [`TAP_COUNT`].
    taps: Vec<f64>,
}

/// How many taps the tempo is averaged over (the intervals between them: one fewer).
const TAP_COUNT: usize = 5;

/// A pause longer than this starts a new count. Above a beat at [`MIN_BPM`] (3 s).
const TAP_RESET: f64 = 3.2;

impl TapTempo {
    /// A tap at `time` (seconds, on any steady clock): the tempo from the taps so far, from the
    /// second tap of a count on. Clamped to [`MIN_BPM`]..=[`MAX_BPM`].
    fn tap(&mut self, time: f64) -> Option<u32> {
        if self
            .taps
            .last()
            .is_some_and(|&last| !(0.0..=TAP_RESET).contains(&(time - last)))
        {
            self.taps.clear();
        }
        if self.taps.len() == TAP_COUNT {
            self.taps.remove(0);
        }
        self.taps.push(time);
        let (first, last) = (*self.taps.first()?, *self.taps.last()?);
        let intervals = u32::try_from(self.taps.len().saturating_sub(1))
            .ok()
            .filter(|&n| n > 0)?;
        let beat = (last - first) / f64::from(intervals);
        let bpm = (60.0 / beat).round().clamp(f64::from(MIN_BPM), f64::from(MAX_BPM));
        // Clamped to a range u32 holds, so the conversion is exact.
        (MIN_BPM..=MAX_BPM).find(|&b| f64::from(b) >= bpm)
    }
}

/// The Options window's profiles: the one in use chosen, others added, renamed and deleted.
fn profile_section(ui: &mut egui::Ui, profiles: &Profiles, form: &mut ProfileForm) -> Option<ProfileAction> {
    let mut action = None;
    ui.label(RichText::new(tr!("profiles-about")).weak());
    ui.add_space(4.0);
    for p in &profiles.list {
        let current = p.id == profiles.current;
        if let Some((id, name)) = form.renaming.as_mut().filter(|(id, _)| *id == p.id) {
            let mut done = false;
            crate::widgets::row(ui, |ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(name)
                        .char_limit(crate::profiles::MAX_NAME)
                        .desired_width(160.0),
                );
                if std::mem::take(&mut form.focus_rename) {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(tr!("ok")).clicked() || enter {
                    action = Some(ProfileAction::Rename(id.clone(), name.clone()));
                }
                done = ui.button(tr!("cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
            if done {
                form.renaming = None;
            }
            continue;
        }
        if form.deleting.as_deref() == Some(p.id.as_str()) {
            ui.label(tr!("profiles-delete-confirm", name = p.name.clone()));
            crate::widgets::row(ui, |ui| {
                if ui.button(tr!("profiles-delete")).clicked() {
                    action = Some(ProfileAction::Delete(p.id.clone()));
                }
                if ui.button(tr!("cancel")).clicked() {
                    form.deleting = None;
                }
            });
            continue;
        }
        crate::widgets::row(ui, |ui| {
            if ui.radio(current, &p.name).clicked() && !current {
                action = Some(ProfileAction::Switch(p.id.clone()));
            }
            if ui.small_button(tr!("profiles-rename")).clicked() {
                form.renaming = Some((p.id.clone(), p.name.clone()));
                form.focus_rename = true;
                form.deleting = None;
            }
            if profiles.list.len() > 1 {
                let main = p.id == crate::profiles::MAIN;
                let why = if main {
                    tr!("profiles-first-stays")
                } else {
                    tr!("profiles-switch-first")
                };
                let r = ui.add_enabled(!main && !current, egui::Button::new(tr!("profiles-delete")).small());
                if r.clicked() {
                    form.deleting = Some(p.id.clone());
                    form.renaming = None;
                }
                r.on_disabled_hover_text(why);
            }
        });
    }
    ui.add_space(4.0);
    crate::widgets::row(ui, |ui| {
        let r = ui.add(
            egui::TextEdit::singleline(&mut form.new_name)
                .hint_text(tr!("profiles-name"))
                .char_limit(crate::profiles::MAX_NAME)
                .desired_width(160.0),
        );
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let add = ui.button(tr!("profiles-add")).on_hover_text(tr!("profiles-add-hint"));
        if add.clicked() || (enter && !form.new_name.trim().is_empty()) {
            action = Some(ProfileAction::Add(form.new_name.clone()));
        }
    });
    action
}

/// The bar's profile menu, when there is more than one: who is practising, and the others to
/// switch to.
fn profile_menu(ui: &mut egui::Ui, profiles: &Profiles) -> Option<ProfileAction> {
    let mut action = None;
    let r = ui
        .button(shorten(profiles.current_name()))
        .on_hover_text(tr!("profiles-menu-hint"));
    egui::Popup::menu(&r)
        .align(egui::RectAlign::BOTTOM_END)
        .align_alternatives(&[egui::RectAlign::BOTTOM_START])
        .show(|ui| {
            for p in &profiles.list {
                let current = p.id == profiles.current;
                if ui.radio(current, &p.name).clicked() && !current {
                    action = Some(ProfileAction::Switch(p.id.clone()));
                }
            }
        });
    action
}

/// The timing calibration as the Options window shows it.
struct CalibrationState<'a> {
    /// While it goes: the clicks measured so far.
    measured: Option<usize>,
    offset_ms: f64,
    note: Option<&'a str>,
}

enum CalibrationAction {
    Start,
    Stop,
    Reset,
}

/// The Options window's timing calibration: what is set, and the button to measure it.
fn calibration_section(
    ui: &mut egui::Ui,
    state: &CalibrationState<'_>,
    delay: Option<Duration>,
) -> Option<CalibrationAction> {
    use crate::calibration::{BPM, CLICKS, describe};
    let mut action = None;
    if let Some(n) = state.measured {
        ui.label(RichText::new(tr!("calibration-running", n = n, of = CLICKS)).strong());
        if ui.button(tr!("calibration-stop")).clicked() {
            action = Some(CalibrationAction::Stop);
        }
        return action;
    }
    ui.label(if state.offset_ms == 0.0 {
        tr!("calibration-not-done")
    } else {
        describe(state.offset_ms)
    });
    if let Some(note) = state.note {
        ui.label(RichText::new(note).color(crate::palette::of(ui.visuals().dark_mode).bad));
    }
    crate::widgets::row(ui, |ui| {
        if ui
            .button(tr!("calibration-calibrate"))
            .on_hover_text(tr!("calibration-hint", bpm = BPM, clicks = CLICKS))
            .clicked()
        {
            action = Some(CalibrationAction::Start);
        }
        if state.offset_ms != 0.0 && ui.button(tr!("calibration-reset")).clicked() {
            action = Some(CalibrationAction::Reset);
        }
    });
    ui.label(
        RichText::new(delay.map_or_else(
            || tr!("calibration-delay-unknown"),
            |d| tr!("calibration-delay", ms = d.as_millis()),
        ))
        .weak(),
    );
    action
}

/// A choice in the purple button's menu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// A feature, by its id.
    Feature(&'static str),
    /// The instrument's own window.
    Instrument,
}

/// The purple button's menu: the features as (id, name, hint), then the instrument's window;
/// `current` marked. A click sets `pick`.
fn feature_menu(
    ui: &mut egui::Ui,
    features: &[(&'static str, String, String)],
    current: Choice,
    pick: &mut Option<Choice>,
) {
    for (id, name, hint) in features {
        let id = *id;
        if ui
            .add(egui::Button::selectable(current == Choice::Feature(id), name.as_str()))
            .on_hover_text(hint.as_str())
            .clicked()
        {
            *pick = Some(Choice::Feature(id));
        }
    }
    ui.separator();
    if ui
        .add(egui::Button::selectable(
            current == Choice::Instrument,
            tr!("edit-instrument"),
        ))
        .on_hover_text(tr!("edit-instrument-hint"))
        .clicked()
    {
        *pick = Some(Choice::Instrument);
    }
}

/// The purple button: what onezan is for now (`notes_on`: something to learn, else the
/// instrument), with its icon and a ⏷ for the menu of the others.
fn mode_button(ui: &mut egui::Ui, notes_on: bool, label: &str) -> egui::Response {
    const ACCENT: Color32 = Color32::from_rgb(124, 58, 237);
    const ACCENT_HOVER: Color32 = Color32::from_rgb(139, 92, 246);
    let font = egui::FontId::proportional(14.0);
    let text = ui.painter().layout_no_wrap(format!("{label}  ⏷"), font, Color32::WHITE);
    let (icon, pad, h): (f32, f32, f32) = (15.0, 9.0, 24.0);
    let full_width = pad.mul_add(2.0, text.size().x + icon + 6.0);
    // In a narrow window the bar's left part gives way: then the icon only (the hover says what
    // it does), and nothing drawn past the room the left part has.
    let with_text = full_width <= ui.available_width();
    let width = if with_text { full_width } else { pad.mul_add(2.0, icon) };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::click());
    let fill = if r.hovered() { ACCENT_HOVER } else { ACCENT };
    let painter = &ui.painter().with_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
    painter.rect_filled(rect, 6.0, fill);
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(icon.mul_add(0.5, rect.left() + pad), rect.center().y),
        egui::vec2(icon, icon),
    );
    if notes_on {
        notes_icon(painter, icon_rect, Color32::WHITE);
    } else {
        sliders_icon(painter, icon_rect, Color32::WHITE);
    }
    if with_text {
        let at = egui::pos2(icon_rect.right() + 6.0, rect.center().y - text.size().y / 2.0);
        painter.galley(at, text, Color32::WHITE);
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Notes falling onto a line: three bars at different heights over a base line.
fn notes_icon(painter: &egui::Painter, rect: egui::Rect, colour: Color32) {
    let (w, h) = (rect.width(), rect.height());
    let bar = |x: f32, top: f32, bottom: f32| {
        egui::Rect::from_min_max(
            egui::pos2(w.mul_add(x, rect.left()), h.mul_add(top, rect.top())),
            egui::pos2(w.mul_add(x + 0.22, rect.left()), h.mul_add(bottom, rect.top())),
        )
    };
    for (x, top, bottom) in [(0.04, 0.3, 0.8), (0.39, 0.05, 0.45), (0.74, 0.0, 0.3)] {
        painter.rect_filled(bar(x, top, bottom), 1.5, colour);
    }
    painter.hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.6, colour));
}

/// An instrument's controls: three sliders with their knobs at different heights.
fn sliders_icon(painter: &egui::Painter, rect: egui::Rect, colour: Color32) {
    let (w, h) = (rect.width(), rect.height());
    for (x, knob) in [(0.15, 0.3), (0.5, 0.7), (0.85, 0.45)] {
        let x = w.mul_add(x, rect.left());
        painter.vline(x, rect.y_range(), egui::Stroke::new(1.4, colour));
        painter.circle_filled(egui::pos2(x, h.mul_add(knob, rect.top())), w * 0.13, colour);
    }
}

/// A stylised upright piano in `colour`: outlines, with faint fills, on no background.
fn upright_piano(painter: &egui::Painter, rect: egui::Rect, colour: Color32) {
    let at = |x: f32, y: f32| {
        egui::pos2(
            rect.width().mul_add(x, rect.left()),
            rect.height().mul_add(y, rect.top()),
        )
    };
    let area = |x0, y0, x1, y1| egui::Rect::from_min_max(at(x0, y0), at(x1, y1));
    let line = egui::Stroke::new(1.5, colour);
    let thin = egui::Stroke::new(1.0, colour.gamma_multiply(0.7));
    let face = colour.gamma_multiply(0.12);
    let shape = |r: egui::Rect, radius: f32, fill: Color32, stroke: egui::Stroke| {
        painter.rect(r, radius, fill, stroke, egui::StrokeKind::Middle);
    };
    // The lid, the upper case with its front panel, the lower case with its panel.
    shape(area(0.04, 0.0, 0.96, 0.05), 2.0, colour.gamma_multiply(0.3), line);
    shape(area(0.08, 0.05, 0.92, 0.52), 2.0, face, line);
    shape(area(0.17, 0.12, 0.83, 0.44), 3.0, Color32::TRANSPARENT, thin);
    shape(area(0.08, 0.7, 0.92, 0.94), 2.0, face, line);
    shape(area(0.17, 0.74, 0.83, 0.88), 3.0, Color32::TRANSPARENT, thin);
    // The keyboard between the cheeks: three octaves of white keys, black keys over them.
    shape(area(0.02, 0.52, 0.08, 0.7), 1.5, colour.gamma_multiply(0.3), line);
    shape(area(0.92, 0.52, 0.98, 0.7), 1.5, colour.gamma_multiply(0.3), line);
    let keys = area(0.08, 0.55, 0.92, 0.68);
    shape(area(0.08, 0.52, 0.92, 0.55), 0.0, colour.gamma_multiply(0.3), line);
    shape(keys, 0.0, Color32::TRANSPARENT, line);
    let whites = 21u8;
    let white_w = keys.width() / f32::from(whites);
    for i in 1..whites {
        let x = white_w.mul_add(f32::from(i), keys.left());
        painter.vline(x, keys.y_range(), thin);
    }
    for i in 1..whites {
        // A black key after C, D, F, G and A: on the line before white key `i`.
        if matches!(i % 7, 1 | 2 | 4 | 5 | 6) {
            let x = white_w.mul_add(f32::from(i), keys.left());
            let black = egui::Rect::from_min_max(
                egui::pos2(white_w.mul_add(-0.3, x), keys.top()),
                egui::pos2(white_w.mul_add(0.3, x), keys.height().mul_add(0.6, keys.top())),
            );
            painter.rect_filled(black, 0.5, colour);
        }
    }
    // Two pedals, and the feet.
    for x in [0.43, 0.52] {
        shape(area(x, 0.9, x + 0.05, 0.93), 1.0, colour, egui::Stroke::NONE);
    }
    for x in [0.06, 0.86] {
        shape(area(x, 0.94, x + 0.08, 1.0), 1.0, colour.gamma_multiply(0.3), line);
    }
}

/// A metronome drawn in `rect`: a tapering body with a pendulum leaning right and its weight.
fn metronome_icon(painter: &egui::Painter, rect: egui::Rect, colour: Color32) {
    let s = rect.height().min(rect.width()) * 0.72;
    let c = rect.center();
    let at = |x: f32, y: f32| egui::pos2(x.mul_add(s, c.x), y.mul_add(s, c.y));
    let stroke = egui::Stroke::new((s * 0.09).max(1.2), colour);
    // The body, wide at the bottom; its base slightly below the centre line.
    let body = vec![at(-0.34, 0.45), at(-0.14, -0.45), at(0.14, -0.45), at(0.34, 0.45)];
    painter.add(egui::Shape::closed_line(body, stroke));
    // The pendulum from its pivot near the base, leaning right, with the sliding weight.
    let pivot = at(0.0, 0.3);
    let tip = at(0.3, -0.5);
    painter.line_segment([pivot, tip], stroke);
    painter.circle_filled(pivot.lerp(tip, 0.55), s * 0.09, colour);
}

/// A volume slider from 0 to `max` (1.0 = 100 %), shown and typed as a percentage.
fn percent_slider(value: &mut f32, max: f32) -> egui::Slider<'_> {
    egui::Slider::new(value, 0.0..=max)
        .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
        .custom_parser(|t| t.trim_end_matches(['%', ' ']).parse::<f64>().ok().map(|v| v / 100.0))
}

/// The metronome's sound and volume. Changing either plays a sample click.
fn metronome_options(ui: &mut egui::Ui, m: &Metronome) {
    egui::Grid::new("metronome options")
        .num_columns(2)
        .spacing([16.0, 10.0])
        .show(ui, |ui| {
            crate::widgets::controls_line_up(ui);
            ui.label(tr!("volume"));
            let mut volume = m.volume();
            let r = ui.add(percent_slider(&mut volume, 1.0));
            if r.changed() {
                m.set_volume(volume);
            }
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                m.play_sample();
            }
            ui.end_row();

            ui.label(tr!("metronome-sound"));
            crate::widgets::row(ui, |ui| {
                let mut click = m.click();
                for c in Click::ALL {
                    let name = match c {
                        Click::Tick => tr!("click-tick"),
                        Click::Wood => tr!("click-wood"),
                        Click::Beep => tr!("click-beep"),
                    };
                    if ui.radio_value(&mut click, c, name).clicked() {
                        m.set_click(c);
                        m.play_sample();
                    }
                }
            });
            ui.end_row();
        });
}

/// The language and note naming `settings` choose (`None`: automatic).
fn language_of(settings: &Settings) -> (Option<Lang>, Option<Naming>) {
    (
        settings.language.as_deref().and_then(Lang::from_id),
        settings.note_names.as_deref().and_then(Naming::from_id),
    )
}

/// Shows the UI in `language` (automatic: the system's), naming notes `naming`'s way
/// (automatic: as that language's learners are taught).
fn apply_language(language: Option<Lang>, naming: Option<Naming>) {
    let lang = language.unwrap_or_else(i18n::system);
    i18n::set(lang);
    names::set(naming.unwrap_or_else(|| Naming::of(lang)));
}

/// Sight reading's part of the options.
fn reading_options(ui: &mut egui::Ui, falling_names: &mut bool) {
    ui.heading(tr!("options-reading"));
    crate::widgets::toggle(ui, falling_names, tr!("options-falling-names"))
        .on_hover_text(tr!("options-falling-names-hint"));
}

/// The language and note-naming menus. A change applies at once.
fn language_options(ui: &mut egui::Ui, language: &mut Option<Lang>, naming: &mut Option<Naming>) {
    let before = (*language, *naming);
    crate::widgets::row(ui, |ui| {
        let lang_name = |l: Option<Lang>| {
            l.map_or_else(
                || tr!("options-automatic", choice = i18n::system().own_name()),
                |l| l.own_name().to_owned(),
            )
        };
        egui::ComboBox::from_id_salt("language")
            .selected_text(lang_name(*language))
            .show_ui(ui, |ui| {
                ui.selectable_value(language, None, lang_name(None));
                for l in Lang::ALL {
                    ui.selectable_value(language, Some(l), l.own_name());
                }
            })
            .response
            .on_hover_text(tr!("options-language-hint"));
    });
    ui.add_space(4.0);
    crate::widgets::row(ui, |ui| {
        ui.label(tr!("options-note-names"));
        let lang = language.unwrap_or_else(i18n::system);
        let naming_name = |n: Option<Naming>| {
            n.map_or_else(
                || tr!("options-automatic", choice = Naming::of(lang).label()),
                Naming::label,
            )
        };
        egui::ComboBox::from_id_salt("note names")
            .selected_text(naming_name(*naming))
            .show_ui(ui, |ui| {
                ui.selectable_value(naming, None, naming_name(None));
                for n in Naming::ALL {
                    ui.selectable_value(naming, Some(n), n.label());
                }
            })
            .response
            .on_hover_text(tr!("options-note-names-hint"));
    });
    if (*language, *naming) != before {
        apply_language(*language, *naming);
    }
}

/// The theme saved as `name`: "light", or else dark (the default).
fn theme_from_name(name: Option<&str>) -> egui::ThemePreference {
    if name == Some("light") {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    }
}

/// The name a theme is saved under; `None` for the default, dark.
const fn theme_name(theme: egui::ThemePreference) -> Option<&'static str> {
    match theme {
        egui::ThemePreference::Light => Some("light"),
        egui::ThemePreference::Dark | egui::ThemePreference::System => None,
    }
}

/// Buttons that look like buttons: a fill lighter than the panel, a visible border, a brighter
/// hover and a darker press.
fn style_buttons(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        let dark = style.visuals.dark_mode;
        if !dark {
            crate::palette::paper_widgets(&mut style.visuals);
        }
        let w = &mut style.visuals.widgets;
        let gray = Color32::from_gray;
        let rgb = Color32::from_rgb;
        let (fill, edge, hover_fill, hover_edge, press_fill) = if dark {
            (gray(64), gray(112), gray(80), gray(150), gray(46))
        } else {
            (
                rgb(228, 221, 207),
                rgb(160, 150, 135),
                rgb(238, 232, 221),
                rgb(122, 112, 99),
                rgb(214, 205, 189),
            )
        };
        w.inactive.weak_bg_fill = fill;
        w.inactive.bg_stroke = egui::Stroke::new(1.0, edge);
        w.hovered.weak_bg_fill = hover_fill;
        w.hovered.bg_stroke = egui::Stroke::new(1.0, hover_edge);
        w.active.weak_bg_fill = press_fill;
        w.active.bg_stroke = egui::Stroke::new(1.0, hover_edge);
        for v in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            v.corner_radius = egui::CornerRadius::same(4);
        }
    });
}

/// How many characters of a device or plugin name the bar shows.
const NAME_CHARS: usize = 24;

/// `name` cut to [`NAME_CHARS`], with "…" when it was longer (the full name is in the hover
/// report).
fn shorten(name: &str) -> String {
    if name.chars().count() <= NAME_CHARS {
        return name.to_string();
    }
    let mut s: String = name.chars().take(NAME_CHARS.saturating_sub(1)).collect();
    s.push('…');
    s
}

/// The bar's "Pedal ●" item, lit in `colour`; it can be clicked. Returns whether it was.
fn pedal_item(ui: &mut egui::Ui, colour: Color32) -> bool {
    let r = ui
        .horizontal(|ui| {
            ui.label(RichText::new(tr!("pedal")).weak());
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.0, colour);
        })
        .response;
    let clicked = ui
        .interact(r.rect, ui.id().with("pedal"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr!("pedal-hint"))
        .clicked();
    ui.separator();
    clicked
}

/// One item of the bar that opens a menu: "Label ● value" with the value as a button, the
/// report's reasons on hover. Returns the button's response, for the menu.
fn menu_item(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    dot: Option<Color32>,
    why: Option<&Section>,
) -> egui::Response {
    ui.label(RichText::new(label).weak());
    if let Some(c) = dot {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 4.0, c);
    }
    let text = if value.is_empty() { "…" } else { value };
    let r = ui.button(format!("{text} ⏷"));
    let r = match why {
        Some(s) => r.on_hover_text(tr!("menu-choose-about", about = explain(s))),
        None => r.on_hover_text(tr!("menu-choose")),
    };
    ui.separator();
    r
}

/// The highest a menu of the bar gets before it scrolls: it opens over the keyboard, below the
/// plugin's editor (which would cover it).
const MENU_HEIGHT: f32 = 170.0;

/// The MIDI menu: automatic, or one of `ports`.
fn midi_menu(
    ui: &mut egui::Ui,
    ports: &[String],
    connected: Option<&str>,
    chosen: Option<&str>,
    pick: &mut Option<Pick>,
) {
    if ui.selectable_label(chosen.is_none(), tr!("midi-automatic")).clicked() {
        *pick = Some(Pick::Midi(None));
    }
    ui.separator();
    if ports.is_empty() {
        ui.label(RichText::new(tr!("midi-none")).weak());
    }
    egui::ScrollArea::vertical().max_height(MENU_HEIGHT).show(ui, |ui| {
        for p in ports {
            if ui.selectable_label(connected == Some(p.as_str()), p).clicked() {
                *pick = Some(Pick::Midi(Some(port_name(p).to_owned())));
            }
        }
    });
}

/// The audio menu: automatic, or one of `outputs`, grouped by audio system.
fn output_menu(ui: &mut egui::Ui, outputs: &[Output], session: &Session, note: Option<&str>, pick: &mut Option<Pick>) {
    if let Some(n) = note {
        ui.label(RichText::new(n).color(crate::palette::of(ui.visuals().dark_mode).bad));
        ui.separator();
    }
    let chosen = session.chosen_output();
    if ui.selectable_label(chosen.is_none(), tr!("audio-automatic")).clicked() {
        *pick = Some(Pick::Output(None));
    }
    ui.separator();
    // Under the automatic choice too: it shows what was picked.
    let in_use = session.output();
    egui::ScrollArea::vertical().max_height(MENU_HEIGHT).show(ui, |ui| {
        let mut backend = "";
        for o in outputs {
            if o.backend != backend {
                backend = &o.backend;
                ui.label(RichText::new(backend).weak());
            }
            if ui.selectable_label(in_use.as_ref() == Some(o), &o.device).clicked() {
                *pick = Some(Pick::Output(Some(o.clone())));
            }
        }
    });
}

/// The MIDI timing menu, each mode with what it does.
fn timing_menu(ui: &mut egui::Ui, now: Option<MidiTiming>, pick: &mut Option<Pick>) {
    for t in MidiTiming::ALL {
        let what = match t {
            MidiTiming::Auto => tr!("timing-auto"),
            MidiTiming::Exact => tr!("timing-exact"),
            MidiTiming::Immediate => tr!("timing-immediate"),
        };
        if ui.selectable_label(now == Some(t), what).clicked() {
            *pick = Some(Pick::Timing(t));
        }
    }
}

/// The report section as hover text: what is used and why, and the alternatives.
fn explain(s: &Section) -> String {
    let lines = s.considered.iter().map(|c| match c.verdict {
        Verdict::Used => format!("✔ {}\n    {}", c.name, c.why),
        Verdict::NotUsed => tr!("explain-not-used", name = c.name.clone(), why = c.why.clone()),
        Verdict::Unavailable => tr!("explain-unavailable", name = c.name.clone(), why = c.why.clone()),
    });
    let mut text: Vec<String> = lines.collect();
    if text.is_empty() {
        text.push(tr!("explain-nothing"));
    }
    if !s.hint.is_empty() {
        text.push(s.hint.to_string());
    }
    text.join("\n")
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Space starts and stops the feature's run (see `space`), unless a text field has the
        // keyboard.
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) && !ctx.egui_wants_keyboard_input() {
            self.space(ctx);
            ctx.request_repaint();
        }
        // T taps the tempo, likewise.
        if ctx.input(|i| i.key_pressed(egui::Key::T))
            && !ctx.egui_wants_keyboard_input()
            && let Some(m) = self.session.as_ref().map(Session::metronome)
        {
            tap_tempo(ctx, m, &mut self.tap);
            ctx.request_repaint();
        }
        if !self.fitted {
            self.fit_window(ctx);
        }
        self.follow_tips();
        self.keep_settings(ctx);
        self.keep_awake(ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            // The editor goes while its window is still there.
            drop(self.embedded.borrow_mut().take());
        }
        if let Some(e) = self.embedded.borrow_mut().as_mut()
            && e.follow_requests()
        {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.open.options {
            self.options_window(ui.ctx());
        }
        if self.open.instruments {
            self.instruments_window(ui.ctx());
        }
        self.with_feature(ui.ctx(), |f, cx| f.windows(cx));
        self.record_scale();
        self.follow_pedal();
        self.take_file(ui.ctx());
        self.tick(ui.ctx());
        if let Some(e) = self.embedded.borrow_mut().as_mut() {
            e.set_hidden(!self.editing);
        }
        // Bottom panels stack upwards: the keyboard at the very bottom, the chord line, the bar.
        egui::Panel::bottom("keyboard")
            .exact_size(200.0)
            .show(ui, |ui| self.keyboard(ui));
        if !self.editing {
            // The notes fall onto the keys, so the bar and the chord line go to the top. With
            // the editor hidden, the bar's menus can open over the notes.
            egui::Panel::top("bar").exact_size(40.0).show(ui, |ui| self.bar(ui));
            egui::Panel::top("chord")
                .exact_size(36.0)
                .show(ui, |ui| self.chord_line(ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.feature_view(ui));
            return;
        }
        egui::Panel::bottom("chord")
            .exact_size(36.0)
            .show(ui, |ui| self.chord_line(ui));
        egui::Panel::bottom("bar").exact_size(40.0).show(ui, |ui| self.bar(ui));
        let fill = ui.visuals().panel_fill;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(fill))
            .show(ui, |ui| self.instrument(ui, frame));
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let settings = self.settings();
        self.store.save(&settings);
        // The editor is removed before its window and its plugin go.
        drop(self.embedded.borrow_mut().take());
        drop(self.editor.take());
        if let Some(s) = self.session.take() {
            s.save_sound();
            s.stop();
        }
        // Writes the last notes.
        drop(self.recorder.take());
    }
}

/// The window's native id, for the editor's parent: the X11 window on Linux, the `HWND` on Windows.
fn window_id(frame: &eframe::Frame) -> Result<u64, String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = frame.window_handle().map_err(|e| format!("no window handle: {e}"))?;
    match handle.as_raw() {
        #[allow(clippy::useless_conversion, reason = "c_ulong is u32 on 32-bit systems")]
        RawWindowHandle::Xlib(h) => Ok(u64::from(h.window)),
        RawWindowHandle::Xcb(h) => Ok(u64::from(h.window.get())),
        RawWindowHandle::Win32(h) => u64::try_from(h.hwnd.get()).map_err(|_| "bad window handle".into()),
        _ => Err("the window is not an X11 or Win32 window".into()),
    }
}

/// A window coordinate in pixels as an integer. There is no `as`-free float-to-int conversion.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "clamped to a range i32 holds; the fraction is meant to go"
)]
const fn to_i32(v: f32) -> i32 {
    v.clamp(-1.0e9, 1.0e9) as i32
}

fn to_u32(v: f32) -> u32 {
    u32::try_from(to_i32(v)).unwrap_or(0)
}

fn to_u16(n: u32) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feature_shown_comes_back() {
        let s = |feature: Option<&str>, learn: Option<&str>, free_play: bool, song: bool| Settings {
            feature: feature.map(str::to_owned),
            learn: learn.map(str::to_owned),
            free_play,
            song: song.then(|| PathBuf::from("/a.mid")),
            ..Settings::default()
        };
        assert_eq!(feature_from(&s(Some("reading"), Some("song"), true, true)), "reading");
        // Settings from before sections: free play, else what was learned; the song when one
        // was open; else scales.
        assert_eq!(feature_from(&s(None, Some("song"), true, false)), "free");
        assert_eq!(feature_from(&s(None, Some("reading"), false, true)), "reading");
        assert_eq!(feature_from(&s(None, None, false, true)), "song");
        assert_eq!(feature_from(&s(None, None, false, false)), "scales");
        // Each one is a feature.
        let ids: Vec<&str> = crate::features::all().iter().map(|f| f.id()).collect();
        for id in ["song", "scales", "reading", "free"] {
            assert!(ids.contains(&id), "{id}");
        }
    }

    #[test]
    fn switching_features_keeps_each_as_it_was() {
        let mut f = Features::new(&Settings::default(), "scales");
        assert_eq!(f.active.id(), "scales");
        if let Some(t) = f.active.tempo() {
            *t = 150;
        }
        assert!(f.swap("song"));
        assert_eq!(f.active.id(), "song");
        assert!(!f.swap("nothing"));
        assert!(f.swap("scales"));
        assert_eq!(f.active.tempo().map(|t| *t), Some(150));
        let order: Vec<&str> = f.listed().map(Feature::id).collect();
        assert_eq!(order, ["song", "scales", "reading", "free"], "the menu's order stays");
    }

    #[test]
    fn a_window_bigger_than_the_screen_is_made_to_fit() {
        let v = egui::vec2;
        let frame = v(16.0, 39.0);
        // The default size on a 1024 × 768 screen: smaller, leaving room for the task bar.
        let fitted = fit_on_screen(egui::Vec2::from(DEFAULT_SIZE), frame, v(1024.0, 768.0));
        assert_eq!(
            fitted,
            v(1024.0 - 16.0 - SCREEN_MARGIN[0], 768.0 - 39.0 - SCREEN_MARGIN[1])
        );
        // It fits on a big screen: unchanged.
        assert_eq!(
            fit_on_screen(egui::Vec2::from(DEFAULT_SIZE), frame, v(1920.0, 1080.0)),
            egui::Vec2::from(DEFAULT_SIZE)
        );
        // A tiny screen: never below the smallest size.
        assert_eq!(
            fit_on_screen(egui::Vec2::from(DEFAULT_SIZE), frame, v(600.0, 400.0)),
            egui::Vec2::from(MIN_SIZE)
        );
    }

    #[test]
    fn a_window_that_cannot_open_is_explained() {
        let gl = cannot_start("egui_glow: OpenGL: egui_glow requires opengl 2.0+.");
        assert!(gl.contains("requires opengl 2.0+"), "{gl}");
        assert!(gl.contains("graphics card's driver"), "{gl}");
        // Other reasons are given as they are, without the driver advice.
        let other = cannot_start("cannot open the window: no display");
        assert!(other.contains("no display") && !other.contains("driver"), "{other}");
    }

    #[test]
    fn tap_tempo_averages_the_last_taps_and_starts_over_after_a_pause() {
        let mut t = TapTempo::default();
        assert_eq!(t.tap(10.0), None, "one tap is no tempo yet");
        assert_eq!(t.tap(10.5), Some(120));
        assert_eq!(t.tap(11.0), Some(120));
        // Uneven taps: the average beat, (11.7 - 10.0) / 3 = 0.567 s.
        assert_eq!(t.tap(11.7), Some(106));
        assert_eq!(t.tap(12.1), Some(114), "(12.1 - 10.0) / 4 = 0.525 s");
        // Only the last TAP_COUNT taps count: the oldest drop out.
        assert_eq!(t.tap(12.5), Some(120), "(12.5 - 10.5) / 4 = 0.5 s");
        assert_eq!(t.tap(12.9), Some(126), "(12.9 - 11.0) / 4 = 0.475 s");
        assert_eq!(t.tap(13.3), Some(150), "(13.3 - 11.7) / 4 = 0.4 s");
        // A long pause: a new count, so no tempo from the first tap after it.
        assert_eq!(t.tap(20.0), None);
        assert_eq!(t.tap(21.0), Some(60));
        // Clamped to the metronome's range.
        let mut fast = TapTempo::default();
        fast.tap(0.0);
        assert_eq!(fast.tap(0.05), Some(MAX_BPM));
        let mut slow = TapTempo::default();
        slow.tap(0.0);
        assert_eq!(slow.tap(3.1), Some(MIN_BPM), "19.4 BPM");
    }

    #[test]
    fn the_mouse_pedal_toggles_and_lets_go_with_the_real_pedal() {
        let mut p = MousePedal::default();
        let value = |e| match e {
            MidiEvent::ControlChange {
                channel: 0,
                controller: 64,
                value,
            } => value,
            other => panic!("not a pedal event: {other:?}"),
        };
        // Click: down. Click again: up.
        assert_eq!(value(p.click(false)), 127);
        assert_eq!(p.follow(true), None, "held while the light is on");
        assert_eq!(value(p.click(true)), 0);
        assert_eq!(p.follow(false), None, "nothing more to release");
        // Down by mouse, then the real pedal goes up: released for the mouse's channel too.
        p.click(false);
        assert_eq!(p.follow(false).map(value), Some(0));
        assert_eq!(p.follow(false), None, "released once");
        // The real pedal down: a click releases it.
        assert_eq!(value(p.click(true)), 0);
        assert_eq!(p.follow(false), None);
    }

    fn c_major() -> Shown {
        Preview::from_name("C major")
            .unwrap()
            .shown(onezan_music::fingering::Exercise::default())
    }

    #[test]
    fn keys_show_the_scale_when_no_chord_is_held() {
        let scale = c_major();
        let looks = KeyLooks::new(&scale, &[]);
        let c = looks.look(60, None);
        assert!(c.in_scale && !c.chord);
        assert_eq!((c.left, c.right), scale.fingers(60));
        assert_ne!((c.left, c.right), (None, None), "C4 has a finger in C major");
        let c_sharp = looks.look(61, None);
        assert!(!c_sharp.in_scale && (c_sharp.left, c_sharp.right) == (None, None));
    }

    #[test]
    fn a_held_chord_shows_its_fingering_on_its_keys_only() {
        let scale = c_major();
        let looks = KeyLooks::new(&scale, &[60, 64, 67]);
        // C E G in root position: both hands are agreed.
        for (key, left, right) in [(60, 5, 1), (64, 3, 3), (67, 1, 5)] {
            let l = looks.look(key, Some(100));
            assert!(l.chord, "key {key}");
            assert_eq!((l.left, l.right), (Some(left), Some(right)), "key {key}");
        }
        // D, not held: the scale's fingers, filled.
        let d = looks.look(62, None);
        assert!(!d.chord);
        assert_eq!((d.left, d.right), scale.fingers(62));
    }

    #[test]
    fn a_chord_agreed_for_one_hand_hides_the_scales_other_hand_on_its_keys() {
        let scale = c_major();
        assert!(scale.fingers(72).1.is_some(), "C5 has a right-hand finger in the scale");
        // G C E, second inversion: only the left hand's 5 2 1 is agreed.
        let looks = KeyLooks::new(&scale, &[67, 72, 76]);
        let c5 = looks.look(72, Some(100));
        assert!(c5.chord);
        assert_eq!((c5.left, c5.right), (Some(2), None));
    }

    #[test]
    fn held_keys_that_make_no_chord_keep_the_scale() {
        let scale = c_major();
        let looks = KeyLooks::new(&scale, &[60, 62]);
        let c = looks.look(60, Some(90));
        assert!(!c.chord);
        assert_eq!((c.left, c.right), scale.fingers(60));
        assert_eq!(c.velocity, Some(90));
    }

    #[test]
    fn long_names_are_cut_with_an_ellipsis() {
        assert_eq!(shorten("Surge XT"), "Surge XT");
        let exact = "x".repeat(NAME_CHARS);
        assert_eq!(shorten(&exact), exact);
        let long = shorten("Midi Through:Midi Through Port-0 14:0");
        assert_eq!(long.chars().count(), NAME_CHARS);
        assert!(long.ends_with('…'));
        // Characters, not bytes: no panic in the middle of a multi-byte one.
        assert_eq!(shorten(&"ö".repeat(30)).chars().count(), NAME_CHARS);
    }
}
