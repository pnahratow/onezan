//! The window: the instrument at the top, a status bar, the keyboard at the bottom.
//!
//! The top shows the plugin's own editor ([`crate::embed`]). It is a native window over ours,
//! so nothing of ours can be drawn over it: the bar's menus and tooltips open downwards, over
//! the keyboard. On Linux that needs X11, so the
//! window runs on X11 (XWayland under a Wayland desktop).

use crate::chords::{self, Chord, Reading};
use crate::embed::{Embedded, PixelRect};
use crate::fingering::Hand;
use crate::fingering::{Exercise, Hands, Preview, Scale, Shown};
use crate::fit::Fit;
use crate::keyboard::{self, KeyLook};
use crate::progress::{Practice, Recorder};
use crate::session::{Options, Remembered, Section, Session, port_name};
use crate::settings::{MetronomeSettings, Settings, Store};
use crate::tips::{self, Tip};
use crate::waterfall::{self, Run, Song};
use anyhow::{Result, anyhow, bail};
use egui::{Color32, RichText};
use onezan_engine::metronome::{MAX_BPM, MIN_BPM};
use onezan_engine::{Click, Keys, Metronome, MidiChange, MidiTiming, Output, Verdict};
use onezan_vst3_host::PluginInfo;
use onezan_vst3_host::{Editor, MidiEvent};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
            .set_title("onezan cannot start")
            .set_description(cannot_start(&format!("{e:#}")))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
    result
}

/// The message for a window that cannot be opened because of `reason`.
fn cannot_start(reason: &str) -> String {
    let mut text = format!("onezan could not open its window.\n\n{reason}");
    if reason.to_lowercase().contains("opengl") {
        text.push_str(
            "\n\nonezan draws its window with OpenGL 2.0 or newer, which comes with the graphics \
             card's driver. Without a proper driver (often so in a virtual machine) there is none. \
             Installing the driver for the graphics card should help.",
        );
    }
    text
}

fn open(mut opts: Options) -> Result<()> {
    let (store, settings) = Store::open();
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
            let mut app = App::new(&cc.egui_ctx, &opts, shared, store, settings);
            // The trainer comes back as it was left (its history read now).
            if app.notes.learn == Learn::Reading {
                app.set_reading(true);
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
#[derive(Default)]
struct OpenWindows {
    options: bool,
    scales: bool,
    instruments: bool,
    reading: ReadingWindow,
    fit: Fits,
}

/// How each window sizes itself to its content.
#[derive(Default)]
struct Fits {
    options: Fit,
    scales: Fit,
    instruments: Fit,
    reading: Fit,
}

/// The sight-reading progress window: open or not, and the days read, as last read, and when.
#[derive(Default)]
struct ReadingWindow {
    open: bool,
    days: Vec<crate::reading::Day>,
    read: Option<Instant>,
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
    preview: Preview,
    /// The last chord played, shown dimmed once the keys are up.
    last_chord: Option<Chord>,
    /// Which of the windows of their own are open.
    open: OpenWindows,
    /// The installed instruments, scanned when that window first opens (and on "Rescan").
    instruments: Option<crate::known_plugins::Scan>,
    /// The starred instruments (class ids, in the order starred); listed first in that window.
    favorite_instruments: Vec<String>,
    /// The starred scales (by name, in the order starred); listed first in the scales window.
    favorite_scales: Vec<String>,
    /// Why the last switch of instrument did not work.
    instrument_note: Option<String>,
    /// Why the last audio output chosen did not work.
    audio_note: Option<String>,
    menus: MenuLists,
    /// What the app was started with; a switch of instrument starts again from it.
    opts: Options,
    scale_order: ScaleOrder,
    /// Records the notes played (`None`: no practice history this run).
    recorder: Option<Recorder>,
    /// The scale the recorder was last told about.
    recorded_scale: Option<String>,
    progress_path: Option<PathBuf>,
    /// Practice per scale, as last read for the scales window, and when.
    practice: HashMap<String, Practice>,
    practice_read: Option<Instant>,
    /// Its size at the last frame: a desktop that resizes it gets it repainted.
    options_size: Option<egui::Rect>,
    store: Store,
    /// The settings as read at the start: what cannot be read back now (the metronome without
    /// audio, the keyboard while unplugged) keeps its saved value.
    saved: Settings,
    /// The main window's inner size at the last frame, in points.
    window_size: Option<[f32; 2]>,
    /// When the settings first differed from the saved ones.
    changed_at: Option<Instant>,
    notes: Notes,
    /// The built-in piano's volume (1.0: its own level), kept while another instrument plays.
    piano_volume: f32,
    /// Dark (the default) or light.
    theme: egui::ThemePreference,
    /// The tips done (see `tips`), kept in the settings.
    tips_done: Vec<String>,
    /// The keyboard's keys held at the last frame, to count the notes played.
    held_before: Vec<u8>,
    /// Notes played on the keyboard with a scale shown, for the scale's tip.
    scale_notes: u32,
    /// How the scale is practised (hands, octaves): what falls and what the keys show.
    exercise: Exercise,
    /// The scale and the exercise's hands and octaves at the last frame: a change starts the
    /// tempo ladder again (`None` before the first frame).
    last_mode: Option<(Preview, Hands, u8)>,
    /// The fastest clean tempo per scale in that exercise, read with `practice`.
    clean: CleanTempos,
    /// How late the player's notes arrive after the click heard (ms), from the timing
    /// calibration: taken off every note when judging.
    timing_offset_ms: f64,
    /// The timing calibration while it goes, with the metronome's tempo and on/off before it.
    calibrating: Option<(crate::calibration::Calibration, u32, bool)>,
    /// What the last calibration said, when it did not give an offset.
    calibration_note: Option<String>,
}

/// The falling notes, shown in place of the instrument's window.
#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "independent switches")]
struct Notes {
    /// Shown (the bar's Notes button).
    on: bool,
    /// The keyboard held the scale's I chord at the last frame (playing it starts a run).
    tonic_held: bool,
    /// The notes wait at the keys until played; otherwise they keep the metronome's time.
    wait: bool,
    /// The song opened, and its file; `None`: the scale shown falls.
    song: Option<(Song, PathBuf)>,
    /// Why the last song did not open.
    song_note: Option<String>,
    run: Option<Run>,
    /// The run switched the metronome on, so it switches it off at its end.
    started_metronome: bool,
    /// The keys held at the last frame, to see which were pressed since.
    was_held: Vec<u8>,
    /// The window's clock at the last frame, seconds.
    last_time: Option<f64>,
    /// Where the keyboard was drawn, and its keys: the notes fall onto them.
    keyboard: Option<(egui::Rect, RangeInclusive<u8>)>,
    /// The answer of a file dialog open on a thread of its own.
    picking: Option<mpsc::Receiver<Option<PathBuf>>>,
    /// The app plays the falling notes through the instrument (for fun: normally you hear only
    /// what you play).
    play: bool,
    /// The notes the app is playing now, as (key, velocity).
    sounding: Vec<(u8, u8)>,
    /// The run's beat at the last frame, to find the notes it passed since.
    last_beat: Option<f64>,
    /// Playing along without hearing the metronome (it keeps the time, silently).
    silent: bool,
    /// The song is shown on the staff, not as falling notes.
    staff: bool,
    /// The sight-reading trainer, while it is on (it takes the place of the scale or song).
    reading: Option<Box<crate::reading::Session>>,
    /// What is being learned (the purple button); `on` says whether it is shown.
    learn: Learn,
    /// The song put aside while learning something else, back when a song is learned again.
    parked: Option<(Song, PathBuf)>,
    /// Free play: what is played is written down (rising notes, or quarters on the staff),
    /// nothing judged or counted as practice.
    free: bool,
    /// Free play's notes so far.
    take: crate::free_play::Take,
}

/// What onezan is being used to learn: the notes view's three uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Learn {
    /// A MIDI file, falling or on the staff.
    Song,
    /// The chosen scale's exercise.
    #[default]
    Scales,
    /// The sight-reading trainer.
    Reading,
}

impl Learn {
    const fn name(self) -> &'static str {
        match self {
            Self::Song => "Learn a song",
            Self::Scales => "Learn scales",
            Self::Reading => "Learn sight reading",
        }
    }

    /// Its name in the settings.
    const fn id(self) -> &'static str {
        match self {
            Self::Song => "song",
            Self::Scales => "scales",
            Self::Reading => "reading",
        }
    }

    /// From the settings: the saved choice; missing (older settings), the song when one was
    /// open, else scales.
    fn from_setting(id: Option<&str>, song: bool) -> Self {
        match id {
            Some("song") => Self::Song,
            Some("reading") => Self::Reading,
            None if song => Self::Song,
            _ => Self::Scales,
        }
    }
}

/// The purple button's choices: the app's main features.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Feature {
    Learn(Learn),
    FreePlay,
    Instrument,
}

impl Feature {
    const ALL: [Self; 5] = [
        Self::Learn(Learn::Song),
        Self::Learn(Learn::Scales),
        Self::Learn(Learn::Reading),
        Self::FreePlay,
        Self::Instrument,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Learn(l) => l.name(),
            Self::FreePlay => "Free play",
            Self::Instrument => "Edit instrument",
        }
    }

    const fn hint(self) -> &'static str {
        match self {
            Self::Learn(Learn::Song) => "A MIDI file falls onto the keys (or shows on the staff), to play along",
            Self::Learn(Learn::Scales) => {
                "The chosen scale with its fingering: hands, octaves, a tempo ladder, a score at the end"
            }
            Self::Learn(Learn::Reading) => {
                "Read music from the staff: onezan picks what to read next and brings in new notes as \
                 the ones so far become secure"
            }
            Self::FreePlay => {
                "Just play: the notes rise from the keys, or are written on the staff, as you play. \
                 Nothing is judged or counted as practice (what you were learning waits where it was)"
            }
            Self::Instrument => "The instrument's own window, to change its sound (a song playing goes on)",
        }
    }
}

impl Notes {
    /// The song shows on the staff: chosen, or sight reading (read from the staff, always).
    const fn on_staff(&self) -> bool {
        self.staff || self.reading.is_some()
    }
}

/// The notes view as it was left: its switches, what was learned, and the song (put aside
/// when something else was learned).
fn notes_from(settings: &Settings) -> Notes {
    let learn = Learn::from_setting(settings.learn.as_deref(), settings.song.is_some());
    let free = settings.free_play;
    let mut notes = Notes {
        on: settings.notes_view || free,
        wait: settings.wait,
        play: settings.play_notes,
        silent: settings.notes_silent,
        staff: settings.staff,
        learn,
        free,
        ..Notes::default()
    };
    if let Some(path) = &settings.song {
        match read_song(path) {
            Ok(song) if learn == Learn::Song => notes.song = Some((song, path.clone())),
            Ok(song) => notes.parked = Some((song, path.clone())),
            Err(e) => notes.song_note = Some(e),
        }
    }
    notes
}

/// A window of the app: its title, the app's id (the X11 class, which desktops match to
/// `onezan.desktop`) and the icon. The icon is 128 px: a 256 px one does not fit in one X11
/// request, and the window would have none.
fn window(title: &str) -> egui::ViewportBuilder {
    static ICON: OnceLock<Option<Arc<egui::IconData>>> = OnceLock::new();
    let icon = ICON.get_or_init(|| {
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon/onezan-128.png"))
            .map_err(|e| log::warn!("the window icon does not load: {e}"))
            .ok()
            .map(Arc::new)
    });
    let builder = egui::ViewportBuilder::default().with_title(title).with_app_id("onezan");
    match icon {
        Some(icon) => builder.with_icon(Arc::clone(icon)),
        None => builder,
    }
}

fn midi_state(c: &MidiChange) -> MidiState {
    match c {
        MidiChange::Connected(p) => MidiState::Connected(p.clone()),
        MidiChange::Disconnected(_) => MidiState::Waiting,
        MidiChange::Failed { port, error } => MidiState::Failed(format!("cannot open {port}: {error}")),
    }
}

impl App {
    fn new(ctx: &egui::Context, opts: &Options, embedded: Shared, store: Store, settings: Settings) -> Self {
        style_buttons(ctx);
        let theme = theme_from_name(settings.theme.as_deref());
        ctx.set_theme(theme);
        crate::staff::install(ctx);
        let keys = Arc::new(Keys::default());
        let progress_path = crate::progress::default_path();
        let recorder = progress_path.as_deref().and_then(Recorder::start);
        if let Some(r) = &recorder {
            keys.set_note_listener(r.note_sink());
        }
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
        let piano_volume = settings
            .piano_volume
            .filter(|v| v.is_finite())
            .map_or(1.0, |v| v.clamp(0.0, onezan_engine::MAX_PIANO_VOLUME));
        apply_piano_volume(session.as_ref(), piano_volume);
        let notes = notes_from(&settings);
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
            // A first start shows C major, so the fingering is there from the start.
            preview: settings
                .scale
                .as_deref()
                .map_or_else(|| Preview::from_name("C major"), Preview::from_name)
                .unwrap_or_default(),
            last_chord: None,
            open: OpenWindows::default(),
            instruments: None,
            favorite_instruments: settings.favorite_instruments.clone(),
            favorite_scales: settings.favorite_scales.clone(),
            instrument_note: None,
            audio_note: None,
            menus: MenuLists::default(),
            opts: opts.clone(),
            scale_order: ScaleOrder::Learning,
            recorder,
            recorded_scale: None,
            progress_path,
            practice: HashMap::new(),
            practice_read: None,
            options_size: None,
            store,
            window_size: settings.window,
            tips_done: settings.tips_done.clone(),
            exercise: Exercise {
                hands: settings
                    .exercise_hands
                    .as_deref()
                    .and_then(Hands::from_name)
                    .unwrap_or_default(),
                octaves: settings.exercise_octaves.unwrap_or_else(|| Exercise::default().octaves),
                per_beat: settings.exercise_per_beat.unwrap_or(1).clamp(1, 4),
            },
            clean: HashMap::new(),
            last_mode: None,
            timing_offset_ms: settings.timing_offset_ms.unwrap_or(0.0),
            calibrating: None,
            calibration_note: None,
            saved: settings,
            changed_at: None,
            notes,
            piano_volume,
            theme,
            held_before: Vec::new(),
            scale_notes: 0,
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
            scale: Some(self.preview.name()),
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
            favorite_scales: self.favorite_scales.clone(),
            notes_view: self.notes.on,
            wait: self.notes.wait,
            play_notes: self.notes.play,
            notes_silent: self.notes.silent,
            staff: self.notes.staff,
            learn: Some(self.notes.learn.id().to_owned()),
            free_play: self.notes.free,
            theme: theme_name(self.theme).map(str::to_owned),
            piano_volume: Some(self.piano_volume).filter(|v| (v - 1.0).abs() > f32::EPSILON),
            song: self
                .notes
                .song
                .as_ref()
                .or(self.notes.parked.as_ref())
                .map(|(_, p)| p.clone()),
            tips_done: self.tips_done.clone(),
            exercise_hands: (self.exercise.hands != Hands::default()).then(|| self.exercise.hands.name().to_owned()),
            exercise_octaves: (self.exercise.octaves != Exercise::default().octaves).then_some(self.exercise.octaves),
            exercise_per_beat: (self.exercise.per_beat != 1).then_some(self.exercise.per_beat),
            timing_offset_ms: (self.timing_offset_ms != 0.0).then_some(self.timing_offset_ms),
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
        let (notes_label, running) = (self.mode_label(), self.running());
        let (session, midi, keys, preview) = (self.session.as_ref(), &self.midi, &self.keys, self.preview);
        let lists = &mut self.menus;
        let (mut pick, mut pedal_clicked) = (None, false);
        let (options, scales, instruments) = (
            &mut self.open.options,
            &mut self.open.scales,
            &mut self.open.instruments,
        );
        let metronome = session.map(|s| Arc::clone(s.metronome()));
        let tap = &mut self.tap;
        let notes_view = self.notes.on;
        // With a song open, the metronome button switches the click (the song needs the
        // metronome's time); without one it starts and stops the metronome as ever.
        let has_song = self.notes.song.is_some();
        let (learn, free, mut feature) = (self.notes.learn, self.notes.free, None);
        let silent = &mut self.notes.silent;
        // The left part gives way (truncated) when the window is narrow; the picker stays whole.
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| {
                ui.label(RichText::new("onezan").strong().size(18.0));
                ui.separator();
                let section = |label| session.and_then(|s| s.section(label));
                let short = |label| section(label).map_or("none", |s: &Section| s.short.as_str());
                let r = toggle(ui, instruments, format!("Instrument: {}", shorten(short("plugin"))));
                if let Some(s) = section("plugin") {
                    r.on_hover_text(format!("Click to choose another.\n\n{}", explain(s)));
                }
                ui.separator();

                let midi = midi.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let (text, dot) = match &midi {
                    MidiState::Connected(p) => (p.clone(), pal.good),
                    MidiState::Waiting => ("plug in a keyboard".to_string(), Color32::GRAY),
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
                // What onezan is for now, chosen from its main features.
                let current = match (notes_view, free) {
                    (_, true) => Feature::FreePlay,
                    (true, false) => Feature::Learn(learn),
                    (false, false) => Feature::Instrument,
                };
                let r = mode_button(ui, notes_view, &notes_label).on_hover_text(
                    "What onezan is for now: learn a song, scales or sight reading, play freely, or edit the sound",
                );
                egui::Popup::menu(&r)
                    .align(egui::RectAlign::BOTTOM_START)
                    .show(|ui| feature_menu(ui, current, &mut feature));
                ui.separator();
            },
            |ui| {
                toggle(ui, options, "Options")
                    .on_hover_text("Audio output, MIDI timing and the click's sound, in a window of its own");
                ui.separator();
                toggle(ui, scales, format!("Scale: {}", preview.name()))
                    .on_hover_text("Choose the scale whose fingering the keyboard shows, in a window of its own");
                if let Some(m) = &metronome {
                    ui.separator();
                    metronome_controls(
                        ui,
                        m,
                        tap,
                        (has_song && (notes_view || running)).then_some(&mut *silent),
                    );
                }
            },
        );
        if let Some(p) = pick {
            self.apply(p);
        }
        if let Some(f) = feature {
            self.set_feature(f);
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
                    let name = o
                        .as_ref()
                        .map_or_else(|| "the automatic choice".to_owned(), Output::label);
                    format!("{name} did not work ({e:#}); playing through the automatic choice")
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
        let mut pick = None;
        let calibration_state = CalibrationState {
            measured: self.calibrating.as_ref().map(|(c, ..)| c.offsets_ms.len()),
            offset_ms: self.timing_offset_ms,
            note: self.calibration_note.as_deref(),
        };
        let calibration_action = &mut None;
        let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("options"), builder, |ui, _| {
            let now = ui.ctx().input(|i| i.viewport().inner_rect);
            if now != *size {
                // Tiling desktops resize new windows at once; seen once without a repaint.
                *size = now;
                ui.ctx().request_repaint();
            }
            egui::CentralPanel::default().show(ui, |ui| {
                fit.show(ui, |ui| {
                    ui.heading("Metronome");
                    ui.add_space(6.0);
                    match &metronome {
                        Some(m) => metronome_options(ui, m),
                        None => {
                            ui.label("No audio: nothing to set.");
                        }
                    }
                    let Some(s) = session else { return };
                    let in_use = |label| {
                        s.section(label)
                            .map_or_else(String::new, |sec: &Section| sec.short.clone())
                    };
                    ui.add_space(12.0);
                    ui.heading("Audio output");
                    ui.label(RichText::new(format!("In use: {}", in_use("audio out"))).weak())
                        .on_hover_text(s.section("audio out").map_or_else(String::new, explain));
                    ui.add_space(4.0);
                    // Listed when the window opens (it takes a moment), again after it is reopened.
                    let outputs = lists.outputs.get_or_insert_with(onezan_engine::audio_outputs);
                    output_menu(ui, outputs, s, audio_note, &mut pick);
                    ui.add_space(12.0);
                    ui.heading("MIDI timing");
                    ui.label(RichText::new(format!("In use: {}", in_use("timing"))).weak())
                        .on_hover_text(s.section("timing").map_or_else(String::new, explain));
                    ui.add_space(4.0);
                    timing_menu(ui, s.timing(), &mut pick);
                    ui.add_space(12.0);
                    ui.heading("Timing calibration");
                    *calibration_action = calibration_section(ui, &calibration_state, s.output_delay());
                    ui.add_space(12.0);
                    ui.heading("Appearance");
                    ui.horizontal(|ui| {
                        for (choice, label) in [
                            (egui::ThemePreference::Dark, "Dark"),
                            (egui::ThemePreference::Light, "Light"),
                        ] {
                            if ui.radio_value(theme, choice, label).clicked() {
                                ui.ctx().set_theme(choice);
                            }
                        }
                    });
                });
            });
            ui.ctx().input(|i| i.viewport().close_requested())
        });
        if let Some(p) = pick {
            self.apply(p);
        }
        match calibration_action.take() {
            Some(CalibrationAction::Start) => self.start_calibration(),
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
        opts.plugin = Some(class_id.to_owned());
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
                self.instrument_note = Some(format!("Could not switch: {e}"));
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
        self.error = session.is_none().then(|| "no instrument could be started".to_owned());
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
                ui.horizontal(|ui| {
                    if ui
                        .button("Rescan")
                        .on_hover_text("Look for instruments again, after installing one")
                        .clicked()
                    {
                        rescan = true;
                    }
                    ui.label(RichText::new(format!("{} installed", list.len())).weak());
                });
                ui.separator();
                if list.is_empty() {
                    let dirs = onezan_vst3_host::default_search_paths();
                    let dirs: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
                    ui.label(format!("No VST3 instruments found in:\n{}", dirs.join("\n")));
                    ui.separator();
                }
                // Starred ones in a group above.
                let rows = instrument_rows(scan);
                let (starred, rest): (Vec<_>, Vec<_>) = rows.iter().partition(|(id, ..)| favorites.contains(id));
                let mut row = |ui: &mut egui::Ui, (id, text, hover): &(String, RichText, String)| {
                    ui.horizontal(|ui| {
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
                        ui.label(RichText::new("Favorites").strong());
                        for r in &starred {
                            row(ui, r);
                        }
                        ui.separator();
                        ui.label(RichText::new("All instruments").strong());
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

    /// The scales, in a window of their own: pick one, see the time spent on each, in the
    /// learning order or by name; starred ones first.
    fn scales_window(&mut self, ctx: &egui::Context) {
        // The practice figures are read again every few seconds while the window is open.
        if self.practice_read.is_none_or(|t| t.elapsed() >= PRACTICE_REFRESH)
            && let Some(path) = &self.progress_path
        {
            self.practice = crate::progress::practice(path);
            self.clean = crate::progress::clean_tempos(path, &self.exercise.id());
            self.practice_read = Some(Instant::now());
        }
        ctx.request_repaint_after(PRACTICE_REFRESH);
        let fit = &mut self.open.fit.scales;
        let builder = fit.sized(window("onezan scales"), [640.0, 640.0]);
        let (preview, order, practice) = (&mut self.preview, &mut self.scale_order, &self.practice);
        let (clean, exercise) = (&self.clean, self.exercise);
        let favorites = &mut self.favorite_scales;
        let history = self.recorder.is_some();
        let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("scales"), builder, |ui, _| {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Order");
                    for o in ScaleOrder::ALL {
                        if ui.add(egui::Button::new(o.name()).selected(*order == o)).clicked() {
                            *order = o;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(*preview != Preview::Off, egui::Button::new("No scale"))
                        .clicked()
                    {
                        *preview = Preview::Off;
                    }
                    if !history {
                        ui.label(RichText::new("Practice history is off (see the log)").weak());
                    }
                });
                ui.separator();
                fit.show(ui, |ui| {
                    scale_list(ui, preview, *order, (practice, clean, exercise), favorites);
                });
            });
            ui.ctx().input(|i| i.viewport().close_requested())
        });
        if close {
            self.open.scales = false;
            self.open.fit.scales.closed();
            self.practice_read = None;
        }
    }

    /// The sight-reading progress, in a window of its own: where the player is, why, and what
    /// comes next; the days read.
    fn reading_window(&mut self, ctx: &egui::Context) {
        let win = &mut self.open.reading;
        if win.read.is_none_or(|t| t.elapsed() >= PRACTICE_REFRESH)
            && let Some(path) = &self.progress_path
        {
            win.days = crate::progress::reading_days(path);
            win.read = Some(Instant::now());
        }
        ctx.request_repaint_after(PRACTICE_REFRESH);
        let now = crate::progress::now_ms();
        let report = self.notes.reading.as_ref().map(|r| r.trainer.report(now));
        let days = &self.open.reading.days;
        let history = self.recorder.is_some();
        let fit = &mut self.open.fit.reading;
        let builder = fit.sized(window("onezan sight reading"), [700.0, 720.0]);
        let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("reading"), builder, |ui, _| {
            egui::CentralPanel::default().show(ui, |ui| {
                if !history {
                    ui.label(RichText::new("Practice history is off (see the log): nothing is kept").weak());
                }
                fit.show(ui, |ui| match &report {
                    Some(r) => crate::reading_view::show(ui, r, days, now),
                    None => {
                        ui.label("Switch on Sight reading (below the bar) to see where you are.");
                    }
                });
            });
            ui.ctx().input(|i| i.viewport().close_requested())
        });
        if close {
            self.open.reading.open = false;
            self.open.reading.read = None;
            self.open.fit.reading.closed();
        }
    }

    /// Tells the recorder when the scale changes.
    fn record_scale(&mut self) {
        // Free play counts for no scale.
        let now = (self.preview != Preview::Off && !self.notes.free).then(|| self.preview.name());
        if now != self.recorded_scale {
            if let Some(r) = &self.recorder {
                r.set_scale(now.clone());
            }
            self.recorded_scale = now;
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
                ui.label(RichText::new(format!("{name}\n\nIts own window cannot be shown here: {why}")).weak());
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
            ui.label(RichText::new(crate::piano::NAME).size(18.0).color(grey));
            ui.label(RichText::new("FreePats \"Upright Piano KW\", a Kawai upright piano (public domain)").weak());
            if fallback {
                ui.label(
                    RichText::new(
                        "No VST3 instrument could be loaded. Install one and choose it under Instrument for \
                         other sounds: a free one to start with is Surge XT.",
                    )
                    .weak(),
                );
            }
            ui.add_space(16.0);
            // A row of its own, centred under the text (a slider alone keeps to the left).
            let row = egui::Rect::from_center_size(
                egui::pos2(ui.max_rect().center().x, ui.cursor().top() + 12.0),
                egui::vec2(280.0, 24.0),
            );
            ui.spacing_mut().slider_width = 170.0;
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
        // The fingering shown widens it too, but only while it is shown; so does a song falling.
        let song = self.notes.song.as_ref().filter(|_| self.notes.on).map(|(s, _)| s);
        // Reading: the keys give nothing away.
        let preview = if self.notes.reading.is_some() && self.notes.on {
            Preview::Off
        } else {
            self.preview
        };
        let shown = preview.shown(self.exercise);
        let mut range = shown.keys().fold(self.range.clone(), |r, key| keyboard::widen(&r, key));
        for n in song.map_or(&[][..], |s| s.notes.as_slice()) {
            range = keyboard::widen(&range, n.key);
        }
        self.notes.keyboard = Some((ui.available_rect_before_wrap(), range.clone()));
        let (keys, mouse, sounding) = (&self.keys, self.mouse_key, &self.notes.sounding);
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

    /// The keys held now: on the MIDI keyboard, and with the mouse.
    /// A scale exercise changed (another scale, other hands or octaves, no song open): the
    /// metronome goes back to the tempo ladder's start, one note to a click. Not at the first
    /// frame: the tempo saved last time stays.
    fn follow_mode(&mut self) {
        let mode = (self.preview, self.exercise.hands, self.exercise.octaves());
        let before = self.last_mode.replace(mode);
        if before.is_none_or(|b| b == mode) || self.notes.learn != Learn::Scales || self.preview == Preview::Off {
            return;
        }
        self.stop_run();
        self.exercise.per_beat = crate::ladder::START.per_beat;
        if let Some(m) = self.metronome() {
            m.set_bpm(crate::ladder::START.bpm);
        }
    }

    /// Marks the tips done that were (see `tips`): notes played on the keyboard with a scale
    /// shown, the metronome started, the falling notes opened.
    fn follow_tips(&mut self) {
        let done = |t: Tip| self.tips_done.iter().any(|d| d == t.id());
        if !done(Tip::Scale) && self.preview != Preview::Off {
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
        if self.notes.on {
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
            scale: self.preview != Preview::Off,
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
            let text = t.text(&self.preview.name());
            ui.horizontal_centered(|ui| ui.label(text));
            return;
        }
        ui.horizontal_centered(|ui| match (&reading, &self.last_chord) {
            (Some(Reading::Chord(c)), _) => {
                ui.label(RichText::new(&c.symbol).strong().size(22.0));
                ui.label(RichText::new(&c.name).size(15.0));
                ui.label(RichText::new(&c.notes).weak().size(15.0));
            }
            (Some(Reading::Notes { notes, interval }), _) => {
                ui.label(RichText::new(notes).size(15.0));
                if let Some(i) = interval {
                    ui.label(RichText::new(*i).weak().size(15.0));
                }
            }
            (None, Some(c)) => {
                ui.label(RichText::new(&c.symbol).weak().size(22.0));
                ui.label(RichText::new(&c.name).weak().size(15.0));
                ui.label(RichText::new(&c.notes).weak().size(15.0));
            }
            (None, None) => {
                ui.label(RichText::new("Play a chord to see its name and fingering").weak());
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

impl App {
    fn metronome(&self) -> Option<&Arc<Metronome>> {
        self.session.as_ref().map(Session::metronome)
    }

    /// The metronome's tempo (100 without audio).
    fn bpm(&self) -> f64 {
        self.metronome().map_or(100.0, |m| f64::from(m.bpm()))
    }

    /// The run while it goes (not yet played through).
    fn live_run(&self) -> Option<&Run> {
        self.notes.run.as_ref().filter(|r| !r.finished())
    }

    fn running(&self) -> bool {
        self.live_run().is_some()
    }

    /// Whether the keyboard holds the I chord of the scale that falls (none with a song open).
    fn tonic_chord_held(&self) -> bool {
        let Preview::Scale(s) = self.preview else { return false };
        if self.notes.song.is_some() {
            return false;
        }
        let held: Vec<u8> = (0..=127u8).filter(|&k| self.keys.held(k)).collect();
        s.is_tonic_chord(&held)
    }

    /// Whether the metronome keeps the time unheard: a song open, played along with, and its
    /// click switched off (the metronome button). Everywhere else it clicks as ever.
    fn metronome_silent(&self) -> bool {
        self.notes.silent && self.notes.song.is_some() && self.live_run().is_some_and(|r| !r.wait)
    }

    /// The song that falls: the one opened, else the scale shown.
    fn falling_song(&self) -> Option<Cow<'_, Song>> {
        if let Some(r) = &self.notes.reading {
            return Some(Cow::Owned(r.song()));
        }
        match (&self.notes.song, self.preview) {
            (Some((song, _)), _) => Some(Cow::Borrowed(song)),
            (None, _) if self.notes.learn == Learn::Song => None,
            (None, Preview::Scale(s)) => Some(Cow::Owned(Song::scale(s, self.exercise))),
            (None, Preview::Off) => None,
        }
    }

    /// The name of the song that falls, without building a scale's notes.
    fn falling_name(&self) -> Option<Cow<'_, str>> {
        if self.notes.reading.is_some() {
            return Some(Cow::Borrowed(crate::reading::NAME));
        }
        match (&self.notes.song, self.preview) {
            (Some((song, _)), _) => Some(Cow::Borrowed(song.name.as_str())),
            (None, _) if self.notes.learn == Learn::Song => None,
            (None, Preview::Scale(s)) => Some(Cow::Owned(waterfall::exercise_name(s, self.exercise))),
            (None, Preview::Off) => None,
        }
    }

    /// Starts playing the song through, or stops.
    fn toggle_run(&mut self) {
        let was = self.running();
        self.stop_run();
        if was {
            return;
        }
        let wait = self.notes.wait;
        if let Some(r) = self.notes.reading.as_mut() {
            self.notes.run = Some(r.run(wait, crate::progress::now_ms()));
        } else {
            let Some(song) = self.falling_song().map(Cow::into_owned) else {
                return;
            };
            self.notes.run = Some(Run::new(song, wait));
        }
        if !wait && let Some(m) = self.metronome().cloned() {
            self.notes.started_metronome = !m.is_on();
            // Before it starts, or its first click would sound.
            m.set_silent(self.metronome_silent());
            m.set_on(true);
        }
    }

    fn stop_run(&mut self) {
        self.end_metronome();
        self.release_notes();
        self.notes.run = None;
    }

    /// Plays the notes the run passed since the last frame (when the app plays them): the ones
    /// ending first, so a repeated key sounds again.
    fn play_notes(&mut self) {
        let beat = self.live_run().map(Run::beat);
        let last = std::mem::replace(&mut self.notes.last_beat, beat);
        let (Some(run), Some(now), Some(from), true) = (&self.notes.run, beat, last, self.notes.play) else {
            return;
        };
        let (starts, ends) = run.song.between(from, now);
        let Some(s) = self.session.as_mut() else { return };
        for key in ends {
            if let Some(i) = self.notes.sounding.iter().position(|&(k, _)| k == key) {
                self.notes.sounding.swap_remove(i);
                s.play(note_off(key));
            }
        }
        for (key, velocity) in starts {
            self.notes.sounding.push((key, velocity));
            s.play(note_on(key, velocity));
        }
    }

    /// Stops every note the app is playing.
    fn release_notes(&mut self) {
        self.notes.last_beat = None;
        let sounding = std::mem::take(&mut self.notes.sounding);
        if let Some(s) = self.session.as_mut() {
            for (key, _) in sounding {
                s.play(note_off(key));
            }
        }
    }

    /// Switches the metronome off if the run switched it on.
    fn end_metronome(&mut self) {
        if std::mem::take(&mut self.notes.started_metronome)
            && let Some(m) = self.metronome()
        {
            m.set_on(false);
        }
    }

    /// Opens a song dropped on the window, or chosen in the file dialog.
    fn take_song(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        let picked = self.notes.picking.as_ref().and_then(|rx| rx.try_recv().ok());
        if picked.is_some() {
            self.notes.picking = None;
        }
        if let Some(path) = dropped.or_else(|| picked.flatten()) {
            self.open_song(path);
        }
    }

    /// Reads the song at `path`, shows it falling, and takes its tempo.
    fn open_song(&mut self, path: PathBuf) {
        match read_song(&path) {
            Ok(song) => {
                self.set_feature(Feature::Learn(Learn::Song));
                if let (Some(bpm), Some(m)) = (song.bpm, self.metronome()) {
                    m.set_bpm(bpm);
                }
                self.stop_run();
                self.notes.song = Some((song, path));
                self.notes.song_note = None;
            }
            Err(e) => self.notes.song_note = Some(e),
        }
    }

    /// Asks for a song in the system's file dialog, on a thread of its own so the window keeps
    /// drawing; [`Self::take_song`] receives the answer.
    fn pick_song(&mut self, ctx: &egui::Context) {
        if self.notes.picking.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let started = std::thread::Builder::new().name("song dialog".into()).spawn(move || {
            let path = rfd::FileDialog::new()
                .set_title("Open a song")
                .add_filter("MIDI files", &["mid", "midi", "kar"])
                .pick_file();
            let _ = tx.send(path);
            ctx.request_repaint();
        });
        match started {
            Ok(_) => self.notes.picking = Some(rx),
            Err(e) => self.notes.song_note = Some(format!("no file dialog: {e}")),
        }
    }

    /// The key the mouse pressed since the last frame (the keyboard's come with their time:
    /// [`onezan_engine::Keys::take_presses`]).
    fn newly_pressed_by_mouse(&mut self) -> Vec<u8> {
        let held: Vec<u8> = self.mouse_key.into_iter().collect();
        let pressed = held
            .iter()
            .copied()
            .filter(|k| !self.notes.was_held.contains(k))
            .collect();
        self.notes.was_held = held;
        pressed
    }

    /// The mode button's text: where it leads, and the score while a song goes on behind the
    /// plugin's window.
    fn mode_label(&self) -> String {
        let learn = self.notes.learn.name();
        match self.live_run() {
            Some(r) if !self.notes.on => {
                let (hit, all) = r.score();
                format!("Edit instrument · {learn} ▶ {hit}/{all}")
            }
            _ if self.notes.free => Feature::FreePlay.name().to_owned(),
            _ if self.notes.on => learn.to_owned(),
            _ => Feature::Instrument.name().to_owned(),
        }
    }

    /// Switches to `feature`: the instrument's window (what was learned goes on), free play (the
    /// notes view writing down what is played, the run stopped, nothing judged), or something
    /// to learn. Moving between songs, scales and reading stops the run; a song is put aside,
    /// not closed, and comes back when songs are learned again.
    fn set_feature(&mut self, feature: Feature) {
        let was_free = self.notes.free;
        self.notes.free = feature == Feature::FreePlay;
        let learn = match feature {
            Feature::Learn(l) => l,
            Feature::FreePlay => {
                if !was_free {
                    // The trainer stops while free play goes on, and starts again after.
                    if self.notes.reading.is_some() {
                        self.set_reading(false);
                    }
                    self.stop_run();
                    self.notes.take = crate::free_play::Take::default();
                }
                self.notes.on = true;
                return;
            }
            Feature::Instrument => self.notes.learn,
        };
        self.notes.on = feature != Feature::Instrument;
        if learn == self.notes.learn {
            if was_free && learn == Learn::Reading {
                self.set_reading(true);
            }
            return;
        }
        self.stop_run();
        match self.notes.learn {
            Learn::Song => self.notes.parked = self.notes.song.take(),
            Learn::Reading => self.set_reading(false),
            Learn::Scales => {}
        }
        match learn {
            Learn::Song => {
                self.notes.song = self.notes.parked.take();
                let bpm = self.notes.song.as_ref().and_then(|(s, _)| s.bpm);
                if let (Some(bpm), Some(m)) = (bpm, self.metronome()) {
                    m.set_bpm(bpm);
                }
            }
            Learn::Reading => self.set_reading(true),
            Learn::Scales => {}
        }
        self.notes.learn = learn;
    }

    /// Moves the run on, every frame and whichever view is shown: the song keeps going (and
    /// playing, and judging the keys) while the plugin's window is shown to change its sound.
    fn tick_run(&mut self, ctx: &egui::Context) {
        let time = ctx.input(|i| i.time);
        let dt = self.notes.last_time.map_or(0.0, |t| (time - t).clamp(0.0, 0.25));
        self.notes.last_time = Some(time);
        let metronome = self.metronome().cloned();
        let bpm = self.bpm();
        // The keyboard's keys with when they arrived (to the millisecond), the mouse's now.
        let now = Instant::now();
        let struck = self.keys.take_presses();
        if self.calibrating.is_some() {
            self.calibrate(&struck, now, ctx);
            return;
        }
        // How long ago each note was played, less the calibrated delay of its arrival.
        let offset = self.timing_offset_ms / 1000.0;
        let mut pressed: Vec<(u8, Option<u8>, f64)> = struck
            .into_iter()
            .map(|p| {
                let ago = (now.saturating_duration_since(p.at).as_secs_f64() + offset) * bpm / 60.0;
                (p.key, Some(p.velocity), ago)
            })
            .collect();
        pressed.extend(self.newly_pressed_by_mouse().into_iter().map(|k| (k, None, 0.0)));
        if self.notes.free {
            let (take, keys, mouse) = (&mut self.notes.take, &self.keys, self.mouse_key);
            take.advance(time, bpm);
            for (key, _, ago) in pressed {
                take.press(key, ago, bpm);
            }
            take.release_up(|k| keys.held(k) || mouse == Some(k));
            ctx.request_repaint();
            return;
        }

        // A run of another song (the scale or song changed) stops.
        let stale = self
            .notes
            .run
            .as_ref()
            .is_some_and(|r| Some(r.song.name.as_str()) != self.falling_name().as_deref());
        if stale {
            self.stop_run();
        }
        // The scale's I chord, newly played, starts a run as Space does (not during one).
        let tonic = self.tonic_chord_held();
        let by_chord =
            tonic && !self.notes.tonic_held && self.notes.on && !self.running() && self.notes.reading.is_none();
        // Sight reading, waiting: always ready, the next phrase waits for its first note.
        if self.notes.on && self.notes.wait && self.notes.reading.is_some() && self.notes.run.is_none() {
            self.toggle_run();
        }
        self.notes.tonic_held = tonic;
        if by_chord {
            self.toggle_run();
            // The chord itself is not judged.
            pressed.clear();
        }
        let mut stopped = false;
        let ahead = self.notes.on_staff();
        if let Some(run) = self.notes.run.as_mut().filter(|r| !r.finished()) {
            run.ahead = ahead;
            let beat = metronome.as_ref().and_then(|m| m.beat_now());
            // Play along: the metronome switched off stops the run.
            stopped = !run.wait && metronome.as_ref().is_some_and(|m| !m.is_on());
            run.look(time);
            run.advance(beat, dt * bpm / 60.0, bpm);
            for (key, velocity, ago) in pressed {
                run.press(key, velocity, ago, bpm, time);
            }
            if let Some(reading) = self.notes.reading.as_mut() {
                let attempts = reading.step(run, crate::progress::now_ms());
                stopped |= reading.idle;
                if !attempts.is_empty()
                    && let Some(r) = &self.recorder
                {
                    r.record_reading(attempts);
                }
            }
            ctx.request_repaint();
        }
        if stopped {
            self.stop_run();
        }
        self.play_notes();
        if self.notes.run.as_ref().is_some_and(Run::finished) {
            self.end_metronome();
            self.release_notes();
            self.judge_run();
        }
        if let Some(m) = self.metronome() {
            m.set_silent(self.metronome_silent());
        }
    }

    /// Starts the timing calibration: the metronome clicks at [`crate::calibration::BPM`] from
    /// its first beat, the player plays a key on each click.
    fn start_calibration(&mut self) {
        self.stop_run();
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
                self.calibration_note = Some(format!(
                    "The notes were too uneven to measure (±{spread:.0} ms): try again, as steadily as you can"
                ));
            }
            None => {}
        }
        self.end_calibration();
    }

    /// Once a run is played through: a scale exercise played along with the metronome is
    /// recorded, and a clean one moves the metronome up the ladder (see `ladder`).
    fn judge_run(&mut self) {
        if self.notes.reading.is_some() {
            return;
        }
        let bpm = self.metronome().map(|m| m.bpm());
        let scale = match (&self.notes.song, self.preview) {
            (None, Preview::Scale(s)) => Some(s),
            _ => None,
        };
        let exercise = self.exercise;
        let Some(run) = self.notes.run.as_mut().filter(|r| r.verdict.is_none()) else {
            return;
        };
        let (Some(scale), Some(bpm), false) = (scale, bpm, run.wait) else {
            run.verdict = Some(String::new());
            return;
        };
        let e = run.evenness();
        let clean = crate::ladder::clean(&e);
        let speed = crate::ladder::Speed {
            bpm,
            per_beat: exercise.per_beat,
        };
        let next = crate::ladder::after(&e, speed);
        run.verdict = Some(crate::ladder::verdict(clean, speed, next));
        if let Some(r) = &self.recorder {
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
            // The scales window shows it at its next look.
            self.practice_read = None;
        }
        if let Some(m) = self.metronome() {
            m.set_bpm(next.bpm);
        }
        // Past the fastest click, more notes to a click. The finished run takes the new name,
        // or it would be taken for a stale one and its results would go.
        self.exercise.per_beat = next.per_beat;
        let name = waterfall::exercise_name(scale, self.exercise);
        if let Some(run) = self.notes.run.as_mut() {
            run.song.name = name;
        }
    }

    /// The top in the notes view: the controls, and the notes falling onto the keys.
    fn falling_notes(&mut self, ui: &mut egui::Ui) {
        let time = ui.input(|i| i.time);
        let bpm = self.bpm();
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 4))
            .fill(ui.visuals().panel_fill)
            .show(ui, |ui| self.notes_controls(ui));

        // What is in sight: a controls row wider than the window widens the space below it.
        let area = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        ui.allocate_rect(area, egui::Sense::hover());
        let painter = ui.painter_at(area);
        let spans = self
            .notes
            .keyboard
            .as_ref()
            .map_or_else(Vec::new, |(r, range)| keyboard::key_spans(*r, range.clone()));
        if self.notes.free {
            self.free_view(&painter, area, &spans, bpm, time);
            return;
        }
        let run = self.notes.run.as_ref();
        let pal = crate::palette::of_painter(&painter);
        let Some(song) = run.map(|r| Cow::Borrowed(&r.song)).or_else(|| self.falling_song()) else {
            painter.rect_filled(area, 0.0, pal.paper);
            painter.text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                "Open a song: a MIDI file, or drop one here",
                egui::FontId::proportional(18.0),
                pal.weak,
            );
            return;
        };
        let beat = run.map_or(-waterfall::COUNT_IN, Run::beat);
        let staff = self.notes.on_staff();
        if staff {
            self.draw_page(&painter, area, &song, run, beat);
        } else {
            waterfall::draw(&painter, area, &spans, &song, run, beat, bpm, time, false);
        }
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
        // A scale starts with Space or by playing its I chord.
        let start = match (&self.notes.song, self.preview) {
            _ if self.notes.reading.is_some() => "Space".to_owned(),
            (None, Preview::Scale(s)) => format!("Space or a {} chord", s.tonic_chord_name()),
            _ => "Space".to_owned(),
        };
        match run {
            None => big(
                if self.notes.reading.as_ref().is_some_and(|r| r.idle) {
                    format!("Stopped: a line went by unplayed. {start}: start again, with the metronome")
                } else if self.notes.wait && staff {
                    format!("{start}: start. The music waits for each note until you play it.")
                } else if self.notes.wait {
                    format!("{start}: start. The notes wait at the keys until you play them.")
                } else if self.notes.silent && self.notes.song.is_some() {
                    format!("{start}: start. The metronome keeps the time, unheard.")
                } else {
                    format!("{start}: start, with the metronome")
                },
                20.0,
            ),
            Some(r) if r.finished() => results_card(&painter, area, r, &start),
            Some(r) if !r.wait && r.beat() < 0.0 => {
                #[expect(clippy::cast_possible_truncation, reason = "a count-in of a few beats")]
                #[expect(clippy::as_conversions, reason = "no as-free f64 to i64 conversion")]
                let left = (-r.beat()).ceil() as i64;
                big(left.to_string(), 72.0);
            }
            Some(_) => {
                if let Some(r) = &self.notes.reading {
                    let text = match (&r.news, &r.message) {
                        (Some(n), Some(m)) => format!("{n}   ·   {m}"),
                        (Some(t), None) | (None, Some(t)) => t.clone(),
                        (None, None) => "Play the notes as you read them".to_owned(),
                    };
                    big(text, 18.0);
                }
            }
        }
    }

    /// Free play: what was played, rising from the keys at the tempo, or as quarters on the
    /// staff; how it works until something is played.
    fn free_view(&self, painter: &egui::Painter, area: egui::Rect, spans: &[(u8, f32, f32)], bpm: f64, time: f64) {
        let take = &self.notes.take;
        let staff = self.notes.staff;
        if staff {
            self.draw_page(painter, area, &take.staff(), None, take.next_slot());
        } else {
            waterfall::draw(painter, area, spans, &take.rising(), None, take.beat(), bpm, time, true);
        }
        if !take.is_empty() {
            return;
        }
        let (at, text) = if staff {
            (
                egui::pos2(area.center().x, STAFF_STRIP.mul_add(0.5, area.top())),
                "Play: each note or chord is written down as a quarter note",
            )
        } else {
            (
                area.center(),
                "Play: the notes rise from the keys, at the metronome's tempo",
            )
        };
        painter.text(
            at,
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(20.0),
            crate::palette::of_painter(painter).ink,
        );
    }

    /// The song on the staff as a page, with the strip above it for messages and, sight
    /// reading, the strip below it for how the notes are going.
    fn draw_page(&self, painter: &egui::Painter, area: egui::Rect, song: &Song, run: Option<&Run>, beat: f64) {
        // The key: the trainer's phrase's, the scale's, or the one the file gives (none: C
        // major's).
        let sig = match (&self.notes.song, self.preview) {
            // Free play has no key: C major's, accidentals as played.
            _ if self.notes.free => 0,
            _ if self.notes.reading.is_some() => song.keys.first().map_or(0, |k| k.1),
            (Some((s, _)), _) => s.key.map_or(0, |k| k.sharps),
            (None, Preview::Scale(s)) => s.key_signature(),
            (None, Preview::Off) => 0,
        };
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
        // A strip at the top for what to do, clear of the music; reading, one at the
        // bottom for how the notes are going.
        painter.rect_filled(area, 0.0, pal.paper);
        let bottom = if self.notes.reading.is_some() {
            READING_STRIP
        } else {
            0.0
        };
        let page = egui::Rect::from_min_max(
            egui::pos2(area.left(), area.top() + STAFF_STRIP),
            egui::pos2(area.right(), area.bottom() - bottom),
        );
        crate::staff::draw(painter, page, song, run, sig, beat, &colours);
        if let Some(r) = &self.notes.reading {
            let strip = egui::Rect::from_min_max(egui::pos2(area.left(), area.bottom() - bottom), area.max);
            reading_strip(painter, strip, r);
        }
    }

    /// Switches the sight-reading trainer on (from the history) or off.
    fn set_reading(&mut self, on: bool) {
        self.stop_run();
        if !on {
            self.notes.reading = None;
            return;
        }
        let history = self
            .progress_path
            .as_deref()
            .map_or_else(Vec::new, crate::progress::readings);
        let now = crate::progress::now_ms();
        let seed = u64::try_from(now).unwrap_or(1) ^ 0x5EED;
        let trainer = crate::reading::Trainer::new(&history, crate::progress::today_start_ms(), seed);
        self.notes.reading = Some(Box::new(crate::reading::Session::new(trainer, now)));
    }

    /// Sight reading: its progress window. Otherwise: falling notes or the staff.
    fn view_choice(&mut self, ui: &mut egui::Ui, reading: bool) {
        if reading {
            toggle(ui, &mut self.open.reading.open, "Progress")
                .on_hover_text("Where you are, what comes next and why, and the days read");
        } else {
            ui.selectable_value(&mut self.notes.staff, false, "Falling notes")
                .on_hover_text("The notes fall onto the keys");
            ui.selectable_value(&mut self.notes.staff, true, "Staff")
                .on_hover_text("The notes in music notation, a page at a time");
        }
    }

    /// Wait for me, and Play the notes.
    fn run_switches(&mut self, ui: &mut egui::Ui) {
        let mut wait = self.notes.wait;
        if ui
            .checkbox(&mut wait, "Wait for me")
            .on_hover_text("The notes stop at the keys until you play them, with no metronome")
            .changed()
        {
            self.notes.wait = wait;
            self.stop_run();
        }
        let mut play = self.notes.play;
        if ui
            .checkbox(&mut play, "Play the notes")
            .on_hover_text(
                "While it runs (Start or Space), the app plays the falling notes through the instrument, \
             to listen along",
            )
            .changed()
        {
            self.notes.play = play;
            if !play {
                self.release_notes();
            }
        }
    }

    fn notes_controls(&mut self, ui: &mut egui::Ui) {
        if self.notes.free {
            self.free_controls(ui);
            return;
        }
        let mut start = false;
        let (mut pick, mut close, mut key_scale) = (false, false, None);
        let learn = self.notes.learn;
        ui.horizontal(|ui| {
            ui.set_min_width(ui.available_width());
            let running = self.notes.run.as_ref().is_some_and(|r| !r.finished());
            start = ui
                .button(if running { "■ Stop" } else { "▶ Start" })
                .on_hover_text("Space")
                .clicked();
            self.view_choice(ui, learn == Learn::Reading);
            ui.separator();
            self.run_switches(ui);
            ui.separator();
            match learn {
                Learn::Scales if self.preview == Preview::Off => {
                    ui.label(RichText::new("Choose a scale: Scale, at the top right").weak());
                }
                Learn::Scales => {
                    let before = self.exercise;
                    exercise_controls(ui, &mut self.exercise);
                    if self.exercise != before {
                        self.stop_run();
                        // The scales window's "Clean at" is per exercise.
                        self.practice_read = None;
                    }
                    ui.separator();
                }
                Learn::Song => (pick, close, key_scale) = self.song_controls(ui),
                Learn::Reading => return,
            }
            if let Some(r) = &self.notes.run {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (hit, all) = r.score();
                    ui.label(RichText::new(format!("{hit} / {all}   streak {}", r.streak)).monospace());
                });
            }
        });
        if start {
            self.toggle_run();
        }
        if pick {
            self.pick_song(ui.ctx());
        }
        if close {
            self.stop_run();
            self.notes.song = None;
        }
        if let Some(p) = key_scale {
            self.preview = p;
        }
    }

    /// Free play: the view, and Clear.
    fn free_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.set_min_width(ui.available_width());
            self.view_choice(ui, false);
            ui.separator();
            if ui
                .add_enabled(!self.notes.take.is_empty(), egui::Button::new("Clear"))
                .on_hover_text("Start again with nothing written")
                .clicked()
            {
                self.notes.take = crate::free_play::Take::default();
            }
            ui.label(RichText::new("Free play: nothing is judged. Space: the metronome").weak());
        });
    }

    /// Learning a song: its name, key and Close, and Open song…. Returns whether Open song… and
    /// Close were clicked, and the scale to show when the key was.
    fn song_controls(&self, ui: &mut egui::Ui) -> (bool, bool, Option<Preview>) {
        let (mut close, mut key_scale) = (false, None);
        if let Some((song, path)) = &self.notes.song {
            ui.label(RichText::new(format!("Song: {}", song.name)).strong())
                .on_hover_text(path.display().to_string());
            // The key, when the file says (notation programs write it; recordings often not). A
            // click shows its scale's fingering on the keys, another click none.
            if let Some(k) = song.key {
                let mut shown = self.preview == Preview::Scale(k.scale());
                if toggle(ui, &mut shown, k.name())
                    .on_hover_text(
                        "The key the file gives (its first key signature). Click to show its scale's \
                         fingering on the keys; again for none.",
                    )
                    .clicked()
                {
                    key_scale = Some(if shown { Preview::Scale(k.scale()) } else { Preview::Off });
                }
            }
            close = ui.button("Close").on_hover_text("Close the song").clicked();
        }
        let pick = ui
            .button("Open song…")
            .on_hover_text("A MIDI file (.mid); or drop one on the window")
            .clicked();
        if let Some(note) = &self.notes.song_note {
            ui.label(RichText::new(note).color(crate::palette::of(ui.visuals().dark_mode).bad));
        } else if self.notes.song.is_none() && self.notes.run.is_none() {
            ui.label(RichText::new("or drop a MIDI file here").weak());
        }
        (pick, close, key_scale)
    }
}

/// The strip above the staff for what to do (start, the count-in), in points.
const STAFF_STRIP: f32 = 44.0;

/// The strip below the staff while sight reading: the lesson and its notes, in points.
const READING_STRIP: f32 = 64.0;

/// While sight reading, below the music: the lesson, each of its notes with how strong it is
/// (a bar filling up; green when secure), and how many notes were read.
fn reading_strip(painter: &egui::Painter, strip: egui::Rect, session: &crate::reading::Session) {
    let t = &session.trainer;
    let pal = crate::palette::of_painter(painter);
    let weak = pal.weak;
    let left = strip.left() + 16.0;
    let top = strip.top() + 6.0;
    painter.text(
        egui::pos2(left, top),
        egui::Align2::LEFT_TOP,
        t.lesson().name,
        egui::FontId::proportional(15.0),
        pal.ink,
    );
    painter.text(
        egui::pos2(strip.right() - 16.0, top),
        egui::Align2::RIGHT_TOP,
        format!("today {} notes   ·   all told {}", t.today_notes, t.total_notes),
        egui::FontId::proportional(13.0),
        weak,
    );
    let mut x = left;
    let y = top + 24.0;
    for (item, strength, secure) in t.current_items() {
        let name = painter.layout_no_wrap(item.name(), egui::FontId::proportional(14.0), pal.ink);
        let w = name.size().x.max(26.0);
        painter.galley(egui::pos2(x, y), name, pal.ink);
        let bar = egui::Rect::from_min_size(egui::pos2(x, y + 19.0), egui::vec2(w, 4.0));
        painter.rect_filled(bar, 2.0, pal.track);
        #[expect(clippy::cast_possible_truncation, reason = "0 to 1")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
        let filled = (strength.clamp(0.0, 1.0) as f32) * w;
        let fill = if secure { pal.good } else { pal.cursor };
        painter.rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(filled, 4.0)), 2.0, fill);
        x += w + 14.0;
    }
}

/// Reads a MIDI file as a song, named after the file.
fn read_song(path: &std::path::Path) -> Result<Song, String> {
    let name = path
        .file_stem()
        .map_or_else(|| "song".to_owned(), |s| s.to_string_lossy().into_owned());
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Song::from_midi(&bytes, &name).map_err(|e| format!("{name}: {e}"))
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

/// A note the app plays itself (the mouse's, a song's): on channel 0, like the mouse pedal.
const fn note_on(key: u8, velocity: u8) -> MidiEvent {
    MidiEvent::NoteOn {
        channel: 0,
        key,
        velocity,
    }
}

const fn note_off(key: u8) -> MidiEvent {
    MidiEvent::NoteOff {
        channel: 0,
        key,
        velocity: 64,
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
            RichText::new(format!("{}   FreePats Upright Piano KW", crate::piano::NAME)),
            "Built into onezan: a Kawai upright piano (public domain)".to_owned(),
        ));
    }
    rows.extend(scan.plugins.iter().map(|p| {
        let text = format!("{}   {}", p.name, p.vendor);
        let path = p.bundle.display();
        match scan.crash(&p.bundle) {
            None => (p.class_id.clone(), RichText::new(text), path.to_string()),
            Some(during) => (
                p.class_id.clone(),
                RichText::new(format!("{text}   (crashed onezan)")).weak(),
                format!(
                    "{path}\nIt crashed onezan {} last time, so it is not loaded by itself. Click to try it again.",
                    during.describe()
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
    ui.label(RichText::new("Skipped").strong())
        .on_hover_text("These crashed onezan while it looked at them, so they are left out");
    for (bundle, _) in skipped {
        ui.horizontal(|ui| {
            let name = bundle.file_name().map_or_default(|n| n.to_string_lossy().into_owned());
            ui.label(RichText::new(name).weak())
                .on_hover_text(format!("{}\nIt crashed onezan while it was scanned.", bundle.display()));
            if ui
                .small_button("Try again")
                .on_hover_text(
                    "Look at it again now. If it crashes onezan again, it is skipped again at the next start.",
                )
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
fn metronome_controls(ui: &mut egui::Ui, m: &Metronome, tap: &mut TapTempo, silent: Option<&mut bool>) {
    if ui
        .button("Tap")
        .on_hover_text("Tap the tempo: click in time, or press T (a pause of 3 s starts over)")
        .clicked()
    {
        tap_tempo(ui.ctx(), m, tap);
    }
    let mut bpm = m.bpm();
    let r = ui
        .add(egui::DragValue::new(&mut bpm).range(MIN_BPM..=MAX_BPM).suffix(" BPM"))
        .on_hover_text("Tempo: drag, scroll or type");
    if r.changed() {
        m.set_bpm(bpm);
    }
    let on = silent.as_deref().map_or_else(|| m.is_on(), |s| !*s);
    let hover = if silent.is_some() {
        "Click: heard or not while playing along (the notes keep the metronome's time either way)"
    } else {
        "Metronome: start or stop (Space)"
    };
    let r = ui
        .add(egui::Button::new("").selected(on).min_size(egui::vec2(34.0, 24.0)))
        .on_hover_text(hover);
    let colour = ui.style().interact_selectable(&r, on).fg_stroke.color;
    metronome_icon(ui.painter(), r.rect, colour);
    if r.clicked() {
        match silent {
            Some(s) => *s = !*s,
            None => m.set_on(!on),
        }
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

/// A grade's colour in the palette `pal`.
const fn grade_colour(pal: &crate::palette::Palette, g: waterfall::Grade) -> Color32 {
    match g {
        waterfall::Grade::Good => pal.good,
        waterfall::Grade::Fair => pal.fair,
        waterfall::Grade::Poor => pal.bad,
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
        let earned = crate::ladder::stars(&e);
        let max = crate::ladder::MAX_STARS;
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
    let how = if run.wait { "played" } else { "on time" };
    centre(y, format!("{played} of {notes} notes {how}"), 18.0, pal.ink);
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
        format!("best streak {}  ·  {again}: again", run.best_streak),
        14.0,
        pal.weak,
    );
}

/// One gauge of [`results_card`] at height `y` between `left` and `right`: its label, a track
/// with its good / fair / poor zones and a marker at the value, and the value in its grade's
/// colour.
fn gauge_row(painter: &egui::Painter, g: &waterfall::Gauge, y: f32, (left, right): (f32, f32)) {
    let track = egui::Rangef::new(left + 150.0, right - 110.0);
    let pal = crate::palette::of_painter(painter);
    painter.text(
        egui::pos2(left, y),
        egui::Align2::LEFT_CENTER,
        g.label,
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
        &g.text,
        egui::FontId::proportional(14.0),
        colour,
    );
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
        ui.label(RichText::new(format!("Play any key on each click: {n} of {CLICKS}")).strong());
        if ui.button("Stop").clicked() {
            action = Some(CalibrationAction::Stop);
        }
        return action;
    }
    ui.label(if state.offset_ms == 0.0 {
        "Not calibrated: notes are judged as they arrive".to_owned()
    } else {
        describe(state.offset_ms)
    });
    if let Some(note) = state.note {
        ui.label(RichText::new(note).color(crate::palette::of(ui.visuals().dark_mode).bad));
    }
    ui.horizontal(|ui| {
        if ui
            .button("Calibrate")
            .on_hover_text(format!(
                "The metronome clicks at {BPM}: play any key on each click, {CLICKS} times after the \
                 first two. onezan measures how late your notes arrive after the click you hear (sound \
                 out, MIDI in, Bluetooth headphones, your own habit) and takes it off when judging \
                 timing. Again after changing the audio output or headphones."
            ))
            .clicked()
        {
            action = Some(CalibrationAction::Start);
        }
        if state.offset_ms != 0.0 && ui.button("Reset").clicked() {
            action = Some(CalibrationAction::Reset);
        }
    });
    ui.label(
        RichText::new(delay.map_or_else(
            || "The audio system does not say how long until a click is heard: calibrate for that".to_owned(),
            |d| {
                format!(
                    "The audio system reports {} ms until a click is heard: already allowed for",
                    d.as_millis()
                )
            },
        ))
        .weak(),
    );
    action
}

/// The scale exercise's choices: which hands (and how), and how many octaves.
fn exercise_controls(ui: &mut egui::Ui, exercise: &mut Exercise) {
    egui::ComboBox::from_id_salt("exercise hands")
        .selected_text(exercise.hands.name())
        .show_ui(ui, |ui| {
            for h in Hands::ALL {
                ui.selectable_value(&mut exercise.hands, h, h.name());
            }
        })
        .response
        .on_hover_text(
            "How the scale is played: hands together (an octave apart), one hand alone, or in contrary \
             motion (both thumbs on the key-note, the hands moving apart and back)",
        );
    let n = exercise.octaves();
    egui::ComboBox::from_id_salt("exercise octaves")
        .selected_text(if n == 1 {
            "1 octave".to_owned()
        } else {
            format!("{n} octaves")
        })
        .show_ui(ui, |ui| {
            let max = if exercise.hands == Hands::Contrary {
                2
            } else {
                Exercise::MAX_OCTAVES
            };
            for o in 1..=max {
                let text = if o == 1 {
                    "1 octave".to_owned()
                } else {
                    format!("{o} octaves")
                };
                ui.selectable_value(&mut exercise.octaves, o, text);
            }
        })
        .response
        .on_hover_text("How far the scale goes up and back down (contrary motion: at most 2)");
    exercise.octaves = exercise.octaves();
    let per_beat_text = |n: u8| {
        if n == 1 {
            "1 a click".to_owned()
        } else {
            format!("{n} a click")
        }
    };
    egui::ComboBox::from_id_salt("exercise per beat")
        .selected_text(per_beat_text(exercise.per_beat))
        .show_ui(ui, |ui| {
            for n in 1..=4u8 {
                ui.selectable_value(&mut exercise.per_beat, n, per_beat_text(n));
            }
        })
        .response
        .on_hover_text(
            "Notes to each click of the metronome. The tempo ladder goes to 2 and then 4 past the \
             fastest click (208), at half the click tempo, so the scale keeps getting faster",
        );
}

/// The purple button's menu: the app's main features, `current` marked; a click sets `pick`.
fn feature_menu(ui: &mut egui::Ui, current: Feature, pick: &mut Option<Feature>) {
    for f in Feature::ALL {
        if f == Feature::Instrument {
            ui.separator();
        }
        if ui
            .add(egui::Button::selectable(f == current, f.name()))
            .on_hover_text(f.hint())
            .clicked()
        {
            *pick = Some(f);
        }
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
            ui.label("Volume");
            let mut volume = m.volume();
            let r = ui.add(percent_slider(&mut volume, 1.0));
            if r.changed() {
                m.set_volume(volume);
            }
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                m.play_sample();
            }
            ui.end_row();

            ui.label("Sound");
            ui.horizontal(|ui| {
                let mut click = m.click();
                for c in Click::ALL {
                    if ui.radio_value(&mut click, c, c.name()).clicked() {
                        m.set_click(c);
                        m.play_sample();
                    }
                }
            });
            ui.end_row();
        });
}

/// A button that stays pressed while `on` (egui's `toggle_value` has no frame until hovered,
/// so it does not look like a button).
fn toggle(ui: &mut egui::Ui, on: &mut bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let r = ui.add(egui::Button::new(text).selected(*on));
    if r.clicked() {
        *on = !*on;
    }
    r
}

/// How often the scales window reads the practice history again.
const PRACTICE_REFRESH: Duration = Duration::from_secs(3);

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

    const fn name(self) -> &'static str {
        match self {
            Self::Learning => "Learning order",
            Self::Name => "Name",
        }
    }
}

/// A star to click: filled for a favorite. Returns whether it was clicked.
fn star(ui: &mut egui::Ui, is_fav: bool) -> bool {
    let (text, tip) = if is_fav {
        (
            RichText::new("★").color(crate::palette::of(ui.visuals().dark_mode).star),
            "Remove from favorites",
        )
    } else {
        (RichText::new("☆").weak(), "Add to favorites")
    };
    ui.add(egui::Button::new(text).frame(false))
        .on_hover_text(tip)
        .clicked()
}

/// Adds `id` to `favorites`, or removes it if it is there.
fn toggle_favorite(favorites: &mut Vec<String>, id: &str) {
    if let Some(i) = favorites.iter().position(|f| f == id) {
        favorites.remove(i);
    } else {
        favorites.push(id.to_owned());
    }
}

/// The scales in `order`, starred ones first, as a table: star, name, time spent, last
/// played. Clicking a name shows it; clicking the star (un)marks it as a favorite.
/// The fastest clean speed per scale name: (clicks a minute, notes to a click).
type CleanTempos = HashMap<String, (u32, u8)>;

/// The scales window's list. `history`: the practice per scale, and the fastest clean tempo
/// per scale in `exercise` (the one chosen in Learn Song).
fn scale_list(
    ui: &mut egui::Ui,
    preview: &mut Preview,
    order: ScaleOrder,
    history: (&HashMap<String, Practice>, &CleanTempos, Exercise),
    favorites: &mut Vec<String>,
) {
    let (practice, clean, exercise) = history;
    let mut scales: Vec<(Scale, String, Practice)> = Scale::all()
        .map(|s| {
            let name = s.name();
            let p = practice.get(&name).copied().unwrap_or_default();
            (s, name, p)
        })
        .collect();
    match order {
        ScaleOrder::Learning => {}
        ScaleOrder::Name => scales.sort_by(|a, b| a.1.cmp(&b.1)),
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
                ui.label(RichText::new("Key").strong());
                ui.label(RichText::new("Scale").strong());
                ui.label(RichText::new("Time spent").strong());
                ui.label(RichText::new("Last played").strong());
                ui.label(RichText::new("Clean at").strong()).on_hover_text(format!(
                    "The fastest metronome tempo the scale was played clean at ({}, {}), in Learn \
                     Song with the metronome: every note on time, the timing within ±{:.0} ms",
                    exercise.hands.name(),
                    if exercise.octaves() == 1 {
                        "1 octave".to_owned()
                    } else {
                        format!("{} octaves", exercise.octaves())
                    },
                    crate::ladder::CLEAN_SPREAD_MS
                ));
                ui.end_row();
                for (title, list, is_fav) in [("Favorites", starred, true), ("All scales", rest, false)] {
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
                        if star(ui, is_fav) {
                            toggle = Some(name.clone());
                        }
                        crate::staff::key_signature(ui, scale.key_signature())
                            .on_hover_text(signature_name(scale.key_signature()));
                        let selected = *preview == Preview::Scale(scale);
                        if ui.selectable_label(selected, &name).clicked() {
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
                            |&(bpm, per_beat)| crate::ladder::Speed { bpm, per_beat }.short(),
                        ));
                        ui.end_row();
                    }
                }
            });
    });
    if let Some(name) = toggle {
        toggle_favorite(favorites, &name);
    }
}

/// "No sharps or flats", "1 sharp", "3 flats".
fn signature_name(sig: i8) -> String {
    let n = sig.unsigned_abs();
    let kind = if sig > 0 { "sharp" } else { "flat" };
    match n {
        0 => "No sharps or flats".to_owned(),
        1 => format!("1 {kind}"),
        _ => format!("{n} {kind}s"),
    }
}

/// "45 s", "12 min", "1 h 05 min"; "–" for none.
fn spent(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0 => "–".to_owned(),
        1..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ => format!("{} h {:02} min", s / 3600, s % 3600 / 60),
    }
}

/// How long ago, from milliseconds: "just now", "5 min ago", "3 h ago", "2 days ago".
fn ago(ms: i64) -> String {
    let min = ms / 60_000;
    match min {
        ..1 => "just now".to_owned(),
        1..60 => format!("{min} min ago"),
        60..1440 => format!("{} h ago", min / 60),
        1440..2880 => "yesterday".to_owned(),
        _ => format!("{} days ago", min / 1440),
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
            ui.label(RichText::new("Pedal").weak());
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.0, colour);
        })
        .response;
    let clicked = ui
        .interact(r.rect, ui.id().with("pedal"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Click to hold the sustain pedal down; click again, or release the real pedal, to let go")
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
        Some(s) => r.on_hover_text(format!("Click to choose.\n\n{}", explain(s))),
        None => r.on_hover_text("Click to choose."),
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
    if ui
        .selectable_label(chosen.is_none(), "Automatic: the first keyboard found")
        .clicked()
    {
        *pick = Some(Pick::Midi(None));
    }
    ui.separator();
    if ports.is_empty() {
        ui.label(RichText::new("No MIDI inputs: plug in a keyboard").weak());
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
    if ui
        .selectable_label(chosen.is_none(), "Automatic: the lowest latency this system offers")
        .clicked()
    {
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
            MidiTiming::Auto => "Auto: exact when blocks are short, else immediate",
            MidiTiming::Exact => "Exact: notes keep their spacing, one block later",
            MidiTiming::Immediate => "Immediate: no extra delay, but uneven",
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
        Verdict::NotUsed => format!("· {}\n    not used: {}", c.name, c.why),
        Verdict::Unavailable => format!("· {}\n    unavailable: {}", c.name, c.why),
    });
    let mut text: Vec<String> = lines.collect();
    if text.is_empty() {
        text.push("nothing found".into());
    }
    if !s.hint.is_empty() {
        text.push(s.hint.to_string());
    }
    text.join("\n")
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Space starts and stops the metronome, unless a text field has the keyboard. With the
        // falling notes shown, or a song going on, it starts and stops the song.
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) && !ctx.egui_wants_keyboard_input() {
            if (self.notes.on && !self.notes.free) || self.running() {
                self.toggle_run();
            } else if let Some(m) = self.metronome() {
                m.set_on(!m.is_on());
            }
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
        self.follow_mode();
        self.follow_tips();
        self.keep_settings(ctx);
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
        if self.open.scales {
            self.scales_window(ui.ctx());
        }
        if self.open.instruments {
            self.instruments_window(ui.ctx());
        }
        if self.open.reading.open {
            self.reading_window(ui.ctx());
        }
        self.record_scale();
        self.follow_pedal();
        self.take_song(ui.ctx());
        self.tick_run(ui.ctx());
        if let Some(e) = self.embedded.borrow_mut().as_mut() {
            e.set_hidden(self.notes.on);
        }
        // Bottom panels stack upwards: the keyboard at the very bottom, the chord line, the bar.
        egui::Panel::bottom("keyboard")
            .exact_size(200.0)
            .show(ui, |ui| self.keyboard(ui));
        if self.notes.on {
            // The notes fall onto the keys, so the bar and the chord line go to the top. With
            // the editor hidden, the bar's menus can open over the notes.
            egui::Panel::top("bar").exact_size(40.0).show(ui, |ui| self.bar(ui));
            egui::Panel::top("chord")
                .exact_size(36.0)
                .show(ui, |ui| self.chord_line(ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.falling_notes(ui));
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
    fn what_was_learned_comes_back() {
        assert_eq!(Learn::from_setting(Some("reading"), false), Learn::Reading);
        assert_eq!(Learn::from_setting(Some("scales"), true), Learn::Scales);
        assert_eq!(Learn::from_setting(Some("song"), false), Learn::Song);
        // Settings from before the choice: the song when one was open, else scales.
        assert_eq!(Learn::from_setting(None, true), Learn::Song);
        assert_eq!(Learn::from_setting(None, false), Learn::Scales);
        for l in [Learn::Song, Learn::Scales, Learn::Reading] {
            assert_eq!(Learn::from_setting(Some(l.id()), false), l);
        }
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
        Preview::from_name("C major").unwrap().shown(Exercise::default())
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
