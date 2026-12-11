# onezan: how it works

The reference for how each part of onezan works and why it is built that way. Where things
stand and what comes next is in STATUS.md; what is checked by hand before a release is in
RELEASE.md.

## Design rule: it just works

Most users start the program once; if it does not work, they delete it. So every setting has an
automatic default that picks the best option the system offers (output backend, buffer size,
sample rate, MIDI port, plugin), with no setup and no questions. Manual choices (input and
output device, and so on) are there for people who know what they want or when the automatic
choice fails, but they are never required.

## Decisions

| Topic | Decision |
|---|---|
| Language | Rust. JUCE/C++ was considered and rejected. |
| License | Open source and copyleft-compatible. The app is **GPL-3.0-or-later**: Apache-2.0 dependencies are compatible with GPLv3, not with GPLv2-only. |
| Plugin hosting | **Option C:** our own thin host on the `vst3` bindings crate (coupler-rs, v0.3), behind our own API. |
| Rejected as host libraries | `vst3-host` (one maintainer, little Linux testing with real plugins), `maolan-plugin-host` (too new), `rack` (macOS-first, no commits since Nov 2025), `plughost` (no Linux). |
| Fingering | MIDI cannot tell which finger was used. The app shows fingering but cannot check it. Fingerings come from hand-written data tables checked against published sources, not from an algorithm. |

## The code

```
Cargo.toml              workspace; edition 2024; GPL-3.0-or-later
crates/vst3-host/       onezan-vst3-host: the VST3 host (no devices, no GUI)
  module.rs             find the binary in the bundle, dlopen + ModuleEntry (Linux) / InitDll (Win),
                        GetPluginFactory, list classes, createInstance. Libraries are never unloaded.
  host.rs               HostApp (IHostApplication + IComponentHandler), HostMessage, HostAttributeList
  events.rs             EventList, ParamChanges / ParamQueue (pre-allocated, used on the audio thread)
  plugin.rs             Plugin (main thread): load, connect component and controller, start(sr, max_frames)
                        -> Processor (Send, audio thread): notes as events; CC, pressure and pitch
                        bend via the IMidiMapping table. Plugin::editor() -> Editor
  editor.rs             Editor: the plugin's IPlugView in a parent window of the app; IPlugFrame
  run_loop.rs           Linux: IRunLoop, the editor's timers and descriptors serviced on the UI thread
  midi.rs               MidiEvent::parse (has a unit test)
  scan.rs               default_search_paths ($VST3_PATH, ~/.vst3, /usr/lib/vst3, ...), find_bundles,
                        scan / scan_bundle, fingerprint (a bundle's binary: size and mtime)
  util.rs               conversions (platform enum types, strings, TUIDs)
crates/engine/          onezan-engine: MIDI in, audio out, timing
  lib.rs                module map, re-exports, MIDI queues (rtrb)
  instrument.rs         Instrument: a VST3 plugin or the built-in piano (rustysynth, a SoundFont);
                        Voice, its audio-thread half
  midi_in.rs            choose_midi_port, MidiWatch (opens, reconnects, releases held notes), Keys
                        (held keys with velocity, pedal; for display; the keys struck, with
                        their arrival time, for judging timing: take_presses)
  audio_out.rs          pick_output (JACK, else default), request_low_latency, AudioOut
  callback.rs           the audio callback: drain queues, place events, run the plugin; when a
                        block is heard (the audio system's predicted delay, else one block),
                        for the metronome's beat
  timing.rs             exact vs. immediate placement of live MIDI in a block
  metronome.rs          Metronome (settings, atomics), Clicker (clicks in the callback)
  report.rs             Considered / Verdict: what was considered and why (startup report)
  offline.rs            render_offline (checks without an audio device)
  tests/                plugin.rs (offline, against a real plugin), midi_hotplug.rs (virtual port)
crates/music/           onezan-music: the music as plain values (no window, devices or files, so
                        all of it is tested without them; build/check.sh keeps its dependencies
                        to an allowed list: midly only)
  fingering.rs          the fingering table: major, natural/harmonic/melodic minor, 12 keys, both
                        hands, any octaves; the preview the window shows; scale exercises
                        (Exercise: hands together an octave apart, one hand, contrary motion
                        from the key-note; 1 to 4 octaves, contrary at most 2; kept on 88 keys)
  chords.rs             chord names (root, type, inversion, spelling) and a fingering for the held
                        keys; shown in the line above the keyboard
  song.rs               Song (a scale exercise, or a MIDI file via midly), Run (play along with
                        the metronome, or wait; each note played with its offset in ms and
                        velocity: Run::evenness)
  notation.rs           how a song is written: staff and clef per note, clef changes,
                        accidentals by key signature and bar, ledger lines, seconds shifted
  ladder.rs             the tempo ladder: clean (every note on time, timing spread within
                        ±30 ms) goes up a step, a near miss stays, many misses go down; steps
                        are metronome markings at 1, then 2, then 4 notes a click (by notes a
                        minute); starts at 60 when the scale or exercise changes; stars
  reading.rs            the sight-reading trainer: lessons, phrases, what to read next
  free_play.rs          free play written down as a song (Take)
  hands.rs              which hand plays each note of a part holding both (a one-track MIDI
                        file): followed through the notes, not split at middle C
apps/onezan/            no command (or `gui`): the window; CLI: list [--all] | midi |
                        play [PLUGIN] [--midi PORT] [--demo] | render [PLUGIN]
  main.rs               command line, play, render
  plugins.rs            installed plugins; resolve/load: which instrument an argument picks, and
                        why; the built-in piano when no plugin loads
  known_plugins.rs      plugins.json (data folder): the scan cache, and the plugins that crashed
                        onezan (a note written around each scan, load and editor opening)
  piano.rs              the built-in piano, embedded by build.rs (when assets/piano/ has it)
  session.rs            plugin + MIDI watcher + audio started together, with the report sections
  report.rs             the startup report as text
  gui.rs                the window (egui/eframe, OpenGL, our own event loop): the shell around
                        the features: editor, status bar, keyboard, chord line, options; a
                        message box when the window cannot open (no OpenGL 2.0)
  features/             what onezan is for, one module each (see "Falling notes"): mod.rs the
                        Feature trait and the shared controls' rules; practice.rs runs (shared);
                        song.rs, scales.rs, sight_reading.rs, free.rs
  widgets.rs            small pieces the shell and the features share (window, toggle, star)
  last_error.rs         the logger (env_logger), keeping the last error: eframe only logs why the
                        window could not open
  embed.rs              the child window holding the plugin's editor (X11 on Linux, HWND on
                        Windows); fitting it in
  keyboard.rs           the on-screen keyboard widget: scale tint, velocity meter, fingering badges
  settings.rs           settings.json (config folder): tempo, click, scale (missing: C major, a
                        first start), window size, the instrument and keyboard used last time,
                        the tips done; data/config folder paths; which settings a computer's
                        profiles share
  profiles.rs           profiles (people sharing the computer): the list, each one's files
  tips.rs               the line above the keyboard as a guide: the next tip not yet done (no
                        keyboard; play the scale; the metronome; the purple button), one at a time
  instrument_state.rs   the instrument's sound (plugin state) per plugin, saved on quit
  progress.rs           practice history: every note with its scale, in SQLite; practice time;
                        the scale exercises played along (runs: tempo, evenness, clean), the
                        fastest clean tempo per scale and exercise
  calibration.rs        timing calibration: a key on each of 16 clicks at 80 BPM; the median
                        offset (a robust spread decides if it is trusted), saved and taken off
                        every note when judging
  note_names.rs         the names falling from notes just read on the staff
  waterfall.rs          falling notes: draws a Song and its Run (onezan-music) over the keys
  staff.rs              music notation with Bravura (assets/fonts/, SIL OFL 1.1, embedded
                        unchanged: a subset may not keep the name): the clef and key signature
                        in each row of the scales window; a song on the staff (the notes
                        view's Staff), laid out in lines of bars from onezan-music's notation,
                        see "The staff"
  reading_view.rs       the sight-reading trainer's report
apps/onezan/build.rs    embeds assets/piano/*.sf2 when present (cfg onezan_piano), else warns;
                        on Windows (MinGW) compiles the exe's icon in
build/                  fetch-piano.sh (the built-in piano into assets/piano/, git-ignored);
                        Linux release build in a container (glibc 2.30+); Windows release zip
                        (windows-release.sh, cross-built with MinGW); check.sh (before a commit);
                        make-icon.sh (the icons from assets/icon/onezan.svg)
README.md (for users), LICENSE (GPL-3.0); docs/: STATUS.md (where things stand), DESIGN.md (this),
RELEASE.md (hand checks and release steps), TESTING.md (the test plan), BUILDING.md
```

## The window

`onezan` without a command opens it (`onezan gui [PLUGIN] [--midi PORT] [--midi-timing ...]` for
overrides). egui 0.36 through eframe with the OpenGL (glow) backend, not wgpu: lighter, and
works on any GL driver (the VM has only llvmpipe).

- **Layout, top to bottom**: the plugin's editor, the status bar, the keyboard. The editor is a
  native window over ours, so nothing egui draws can show over it (menus and tooltips vanished
  behind it on the user's host); with the bar below it they open over the keyboard instead.
- **Options window**: the "Options" button at the bar's right opens a window of its own (an egui
  immediate viewport, a real OS window: the plugin's editor would cover anything drawn inside
  the main window). It holds the audio output, the MIDI timing, the metronome's volume and sound,
  and the theme. It is repainted when the desktop resizes it (a tiling desktop does so at once;
  once it stayed white without that).
- **Window sizes** (`fit.rs`): the options, instruments, scales and sight-reading windows fit
  their content. For 0.7 s after opening, each asks for the size that shows everything without
  scrolling (taller or shorter, wider but never narrower than it opened), at most the screen
  less room for bars; whatever is longer scrolls. A window that would then hang over the bottom
  or right of the screen moves up or left (only on a screen starting at the top, where its edges
  are known). After that the size is the player's; the next opening starts at the size last
  fitted. Tiling desktops ignore the ask, and Wayland gives no position, so there it only resizes.
- **Status bar**, left to right: the instrument (opens the instruments window), the MIDI port
  (green dot when connected, "plug in a keyboard" otherwise; a menu), a pedal light (amber while
  sustain is down; always there, so nothing moves; a click latches the pedal down, the next click
  or a release of the real pedal lets go: `MousePedal`, sent on channel 0 like the mouse's
  notes), and the feature button (what onezan is for now, see "Falling notes"). On the right:
  Options, Scale, and the metronome (button, BPM, Tap). Instrument and MIDI names are cut to 24
  characters with "…". Hovering an item shows the startup report for it (what was chosen, why,
  the alternatives). When the window is narrow the left part is cut off, not overlapped.
- **Top**: the plugin's own editor (see "The plugin editor" below), at the top and centred
  across; a note when there is none.
- **Keyboard**: 49 keys, C2 to C6, by default. Reasons: the most common small keyboard size (the
  user's), and exactly two octaves per hand for scales hands together, left hand C2 to C4 and
  right hand C4 to C6, meeting on middle C. A played key outside the range widens it by whole
  octaves, so nothing played is invisible. MIDI cannot tell the keyboard's size, so this is the
  only way to adapt.
- **Key design** (`keyboard.rs`), in layers: key (white or black); state (in the scale: light
  tint; pressed: light blue tint plus a blue fill rising from the front edge like a level meter,
  as high as the key was struck hard: velocity 127 fills the key); up to two fingering badges, numbered circles, right hand blue and left
  hand orange. Badges sit where the finger lands: the front of a white key below the black keys,
  the lower end of a black key. When both hands use one key, the left badge is above the right.
  C keys are labelled with their octave (C4 = middle C).
- Held keys come from the engine: `onezan_engine::Keys` (per key the velocity it was struck with
  while held, 0 when up; all channels merged; and the sustain pedal), written by the MIDI thread, which also wakes the window to repaint.
- Fingering preview: the bar's "Scale" button opens the scales window (see "Saved between
  starts"); the chosen scale is shown two
  octaves hands together going up. The hands meet on the root nearest middle C (C major: left
  C2 to C4, right C4 to C6); a scale reaching past the keys widens the keyboard while shown.
- Checked in the VM with screenshots (`grim`), with notes sent through the Midi Through port
  (`onezan gui --midi through` plus `aseqsend -p 14:0 90 3C 64`).

## The plugin editor

The middle of the window shows the plugin's own editor (`IPlugView`), embedded.

- **Host side** (`crates/vst3-host`): `Plugin::editor()` makes the view (`createView("editor")`,
  `X11EmbedWindowID` on Linux, `HWND` on Windows); `Editor::attach(parent)`, `size`, `can_resize`,
  `resize` (`checkSizeConstraint` + `onSize`), `requested_size` (from `IPlugFrame::resizeView`),
  `idle`. Dropping the editor calls `removed` and clears the frame; the plugin refuses to be torn
  down while its editor is alive (it leaks itself instead, like with a live processor).
- **Linux run loop** (`run_loop.rs`): the frame answers `IRunLoop`. Handlers and timers live on
  the UI thread; `service()` calls the handlers whose descriptor is readable (`poll` without
  waiting) and the due timers, never while holding a borrow (plugins register from inside).
  Surge XT registers two descriptors (its X11 connection and a timer descriptor) and no timers.
- **Window side** (`apps/onezan/src/embed.rs`, `gui.rs`): the window runs on X11 (winit
  `with_x11`; XWayland under Wayland). An X11 child window of ours (x11rb) is placed over the
  top area and the editor attached to it; a resizable editor is asked to fill the area (Surge keeps
  its proportions), any editor sits at the top, centred across, and is cut off where it does not
  fit. Verified working on the user's host (Mint). At the first
  frame the window asks to fit the editor (tiling desktops may ignore that).
- **Our own event loop**: eframe is driven with `create_native` + `pump_eframe_app`. While an
  editor is open the loop returns every 4 ms to service the plugin, without repainting the
  window. With eframe's own loop every service meant a repaint: 80 repaints a second and 300 %
  CPU in the VM (software GL); now about 4 % idle.
- **Closing**: the editor is removed when the window's close is requested, before the window and
  the plugin go. Checked: clean exit, nothing left registered.
- **Windows** (2026-11-23): a child `HWND` of ours (`WS_CHILD`, own window class) inside the
  main window, the editor attached to it; moved with `SetWindowPos`. The plugin's timers and input
  are window messages, dispatched by winit's loop on the UI thread, so `idle` does nothing there.
  winit gives the main window `WS_CLIPCHILDREN`, so our GL drawing leaves the editor alone.
  Surge XT (JUCE) asks with `resizeView` for its old size right after we resize it, yet stays at
  the new one (black band below it); so after a request the app takes `getSize`, not the rect.
  Checked under Wine with Surge XT 1.3.4 for Windows: embedded, fills the width, follows window
  resizes, hover tooltips show (mouse reaches it), clean exit on close.
- Under fractional scaling, XWayland windows are scaled by the desktop and may look soft.
  Keyboard focus inside the editor is not handled.

## Audio output and latency

The engine picks the output by itself (`pick_output` in `crates/engine`):

1. **JACK** on Linux, when a server answers. On PipeWire systems that is `pipewire-jack`: no
   jackd, nothing to set up. The app asks PipeWire for 256-frame blocks (`PIPEWIRE_LATENCY`, set
   at the start of `main` unless the user set it) and PipeWire grants that, or its configured
   minimum (`default.clock.min-quantum`) if that is larger. `libjack` is loaded at runtime, so
   the binary also starts without it.
2. Otherwise the platform default: **ALSA** on Linux, WASAPI on Windows. Always the backend's own
   buffer size: asking cpal 0.16's ALSA backend for a fixed size through PipeWire's ALSA plugin
   makes every poll return POLLERR, and nothing plays.

**Debian, Ubuntu and Mint** keep PipeWire's `libjack` out of the library path
(`/usr/lib/<arch>/pipewire-0.3/jack/`; the location is a per-distro build option), so the app only
gets JACK when started through `pw-jack`. Verified on the user's Mint machine (PipeWire 1.0.5). By
the user's decision nothing is done automatically: when the output is not JACK but `pw-jack` is in
`$PATH`, the report's JACK line says to start with `pw-jack <the same command>`. (Considered and
not done: re-running through `pw-jack` automatically, or preloading the library from a guessed path.)

48 kHz is preferred (PipeWire's graph rate, so nothing is resampled).

**Startup report.** `play` (and `render`, for the plugin) prints what it uses for the plugin, MIDI
input and audio output, why, every alternative with the reason it was not used, and how to choose
differently. The block size is the one measured in the audio callback, with a note when the system
did not grant the size asked for. The selection code returns this as `Considered { name, verdict,
why }` lists (`onezan_engine::choose_midi_port`, `AudioOut::considered`); the window shows the
same when hovering the bar's items. Logging defaults to `warn` so the report stays readable; `RUST_LOG=info` for details.

Measured on the user's machine (Linux Mint, PipeWire 1.0.5): ALSA gives 1280-frame blocks
(26.7 ms), noticeable but okay; through `pw-jack`, JACK at 256 frames (5.3 ms), and auto timing
picks exact.

Measured in the dev VM (QEMU, emulated Intel HDA; its PipeWire has min-quantum 1024):
JACK 1024 frames = 21.3 ms per block; ALSA fallback 2048 frames = 42.7 ms. With JACK disabled
(`PIPEWIRE_NOJACK=1`) the fallback works. On the user's real machine latency is noticeably better.

Rough edges: the JACK client is called `cpal_client_out` (cpal 0.16 fixes the name), and when
JACK is unavailable pipewire-jack prints two warnings to stderr before the fallback.

## MIDI timing

`crates/engine/src/timing.rs`. Each live event carries its arrival time. The audio callback maps
the interval since the previous callback onto the block (**exact**: notes keep their spacing, one
block later) or puts everything at frame 0 (**immediate**: no extra delay, 0 to 1 block late,
uneven). `--midi-timing auto` (default) picks exact for blocks of at most 11 ms, else immediate,
per callback, so it follows block size changes. The plugin gets each event at its sample
(`sampleOffset`, and the parameter point offset for CCs). Events from several sources are merged
with a stable insertion sort (no allocation). `play` reports the mode and why.

## MIDI reconnect

`crates/engine/src/midi_in.rs`. `MidiWatch` polls the port list once a second (midir has no
hotplug events). When the open port disappears, it sends note-offs for every key it held, and
sustain, mod wheel and pitch bend back to rest, so nothing hangs. When no port is open, it opens
the one `choose_midi_port` picks (so `--midi` applies to later keyboards too). `play` no longer
exits without a keyboard: it says to plug one in, and prints each connect and unplug. A failing
port is retried every poll and reported once. A replug within one poll that gets the same ALSA
port address back would go unnoticed.

## Choosing the instrument

The bar's "Instrument: ..." button opens the instruments window (an OS window of its own): the
installed VST3 instruments, the one in use highlighted, the bundle path on hover. They are
scanned when the window first opens; "Rescan" looks again (after installing one). Clicking one
switches (`App::switch_instrument`): the current sound is saved, the editor removed, the session
(plugin, MIDI input, audio) stopped, then a new session started with that plugin through the
same code as at startup (`start_session`), with the keyboard in use, the metronome's settings and
whether it was running, and the scale. The new instrument's own saved sound is restored, and it
is remembered for the next start. If it fails, the previous instrument is started again and the
window says why in red.

**Plugins that crash onezan** (`known_plugins.rs`). Plugins run in our process, so one that
crashes while it is scanned, loaded or opens its editor takes onezan down, and would again at
every start (the remembered instrument is loaded first). Around each of these, the bundle and
what is being done are written to `plugins.busy` in the data folder, and removed after. A note
still there at the next start (taken in once per run, before anything is scanned or loaded) is
recorded in `plugins.json` with the bundle's fingerprint. From then on that bundle is skipped:
one that crashed while it was scanned is not scanned (the instruments window lists it under
"Skipped", with "Try again"); one that crashed later is still listed, greyed out, but is never
picked automatically nor restored as the one used last time (the report says why). Asking for it
(a click in the window, or a name or path on the command line) tries it again; so does an update
(a new fingerprint). Not covered: a crash while it plays (audio thread) or later in its editor.
Two onezans scanning at the same moment could take each other's note for a crash. Checked by hand
with `build/test-plugins/` (two bundles that crash on purpose, see QA.md).

**Scan cache.** `plugins.json` also keeps what each bundle held (name, vendor, class id,
sub-categories) with its fingerprint, so a start loads only new or updated bundles. Bundles that
fail to load are not kept (they are tried again at each scan: a missing library may have been
installed). A file from another version (`version`) is scanned afresh, keeping its crashes; a
damaged file is started afresh. The window keeps its size (the new editor is fitted into it).

**Favorites.** Each row has a star (☆/★). Starred instruments (the built-in piano too) are listed
first, under "Favorites", then "All instruments" with the rest. The class ids are kept in
settings.json as `favorite_instruments`, in the order starred; a starred plugin that is uninstalled is simply
not listed (its id stays, so it comes back if reinstalled).

Checked in the VM with a throwaway build that switched by itself (no click tool here): a switch
to Surge XT again (full teardown and restart: sound saved and restored, editor embedded again,
MIDI reconnected) and to a missing id (Surge XT back, the reason shown).

## Choosing MIDI, audio and timing

MIDI is a menu in the bar (an egui popup, opening downwards over the keyboard: the editor would
cover anything above; long lists scroll). Audio and timing are lists in the Options window,
under "Audio output" and "MIDI timing", with what is in use (the report on hover); the outputs
are listed when Options opens. Each starts with "Automatic", which stays the default.

- **MIDI**: Automatic (the first port that is not a loopback) or a port, listed when the menu
  opens. `MidiWatch::choose` closes the open port (held notes released) and opens the one the
  query picks at once; the query stays for later replugs. The connected port is remembered as
  before.
- **Audio**: Automatic (`pick_output`) or any device of any audio system
  (`onezan_engine::audio_outputs`, listed when Options opens; ALSA's listing prints "Unknown PCM"
  lines to stderr). JACK is one entry, "default": cpal names its devices after our own client
  (`cpal_client_out-62`), which changes every run. Choosing one restarts only the audio stream
  (`Session::set_output`): the plugin is deactivated and started again, its editor stays open, the
  keyboard gets a new queue (`MidiWatch::set_queue`). An output that fails gives way to the
  automatic choice, and the list says why in red. Saved as `"audio": {"backend", "device"}`; a
  saved output that is gone falls back to automatic at start (logged).
- **Timing**: auto, exact or immediate, applied from the next audio block (`SharedTiming`, an
  atomic the callback reads). Saved as `"midi_timing"`; `--midi-timing` on `gui` wins over it.
- Switching instrument keeps all three.

Checked on the host with a throwaway build that picked by itself (no click tool): timing changed
live; ALSA "default" chosen (block 2048) and back to JACK; the Midi Through port chosen and back
to automatic (released, waiting for a keyboard); a missing output fell back to automatic; the
choices saved and used at the next start; the audio menu open over the keyboard (screenshot). Test:
`midi_hotplug.rs` switches between two virtual ports (held note released, new queue used). Since then
checked by hand with the mouse on Linux and real Windows.

## Playing the on-screen keyboard

Pressing a key with the mouse plays it at velocity 127; releasing the button, or sliding to
another key (a glissando), releases it. `keyboard::show` returns the key under the held pointer
(black keys lie over the white ones; unit test `the_mouse_finds_the_key_under_it`); the session
has a queue of its own for it (`Session::play`), made again when the audio output changes. The
key shows pressed at full velocity. Not recorded in the practice history (that is for the MIDI
keyboard). Checked by hand on the host (Linux).

The plugin tests (`crates/engine/tests/plugin.rs`) now run one at a time: with Dexed installed
(it sorts before Surge XT, so it became the test plugin) four instances on parallel threads
hung. The app only ever uses plugins from one thread.

## Metronome

`crates/engine/src/metronome.rs`. The clicks are made inside the audio callback, after the
plugin, so every beat lands on its exact sample whatever the block size or UI load (never UI
timers). The beat position is kept as a fractional frame count, so odd tempos do not drift.
Every click is the same. Three sounds, each two decaying sines starting at their peak: Tick
(1500 Hz, bright, 12 ms), Woodblock (820 Hz, hollow knock), Beep (1000 Hz, longer, fades within
about 0.2 s so it fits 300 BPM).

- `Metronome` (shared, atomics): on/off, BPM (20 to 300), volume (0 to 1, linear; default 0.6),
  sound, and `play_sample()` (one click now, metronome on or off, to try a sound).
- Window: in the status bar's right part, a metronome button (a drawn metronome icon, highlighted while it runs) and a BPM field (drag, scroll or
  type), for the feature shown (each keeps its own tempo, see "Falling notes"). Volume and sound are in the options window; changing either plays a sample click. Space starts and stops it where the feature has no runs. A Tap button (or T) sets the
  tempo from the average of the last 5 taps; a pause over 3.2 s starts a new count; the beat
  is not moved onto the taps (`TapTempo`). On purpose nothing more: the user wants no beats per bar,
  accents or beat LEDs (an earlier version had them).
- `onezan play --metronome BPM` and `onezan gui --metronome BPM` start it at that tempo.
- Checked: unit tests (beats on their sample for blocks of 64 to 4096 frames, no drift at 70
  BPM, off/on), and recordings of the system output: clicks exactly 500.0 ms apart at 120 BPM
  and 666.7 ms at 90, all the same level. A unit test checks the volume scales the click.
- Tempo, click volume and sound are saved between starts (see "Saved between starts").

## Scale fingering

`crates/music/src/fingering.rs`. Major, natural, harmonic and melodic minor in all twelve keys,
both hands, for any number of octaves, the traditional fingering. Each hand is stored as one
finger per scale degree plus the fingers that differ at the ends (the left hand's 5 on the bottom
root, the right hand's 5 on the top one, a different start finger). Melodic minor comes down as
natural minor, with its fingering.

Cross-checked against five sources; the tests hold their numbers verbatim and fail if the table
drifts. Every place we differ from one is listed in the test with the reason:

- pianoscales.org: major, natural and harmonic minor, one octave, all keys. All agree except
  G# harmonic minor's right hand start (it says 2 3; we use 3 4 like the next three sources).
- Hoffman Academy, Melodic Minor Scale Fingering Guide (PDF, two octaves, all keys). All agree
  except two end fingers: F# left hand top note (2; we keep 4 like the one-octave charts) and
  Bb right hand start (4; we use 2 like pianoscales.org and Greg Spero).
- Greg Spero (composition.gregspero.com/lessons/a3): natural minor and the melodic minor
  exceptions. All agree except C# melodic minor's right hand start (3 4; we use 2 3 like
  Hoffman).
- musicandhealth.co.uk: B, F# and C# major, two octaves. Agree except the left hand's top note
  of F# and Db (2; we keep 4 and 3).
- University of Miami chart (via cs.miami.edu/~burt): where the fourth finger falls in each key
  and type. All agree.

Settled by the sources against my first draft: G# harmonic minor's left hand is 3 2 1 4 3 2 1 3
(thumb on F##), not natural minor's 3 2 1 3 2 1 4 3. Hoffman's blog says natural and harmonic
minor share one fingering everywhere; three charts disagree for G#, so we follow them. Not
checked against the ABRSM books (not online).

A test also checks every scale, both directions, 1 to 4 octaves: the thumb only on white keys,
and the fingers only move by passing the thumb under (right hand up) or crossing over it.

## Chords

`crates/music/src/chords.rs`. A line between the bar and the keyboard names what is held: the
chord's symbol (C/E), its name (C major, first inversion) and its notes as played, spelled from
the root (E G# B, not E Ab B). Keys that make no chord show their names, and for two notes the
interval. Once the keys are up the last chord stays, dimmed. A chord held gets fingering badges on
its keys where the sources agree (below), in place of the scale's on those keys. Chord badges
are outlined (white circle, the hand's colour for ring and number), scale badges filled, so the
two stay apart while a scale is shown.

- **Naming**: every held pitch class is tried as the root against 20 chord types (major, minor,
  dim, aug, sus2, sus4, 7, maj7, m7, m7b5, dim7, 6, m6, mMaj7, 7sus4, add9, madd9, 9, maj9, m9).
  Sevenths and ninths also match without their fifth. Ties: the root in the bass wins (A C E G is
  Am7, C E G A is C6), then the full chord, then the simpler type. A bass other than the root
  gives a slash chord, named by its inversion.
- **Hands**: which hand plays is not guessed. Keys within an octave get both hands' fingerings
  (where agreed), stacked like the scale badges; wider, they are split at the biggest gap each
  hand can span, the lower part left hand. A lone bass note or an interval gets no badge.
- Checked in the VM through Midi Through (first version, before the table below): the chord
  line, the dimmed last chord, badges.

## Chord fingering

A table, not a rule, and deliberately incomplete: **a fingering is shown only where at least
two sources give one and none gives another.** There is no official standard for block chords:
the exam boards' books (ABRSM, Trinity, RCM) print broken chords and arpeggios, and teachers
differ. Covered: major and minor triads in close position, and the same with the bottom note
doubled an octave up (C E G C), each inversion. Nothing for diminished, augmented, seventh or
other chords, wider voicings, or a hand holding one note or an interval. The tests hold the
sources' numbers verbatim and work out from them what may be shown, so the table cannot drift
from them.

- "Piano Chords in Inversions", appendix 16.2 of a Salvation Army music manual
  (music.saconnects.org, an engraved score; read from the rendered pages): triads and four-note
  chords in all 24 keys, both hands, the same fingering in every key. Triads RH 135 125 124, LH
  531 531 521 (minor: 531 421 521); four notes RH 1235 1245 1235, LH 5321 5421 5321.
- musicandhealth.co.uk, a teacher's ABRSM-style syllabus: four-note broken chords key by key
  (C, D, A, E, Eb, Ab, Db, B, Bb, F# major; F, C, G, F#, C#, G#, B, Bb, Eb minor). RH 1235 1245,
  then 1245 (major) or 1235 (minor); the LH depends on the key: root position 5421 in C and all
  minors, 5321 in the other majors. Where it offers an alternative, its first choice counts.
- Hoffman Academy, "Chord Inversions" (chart and text: "all fingerings here use the third finger
  except first inversion on the right hand and second inversion on the left, which use finger
  2") and Piano with Lauren's chart: triads RH 135 125 135, LH 531 531 521.
- Yamaha, "Basic piano chords for beginners": major and minor root position 1 3 5.

Shown: triads RH root 135, 1st 125; LH root 531, 1st 531 (major only), 2nd 521. Four notes RH
root 1235, 1st 1245, 2nd 1235 (minor only); LH 1st 5421 (not D, A, E, F#, C#, G# minor), 2nd
5321, root 5321 (major, not C, F, G).

Left out because the sources differ: RH second inversion triad (135 Hoffman and Lauren / 124
Salvation Army; Strum&Key and Deviant Noise list both); LH first inversion minor triad (531 /
421); four notes RH second inversion major (1235 / 1245); LH root position minor (5321 / 5421)
and C major (5321 / 5421); LH first inversion F#, C#, G# minor (5421 / 5321). A key
musicandhealth does not cover counts only where it gives the same fingering in every key it
covers (so F and G major's LH root position, which varies there, is left out).

Also read and not used: Strum&Key and Deviant Noise (commercial pages; their triads agree with
Hoffman, with 124 as an alternative); seventh chords from Skoove (Cmaj7), vocalrangetest (C7
root only) and musicandhealth's dominant seventh broken chord (Eb7): different chord types, one
source each, and they disagree on inversions. Not reachable: the RCM and ABRSM books (not
online), Wheaton College's arpeggio handout and an Ontario open textbook (both refused the
download).

## Built-in piano

So the first start always makes sound. FreePats "Upright Piano KW" (2022-02-21), a Kawai upright,
SF2, stereo, two velocity layers, CC0 (public domain); played by `rustysynth` 1.3 (pure Rust,
MIT). The user compared three renders of the same phrase (this one in its small 10 MB version,
this one, and FreePats' YDP Grand, 118 MB, CC-BY) and chose this one.

- **Embedded, uncompressed** (the user's choice over zstd-compressed, 35 MB, unpacked in 0.2 s):
  one binary, nothing beside it. `build/fetch-piano.sh` downloads the official archive (checked
  against a pinned SHA-256), unpacks it (bsdtar or 7z) into `assets/piano/` (git-ignored, with its
  cc0.txt and readme.txt); `apps/onezan/build.rs` then embeds it with `include_bytes!` (cfg
  `onezan_piano`). Without it the program builds with a warning and has no built-in piano. Both
  release scripts fetch it first. Sizes: Windows exe 20 to 77 MB, zip 8 to 51 MB; Linux release
  binary 77 MB. Parsed the first time it is used (57 MB in memory then), once per run.
- **Engine**: `Instrument` (a `Plugin` or the `Piano`) replaces `Plugin` in `AudioOut::start`,
  `render_offline` and the session; `Voice` (a plugin `Processor` or a `PianoVoice`) in the
  callback. The piano renders up to each event's frame, so every event plays on its own sample,
  like a plugin. Notes, all controllers (sustain) and pitch bend; pressure is ignored. rustysynth's
  own reverb and chorus are on (its default; the renders the user liked had them).
- **When it plays**: `play built-in` (or its id `built-in-piano`), the instruments window (listed
  first), or the remembered choice. And as a stand-in when nothing was asked for and no plugin
  loads (none installed, or the first one fails): the report says why, the top area says so,
  and the stand-in is not saved as the choice (`Session::is_fallback`), so a plugin installed
  later is used. A plugin asked for by name that fails is still an error. No sound is saved for
  it (no state). `list` shows it.
- Checked: engine tests (`tests/piano.rs`: a note sounds from its frame, a released note dies
  away, the pedal holds then releases; skipped without the file); with all plugin folders hidden
  (`bwrap --tmpfs /usr/lib/vst3 --tmpfs ~/.vst3`): `play --demo` falls back and is heard (system
  output recorded with `pw-record`), the window shows it, and the settings keep no instrument;
  `render built-in` on Linux and under Wine (the Windows release exe); the Linux container build;
  building without the file (warning), and with it again (the folder is watched too, as a file
  put back keeps its old time).

**Volume**: the built-in piano's page (in place of a
plugin's window: `piano_page`) shows a drawn upright piano (`upright_piano`: outlines in the
text's grey, faint fills, no background; both themes), its name and credit, and a volume slider,
(first in Options; moved here by the user's choice), 0 to 200 % of the SoundFont's own level (100 % is how it sounded before), through rustysynth's
master volume, shared with the voice as an atomic and applied from the next block. Saved as
`piano_volume` (left out at 100 %); kept while a plugin plays and applied again when the piano
comes back. Test: `tests/piano.rs` (half volume, half the level; 0 silent; clamped).

**Appearance**: Options has Dark (the default, the user's
choice) or Light, applied at once with `ctx.set_theme` and saved as `"theme": "light"` (left out
for dark). It no longer follows the system's setting. The button styling (`style_buttons`)
covers both themes. **Light is paper, not screen white** (the user's call, 2026-12-02: easy on
the eyes): the notes area (falling notes, the staff, the strips, the results card) on a warm
off-white with brown-grey ink, and the widgets' panels, windows, fields and buttons in matching
warm tones (`palette::paper_widgets`); selection a soft blue. Its green, amber and red are
deeper than the dark theme's, which are too faint on paper. Every colour onezan paints itself
comes from `palette.rs` (`DARK`, `LIGHT`); the dark theme looks as before. The piano keys keep
their own colours in both; the feature button's violet works on both.

## Falling notes

The user's idea: use the space the plugin's editor takes for the "falling notes" way of learning
a piece, as piano videos and games show it, mainly to learn songs from MIDI files. The bar's
feature button (`mode_button`: filled violet, with a drawn icon and ⏷, right after the pedal
light) names what onezan is for now and opens a menu of its features (`feature_menu`, the user's
call, 2026-12-02): **Learn a song**, **Learn scales**, **Learn sight reading**, **Free play**
(the notes view, falling-notes icon), and **Edit instrument** (the instrument's window, sliders
icon). The button is in the bar's left part, which is cut off first when the window is narrow.
The editor is hidden, not closed (X11 unmap / `ShowWindow(SW_HIDE)`), while a feature shows. In
the notes view the bar and the chord line move to the top, so the notes fall straight onto the
keys.

**Features are modules** (`features/`, the user's call, 2026-12-02: "cleanliness and intent",
removing a feature easy, and a new one getting the shared controls right on its own). Each
feature (`song.rs`, `scales.rs`, `sight_reading.rs`, `free.rs`) keeps all of its state, its
windows and its settings section (`features` in settings.json, by id; `feature` names the one
shown), and implements the `Feature` trait. The shell (`gui.rs`: the bar, the keyboard, the
chord line, the instrument and its editor, Options) knows none of them by name: it holds them in
`features::all()`'s order and asks the one shown. **Edit instrument is not a feature** but the
shell showing the editor over the feature, which goes on behind it ("Edit instrument · Learn a
song ▶ 3/20"). Switching features leaves the old one (its run stops; sight reading's trainer
goes, and starts from the history when entered again) and enters the new one. Each shared
control follows one rule:

- **Tempo** (BPM, Tap, T, the metronome button): each feature with `tempo()` keeps its own; the
  metronome takes it when the feature is entered, and the feature keeps what the metronome is set
  to (not during the calibration). A song's tempo no longer carries into sight reading. Opening
  a song sets the song's tempo to the file's.
- **The metronome button** only starts and stops the metronome (the user's call, 2026-12-02,
  reversing the earlier one below). Switching it off while playing along stops the run.
- **Start, Space, Wait for me, Play the notes, the score**: there when the feature has runs
  (`practice()`; the shared machinery is `features::Practice`). Space starts and stops the run;
  without runs (free play), or behind the editor with none going, it starts and stops the
  metronome.
- **Falling notes or Staff**: there when the feature has `view()`; each feature keeps its own.
  Sight reading is always the staff.
- **The fingering on the keys**: `fingering()`. Scales shows its scale's; a song its key's when
  its key button is on; sight reading and free play none. The practice history counts the notes
  for the scale shown.
- **A dropped file**: opened by the first feature that `opens()` it (songs: .mid, .midi, .kar),
  which is then shown.

Older settings (one `scale`, `wait`, `staff`, `song`, `learn`, `free_play` ... for all) are read
once to start each feature as it was left, and never written again (`Settings`, the
`skip_serializing` fields).

Free play judges nothing: no runs, and the notes count for no scale. It writes down what is
played (`free_play::Take`, the user's call, 2026-12-02): a clock runs at its tempo (whether the
metronome clicks or not; Space switches it), the falling notes turn around and **rise** from the
keys at that tempo's speed, each as long as it was held (`waterfall::draw` with `rising`), and
the staff writes each note, or each chord (struck within 80 ms), as the next **quarter note** on
the grand staff (`Song::grand`), in C major's spelling. No rests or other lengths yet: a pause is
not written. Clear starts again; entering free play starts empty. Learn a song without a song
says "Open a song"; opening or dropping a MIDI file switches to it.

- **Falling notes or Staff** (the controls row; `view` in the feature's settings): the same song
  and run, drawn as falling notes or in notation (see "The staff"). Never both.
- **What falls**: in Learn a song, a song opened with "Open song…" (rfd, through the desktop
  portal on Linux; the dialog runs on its own thread) or dropped on the window; "Close" by its
  name leaves none. In Learn scales, the scale chosen (its Scale button in the controls row), two
  octaves hands together up and down, a note per beat, with its fingering on each note. The
  song's file, the view and Wait for me are saved in the feature's settings; a song that no
  longer reads is dropped with the reason shown.
- **MIDI files** (`Song::from_midi`, the `midly` crate, MIT/Apache, without its rayon feature):
  every channel but drums; beats from the file's ticks (a quarter note is a beat); tempo changes
  are not followed, and the first tempo becomes the metronome's when a song is opened. Hands: a
  part per channel of each track; the names (track and instrument: left/LH/bass/links, right/RH/
  treble/melody/rechts) decide, else each part goes to the hand of the highest or the lowest
  part, whichever its average pitch is nearer. One part holding both hands is split note by note
  (`hands.rs`): the notes struck together are divided between the hands, costed by reach (an
  octave easily, a tenth at most, five fingers), how far each hand moves (the left hand's leaps
  cost less), playing while holding, the hands crossing, the tune on top and the bass below, and
  a little each hand's usual place; a beam search keeps the 24 cheapest readings, so a choice
  that costs later loses. Tested on hand-made cases (a tune dipping under middle C, a bass line
  climbing over it, a waltz); 20,000 notes take about 0.2 s. No fingers for songs.
- **Practise one hand** (`Song::only`; the song row's "Practise:" menu, saved as `hand`): both
  hands, or the right or the left alone. The other hand's notes are drawn faint (falling and on
  the staff), are not waited for, missed or scored, and the app plays them through the
  instrument whether or not Play the notes is on. Changing it stops the run.
- **Play along** (default): Start (or Space in this view) switches the metronome on, counts in four
  beats, and the notes reach the line on the clicks. The metronome publishes its beat position
  from the audio callback (`Metronome::beat_now`, a sequence lock; the block is heard about one
  block after the callback), so drawing follows the clicks, not a UI timer. A note counts when
  played within 0.15 s of its beat (at most 0.45 beat); late ones turn grey. Score and streak in
  the strip, a summary at the end.
- **Click on or off**: with a song open, its row's "Click" switch says whether the metronome
  is heard while playing along: it keeps the time either way. Unheard, it keeps the time
  (`Metronome::set_silent`: the beat still counts), only while a run plays along; elsewhere the
  click is never silenced. Saved as the song's `silent`. Set before the run switches the
  metronome on, or its first click sounded (found by recording). Checked by recording: clicks on
  every beat with it, silence without. (History: first this switch; then the user wanted the
  bar's metronome button to switch the click in the notes view; on 2026-12-02 the user chose one
  meaning for that button, so the switch is back.)
- **The scale belongs to Learn scales** (the user's call, 2026-12-02, reversing the earlier "the
  scale is not part of the notes view": the bar's Scale button showed its fingering in every
  feature, and the exercise's hands and octaves changed it unseen). The Scale button and the
  scales window are in Learn scales' controls row. A song shows its key's fingering with its key
  button; sight reading and free play show none.
- **The run goes on behind the instrument's window**: the feature is moved on every frame
  whichever is shown (`Feature::tick`), so you can switch to the plugin's window and change its
  sound while the song keeps playing (and judging the keys, and the app's notes sounding). The
  bar's button then reads "Edit instrument · Learn a song ▶ 3/20"; Space stops the run. Checked
  in a throwaway build: switched views 2 s into a run, the recorded output kept a note on every
  beat. The window repaints every frame while a run goes, also with the editor shown.
- **Note names** on the falling notes, at the bottom (above the finger for a scale): a scale's
  notes are spelled by degree (`Scale::letter`: F# major's seventh is E#, Db major has Gb), a
  song's by the MIDI file's first key signature (flats or sharps; `chords::letter_of`), without
  one the usual names (Db Eb F# Ab Bb). Written with # and b like the chord line. Tests in
  `crates/music/src/song.rs`.
- **The song's key** next to its name ("C major", dimmed), when the file gives one: its first
  key signature (`Song::key`, `Key::name`). Optional in MIDI files: notation programs write it,
  recordings and DAW exports often not (or a default C major that may be wrong); nothing is shown
  then. Not guessed from the notes (possible later). Key changes later in a song are not shown.
  The key is a toggle button: a click selects its scale (`Key::scale`: major, or natural minor),
  shown on the keys as any scale chosen in the bar; it is lit while that scale is selected, and
  a click then clears the scale.
- **Wait for me**: no metronome; the notes stop at the line until the chord there is played.
- **Play the notes** (a switch, like "Wait for me"; off by default, saved as `play_notes`; for fun, the point is to hear what you
  play): the app plays the falling notes through the instrument as they reach the line (channel 0,
  the file's velocity; scales at 80), and the keyboard shows them pressed. Sent from the frame
  loop, so within a frame of the beat, not sample-exact. Not judged as the user's playing; stopped
  notes are released. Checked: keys pressed at the line (screenshot) and sound on every beat after the count-in
  (system output recorded with `pw-record -P stream.capture.sink=true`). It sounds only while a
  run goes (Start or Space): as a highlighted button it looked like it would play by itself.
- Checked in a throwaway build on the host (screenshots, notes through Midi Through): song and
  scale views, count-in, hits, misses, wrong-key flash, waiting. Space sent with `wtype` does not
  reach the XWayland window, so keys and buttons need checking by hand (RELEASE.md).


## The staff

The notes view's other way to show a song (`staff::draw`), the start of reading music in
onezan (ROADMAP.md, "Notation and sight reading").

- **A page, not a scroll** (the user's call, 2026-12-01: closest to reading real music). The
  music is set in lines (systems) of whole bars, each starting with a brace, its clefs (the ones
  in force there) and key signature, filled from the left (`staff::lines`) and stretched to the
  width (at most 1.8 times; the last line not). Two lines show when they fit at a staff space of
  7.5 points or more (else one, as large as fits). The page turns a line at a time
  (`staff::shown_systems`): moving on to the second line, the first is replaced by the third, so
  the line being read never moves and the next one is always there to read ahead. A blue cursor
  marks the song's beat in the line being read: the same clock as the falling notes, so play
  along and wait work the same. The song's `breaks` start a line early (the trainer's phrases);
  its `keys` change the key at a line's start. A double bar ends the song (not the trainer's,
which has no end: `Song::endless`). When every line shown is short (the trainer's phrases),
they are centred as a block; when one fills the width nothing moves.
- **Waiting, on the staff** (`Run::ahead`): the next note can be played however far ahead of
  the tempo, and the cursor jumps to the note after it: a reader's place, not a playhead. With
  falling notes a note must have come within a beat of the keys, as before.
- **Staves**: the grand staff (right hand treble, left hand bass), or one staff when only one
  hand plays. Messages (start, count-in) go in a strip above the page, not over the music.
- **Pitch only**: black noteheads without stems, placed across by their beat (spaced so the two
  closest notes are 3.2 staff spaces apart). No note lengths, beams or rests yet. Bars are four
  beats, drawn halfway between notes.
- **Spelling**: each note is written with its letter (`Note::letter`: the scale's degree, or
  from a file's key signature), so B# sits on B's place (`Pitch`). Key signature: the scale's,
  or the file's first (none: C major). An accidental is written where a note differs from what
  its place on its staff reads as by then (the signature, or an accidental earlier in the bar,
  same staff and octave); a natural sign cancels (`staff::heads`).
- **Clef changes**, as printed music does when a hand stays far from its staff: the left hand
  changes to the treble clef from E4 up, back to the bass clef from A3 down (each two ledger
  lines off the staff), but only when its next three notes stay on the new clef's side; one
  note out of range keeps its ledger lines. A staff starts in the clef its first notes need.
  The change is a small clef before the note, before the bar line when it starts a bar, with
  room made for it; a change at a line's start is the line's clef, with a small warning clef
  at the end of the line before. The right hand going low works the same way.
  Very high notes keep their ledger lines (8va is not drawn).
- **Seconds** in a chord: the upper note moves right. Ledger lines reach 0.4 space past the head.
- **Fingers**: above the treble staff for the right hand, below the bass staff for the left.
- **Colours** (the theme's `palette`): the notes area's background; a note turns green when played on time, red
  when missed, amber when it was hit after a wrong first key (waiting).
- Sizes from Bravura's metadata (engraving defaults), the staff space fitted to the area's
  height (5 to 16 points).
## Sight reading

The trainer (`crates/music/src/reading.rs`; plan in ROADMAP.md, research in docs/research/sight-reading.md).
"Learn sight reading" on the feature button switches it on (remembered); it always uses the staff,
the keyboard shows no scale, and the scale and song controls are hidden.

- **What is tracked**: items, a note on its staff as the key writes it (`Item`), graded apart
  on each **layer** (`Layer`): how it was come to, by the size of the move into it (up and down
  alike): after a step or the same note, a 3rd, a 4th, a 5th, a 6th or more, or as a line's
  first note. A note right after a step may only be the direction followed; a larger move asks
  which note it is, and as a first note there is nothing to go by (the user's point,
  2026-12-06: secure after steps is not secure; seen in the history too, 98% right after a step,
  84% as a first note). The layer is worked out from the order of a phrase's attempts, so the
  history needs nothing new. Each note on each layer keeps its last 16 attempts (`Stats`): first
  key right or not, and the time to it (waiting) or whether on time (playing along); a wait over
  10 s is a pause, its time left out. Secure: at least 6 attempts, 14 of the last 16 right
  (87.5%), median time at most 1.5 s (no times, played along: on time is fast enough). The strength bar is right share ×
  speed × attempts-so-far (up to 6); how much an item needs practice is one minus that, plus
  0.5 when it is due.
- **What a step is passed on** (`Trainer::gate`): every note of the step secure on the layer
  the step teaches: after a step at first, after a 3rd once skips come in, after a 5th at 5ths,
  or as large a move as the step's other notes allow (in C position only C and G are a 5th
  apart: D and F are passed on 4ths, E on 3rds). The first-note layer passes nothing; it is
  shown and phrases start on a note weak there more often.
- **Spaced repetition**: per note and layer, boxes of 0, 2, 10, 60 minutes, 1, 3 and 7 days. A
  good answer once due moves it up a box (more good answers in the same sitting do not: they
  are one review); a wrong or slow one drops it two boxes, due at once.
- **Lessons** (`LESSONS`, 15, method-book order: right hand C position steps then skips, left
  hand, G and F positions, 4ths and 5ths, the whole staff, ledger lines, keys). A lesson's notes
  come in one at a time (`unlocks`), each once all so far are secure; "New note: F4" says so.
- **Phrases**: two bars of four notes, generated to read like music (`generate`: one hand
  position, mostly steps, some skips, a motif now and then, ending on the key note), never one
  of the last 50 again. Review: up to 30% come from earlier lessons, but only those with a
  note due for review or gone weak (a lesson known well stays away until its review time), and
  none while a new lesson is at its first step. A review line is marked "Review: ..." in the
  music's upper left. Weak and due notes are picked more, by layer: the next note is weighted by
  how much it needs practice on the layer the move to it would be (a note weak after a 3rd comes
  after a 3rd more), the first note by its first-note layer (mostly the key note or its chord,
  other notes a quarter as often). A move the step still waits for (F after a 3rd, from D)
  comes up only when the line is on the note before, so a note leading into one is picked a
  little more too (`LEAD_IN`; at the step itself only, not after a step): seen 2026-12-06, D→F
  came in about a quarter of the lines and the skips step waited on it for 50 lines; now about
  half while it is weak, fading as it gets stronger, so it stays part of ordinary lines and
  never turns into a drill (the user's point: secure in any context, without the player
  noticing "ah, we are doing this now"). A note just come in appears at least twice
  until it has three attempts. In a five-finger position lesson the first note shows its finger
  (as exam tests print it) until that note is secure; the rest follow from the position, which
  the music's upper left names (`Lesson::hand_position`). Beyond one position, no fingering.
- **A lesson's end**: when its last step is secure the run stops there (`Session::lesson_done`):
  "Lesson done!" with confetti for a few seconds, then a card for the next lesson (its name and
  hand position) over its first page, two phrases of the new lesson only. Space or any key
  starts it; until then nothing starts by itself, also when waiting.
- **The session** (`Session`): two phrases on the page, a line each; a new one is added as one
  starts, and finished ones go two at a time, so the lines keep their places (half-page turns).
  A phrase is judged when the player moves past it, its attempts recorded in the practice
  history (`readings` table) and summed up above the music ("7 of 8 right first time, 0.8 s a
  note"). Everything is replayed from the history at start (`Trainer::new`), so a better rule
  later applies to the past too.
- **Names falling**: each note the player gets past drops its name (no octave, named as chosen in
  Options) from its head, in the colour the head takes: green, amber after a wrong key, red when
  missed (`note_names.rs`). Only once the note is judged, so it confirms the reading and gives
  nothing away; it drifts right, the way the music is read. On by default;
  Options, Sight reading, switches it off (`Settings::falling_names`, each profile its own: the user
  finds the names fine but does not use them, 2026-12-11). Scales and songs on the staff
  do not have it (`Stage::names`).
- **Waiting** ("Wait for me"): the run starts by itself and waits at each note. The first note
  of a run is not timed (that time is getting ready, not reading).
- **Playing along** (the metronome): Space starts it with a count-in. A phrase that goes by with
  no key struck at all is not recorded and stops the run ("a line went by unplayed"): the
  player is away, not wrong. A run started after one stopped part-way starts on new phrases.
- **The progress window** ("Progress" in sight reading's controls row, shown only while sight
  reading is; `Trainer::report`,
  `reading_view.rs`): the step and what comes next, with each note of the step still short of
  secure on the step's layer and the rule it is short of ("E4 after a 3rd: 3 of 6 tries"); a
  grid of every note against every layer read, a bar each, the cells the step waits for framed;
  a table of what the step waits for with each rule met (green) or not (amber), the strength
  bar, when it is due for review and its box, and how much phrases pick it (everything else
  read in a table folded away); the way through the lessons with the steps
  reached (hover: when); a row a day from the history (`progress::reading_days`); and the rules
  in words with the numbers the code uses.
- **Resetting a lesson** (developers only: `ONEZAN_DEV=1` in the environment, any build): the
  progress window's way through the lessons has a "Reset…" menu at each lesson reached. It moves
  everything read since the lesson began (later lessons and reviews too) from `readings` to
  `readings_reset` in the history file, and the trainer replays the rest
  (`Trainer::last_phrase_before`). Not translated, on purpose.
- **On the beat** (being tried, 2026-12-03; `Beat`): a lesson's last step plays its notes with
  the click (research section 10.3: waiting for new material, the click once it is secure).
  When it begins the run stops on a card ("Now on the beat"), "Wait for me" goes off and the
  metronome is set: a beat twice the median time a note took waiting, down to a marking,
  between 40 and 72 (at first 1.25 times and up to 100: a player reading 0.5 s a note got 96 and
  kept up with half the notes, 2026-12-06; waiting, the next note is read while this one is
  played, so the waiting time flatters). Two good lines in a row (7 of 8 on time) move the click up a marking, two
  missed lines down one; two good lines two markings above the start finish the lesson ("Wait
  for me" back on). Only lines of the lesson played with the click count. The upper left shows
  the tempo, the goal and the lines in a row. Nothing new is stored: the tempo follows from the
  history when it is replayed. A history from before this step existed, which went on to a
  later lesson's notes while waiting, keeps that lesson done. The player can still change "Wait for me" or the tempo; a tempo
  set by hand stays until the trainer moves it.

## Keeping the screen on

Playing a MIDI keyboard is no input the desktop sees, so its screensaver, lock or idle suspend
would come on mid-practice. `awake.rs` keeps the screen on while onezan is played: a note in
the last 10 minutes, or the metronome or a run going; left open and untouched, the screen
sleeps as usual (a frame is asked for when the 10 minutes run out, so the request is let go
then). Two requests, each taken where the desktop answers it, a warning logged once when
neither is:

- The `keepawake` crate: on Linux the desktop's `org.freedesktop.ScreenSaver` inhibit (KDE,
  GNOME, hypridle) and logind's idle lock; on Windows the display-required power request.
- On Linux, a Wayland idle inhibitor (`wayland_idle.rs`). onezan's window is X11 (plugin editors
  embed only there) and XWayland (24.1) passes no idle inhibit on, so onezan opens a Wayland
  connection of its own: a 1x1 transparent overlay (layer shell, no input) with an inhibitor on
  it. The current Omarchy shell (quickshell, no hypridle) heeds only this, as sway with swayidle
  does; it has no ScreenSaver service, so D-Bus said "The name is not activatable" (the user,
  2026-12-10). The inhibitor is made after the surface is shown: Hyprland 0.56 ignores one made
  on a surface not yet mapped. Checked on Hyprland with a 2 s `ext-idle-notify` watch that heeds
  inhibitors: idle without onezan, not idle with the metronome on, idle again once it is off.

Taking and releasing them can block (D-Bus), so a thread of its own does that, and it answers
the Wayland connection every 5 s while held.

## Languages and note names

- **The UI's text** is in Project Fluent files, `apps/onezan/i18n/<lang>.ftl` (English and
  German), built into the binary (`include_str!`); nothing is fetched or machine-translated.
  `i18n.rs` looks a message up by id with `tr!("id", var = value)`; ids are always literals.
  Grammar that changes with a number or a word lives in the `.ftl` files (plurals; German minor
  keys in lower case, "fis-Moll", from a `$lower` variable English does not use). Decimals go
  in as text written the language's way (`i18n::dec`: "1,5" in German), because Fluent's number
  options only pad and do not round. A missing message falls back to English, then to the id.
- **Tests keep the languages whole**: every message in every file; every id the code uses
  (the test scans the sources for `tr!(`) exists, with only variables the code passes, each
  passed variable used by some language; no message unused; every message formats without
  errors with numbers and text.
- **The choice**: the profile's `language` ("en", "de"); missing, the system's
  (`sys-locale`), else English. Applied at start, on a profile switch and at once from the
  Options window. In tests the language and naming are per thread, so a test can switch them.
- **Note names** (`names.rs`), a setting of their own (`note_names`): ABC (English: B, Bb, F#),
  AHC (German: H, B, Fis, Es, As) or Do Re Mi (fixed do: Si, Sib, Fa#); missing, the
  language's (English ABC, German AHC). Octaves stay numbers (C4, Fis4, Do4). Keys, scales,
  chords ("H7/Dis", "H-Dominantseptakkord, 1. Umkehrung"), intervals, the sight-reading lessons
  ("Rechte Hand, C-Lage"), layers and moves are all named there.
- **The music crate gives values, not sentences**: spelled notes (`chords::Spelled`: letter
  and alteration), a chord's root, kind, bass and inversion, the trainer's news (`News`) and line
  summary (`Summary`), a step's additions (`Adds`), a lesson's five-finger position, the results
  card's gauges by `Measure`, MIDI errors as `MidiError`. The English names it keeps
  (`Scale::name`, `Hands::name`, `Item::id`, `Lesson::name`) are ids: the history and settings
  store them, and a test checks that the English UI writes scales and lessons exactly as those
  ids. It stays without the translation crates (build/check.sh's boundary).
- **Not translated yet**: the device report's reasons (why an audio output, MIDI port or
  plugin was picked: shown on hover and printed at start, partly from the engine crate), the
  command line, window titles and the log.

## Saved between starts

Everything is best effort: what is missing, damaged or no longer works gives way to the
automatic choice or the default, and the app always starts. Checked in the VM with each case
made on purpose; the startup report's plugin line says what happened.

- **Settings** (`settings.rs`): `~/.config/onezan/settings.json` (`%APPDATA%\onezan` on Windows),
  JSON by the user's choice (`serde_json`). Tempo, click volume and sound, the scale shown, window
  size, the instrument (plugin class id) and MIDI keyboard (port name without its ALSA address)
  used last time. Every key optional, unknown keys ignored; an unreadable file is moved to
  `settings.json.broken`. Saved one second after a change (a drag saves once) and on quit,
  written to a temporary file and renamed. `--metronome BPM` wins over the saved tempo; a plugin
  or `--midi` given on the command line wins over the remembered ones. A saved window size turns
  off fitting the window to the editor at the first frame. Once the screen's size is known, a
  window bigger than the screen (the default 1200 × 760 on a small screen, a size saved on a
  bigger one, or an editor's size) is made to fit, leaving room for the task bar, and moved to
  the top, centred (`fit_on_screen`). `play` (no window) uses no settings
  except the instrument's sound.
- **Profiles** (`profiles.rs`, `settings::Files`): people sharing a computer each have their own
  practice history, their own instrument and their own settings for practising: each feature's
  section (scale, song, sight reading, tempo), the metronome, the theme, the tips done, the notes
  view; the instrument with its sound (one may practise on a vintage piano, another on a synth;
  even one plugin keeps a sound per profile), the built-in piano's volume, the starred
  instruments. What belongs to the computer is shared: audio output, MIDI keyboard and timing, the
  timing calibration, the window's size. The list is
  `profiles.json` in the config folder (`current`, `list` of `id` and `name`). The first profile,
  `main`, keeps the files where they always were (`settings.json`, `progress.sqlite`), so an
  existing install moves nothing and an older onezan still reads them; without the list there is
  just `main`, named after the login ("philipp": "Philipp"). Other profiles are numbered
  folders: `profiles/<id>/settings.json` under the config folder (only the personal keys),
  `profiles/<id>/progress.sqlite` and `profiles/<id>/instruments/` (the saved sounds) under the
  data folder. A new profile gets the automatic choice of instrument, as a first start does. `settings.json` always holds the shared
  keys, so saving another profile writes its personal part to its own file and the shared part
  into `settings.json`, leaving the first profile's personal keys there alone. A new profile
  starts from the defaults (C major, 100 BPM, the tips again). Options, "Profiles": add (switches
  to it), rename, delete (not `main`, not the one in use; after a confirmation; its folders are
  moved aside as `<id>.deleted-<time>`, not removed). With two or more, the bar's right end has
  the name of the one in use, a menu to switch. A switch stops the feature's run and a
  calibration, saves, then loads the other's settings, starts its recorder (the keyboard's note
  listener is set once, so it forwards to whichever recorder is in a slot, `NoteSink`) and gives
  the metronome its volume and click (the defaults when never set). The instrument is started
  again as a switch of instrument does (`restart_instrument`): the sound is saved for the one
  before (the session knows its profile), then the other's instrument loads with their sound.
  onezan starts with the profile used last. `onezan play` uses the first profile's sounds.
- **Fallbacks**: a remembered instrument that fails to load → the first instrument. A remembered
  keyboard that is not plugged in → the automatic choice (not waited for). A saved audio output
  that is gone → automatic.
- **Instrument's sound** (`instrument_state.rs`, `Plugin::state`/`set_state`, `stream.rs`):
  `~/.local/share/onezan/instruments/<class id>.state` (another profile's: under
  `profiles/<id>/`), the component's and controller's state.
  Saved on quit (window only), restored right after loading, in the SDK hosts' order (component,
  `setComponentState`, controller). Loading also gives the controller the component's state now.
  A damaged or refused file is moved aside (`.broken`, `.refused`); a marker file around the
  restore makes the next start skip a state the plugin crashed on (`.crashed`). Test: Surge XT's
  patch renamed in the saved bytes comes back after restoring (`crates/engine/tests/plugin.rs`).
- **Practice history** (`progress.rs`): `~/.local/share/onezan/progress.sqlite` (`rusqlite`,
  bundled SQLite), table `notes(t_ms, key, velocity, scale)`, every note press and release with
  the scale selected then (NULL: none). Fed by `Keys::set_note_listener` on the MIDI thread; a
  thread writes batches every 2 s, on a scale change and on quit (the quit waits for it). WAL, so
  the window reads while it writes. Practice time = gaps between presses added up, gaps over 15 s
  (`PAUSE`) left out; worked out when read, so it can change later. A damaged file is moved
  aside and a new one started.
- **Scales window**: Learn scales' "Scale: ..." button opens it (an OS window of its own, like
  the options; shown only while Learn scales is). All 48 scales with time spent and last played,
  ordered by learning order or by name (alphabetical); click to choose one, "No scale" to clear.
  A star per row marks favorites: they are listed first, under "Favorites", and kept in the
  feature's settings as `favorites` (by name). Re-reads the history every 3 s while open.
- **Buttons**: every button has a lighter fill and a visible border (brighter on hover, darker
  pressed).
- **On/off switches** have one look, `widgets::toggle` (no checkboxes, not egui's frameless
  `toggle_value`): a button filled in a strong blue while on (`Palette::switch_on`). The user,
  2026-12-10: egui's selected fill did not show the state, and a tick box inside the button
  looked ugly. The metronome, Wait for me, Play the notes, Click, Fingering.
- **Buttons that open a window** are not switches (the user, 2026-12-10): Instrument, Options,
  Scale, Progress are plain buttons (`widgets::window_button`); a click opens the window, or
  brings it to the front when open. The window's own close button closes it.
- A choice of a few, side by side, is `widgets::segmented` (the view, the scales' order); of
  many, a menu.

## Windows: a GUI program

`#![windows_subsystem = "windows"]`: started from Explorer or a shortcut, no console window
opens. `src/console.rs`: started from a terminal, the app attaches to it (`AttachConsole`), so
the report and the command-line commands print there; a command-line command with nowhere to
write (started from Explorer) opens a console of its own; redirected output (`> file`) is left
alone. A GUI program does not make cmd/PowerShell wait: the prompt comes back at once, and the
terminal competes for the keyboard (`play`'s "press Enter"; Ctrl+C works). Checked under Wine:
subsystem 2 (GUI) in the PE header; `list` into the terminal and into a file; `wine start
onezan.exe` opens only the window; `wine start onezan.exe play --demo` opens a console with the
report.

## Windows checks under Wine

`.cargo/config.toml` makes Wine the runner for `x86_64-pc-windows-gnu`, with its prefix in
`target/wine-prefix` (not `~/.wine`). Needs `wine` and `mingw-w64-gcc` (Arch packages).

    cargo test --target x86_64-pc-windows-gnu --workspace   # about a minute the first time

All tests pass as Windows binaries. Linux-only ones are left out (the editor's run loop, the
virtual MIDI port). Surge XT 1.3.4 for Windows is installed in the prefix (its official installer,
run with `/VERYSILENT`), so the plugin tests run there for real: Windows module loading
(`InitDll`, bundle layout), processing, the sustain pedal and restoring a saved state all pass.
Without it in the prefix (a fresh `target/`), they skip.

Found this way: on Windows the class id is kept in COM's GUID byte order, so the same plugin
printed a different id than on Linux. Ids are now printed in the SDK's canonical order
everywhere (`util::class_id_string`), as other hosts and `.vstpreset` files show them. A test checks the
settings and data folders are `%APPDATA%\onezan` there. The app itself runs under Wine
(`wine target/x86_64-pc-windows-gnu/debug/onezan.exe`): the window, the Windows plugin folders,
no MIDI ports (Wine passes none through by default), and the plugin's editor embedded (see
"The plugin editor"). Wine is not Windows: real audio, MIDI,
latency and the editor need a Windows PC (see RELEASE.md).

## Linux release build

`build/linux-release.sh` builds in an Ubuntu 20.04 container (`build/linux.Dockerfile`), with
rootless Podman (preferred: no root, no daemon, no docker group; the user's choice) or Docker.
Ubuntu 20.04 was the user's choice for the widest reach without going ancient; it beats Debian
11 (same glibc) because its package archive stays online during extended support (to 2030).
Result: needs glibc 2.30+, links only libc/libm/libdl/libpthread/libgcc_s and libasound.so.2;
GL, X11/Wayland and JACK are loaded at runtime. Checked: the binary renders and opens the window
on Arch. First build about 2 minutes; crates are cached in `target/container-cargo-home`.

## Windows release zip

`build/windows-release.sh [DIR]` cross-builds with MinGW (no container: the exe links only to
Windows' own DLLs, including the Universal C Runtime, `api-ms-win-crt-*`, part of Windows 10+),
strips it (27 to 20 MB), and zips it with README.md and LICENSE as
`target/windows-release/onezan-VERSION-COMMIT-windows-x64.zip` (about 8 MB); with DIR it copies
the zip there. It fails if the exe would need a MinGW runtime DLL (libgcc, libstdc++,
libwinpthread). Uncommitted changes make the name `COMMIT-dirty`. The release zips have been run
on real Windows by the user.

## Lints

Strict clippy, from https://www.namtao.com/rust/ ("Strict lints"): `[workspace.lints.clippy]` in the
root Cargo.toml (pedantic + nursery denied, plus the panic lints: unwrap/expect/indexing/
arithmetic/`as`/...), each crate opts in with `[lints] workspace = true`, and `clippy.toml` allows
unwrap/expect/panic/indexing in tests. `cargo clippy --all-targets` is clean on Linux.

- VST3 enum constants go through `util::venum` (checked `try_from`): they are `c_uint` on Linux
  and `c_int` on Windows, so `as` would be wrong on one of them. Counts go through `util::int32`.
- Two justified `#[expect]`s: `Module::load` keeps the cache locked on purpose
  (`significant_drop_tightening`), and `unsafe impl Send for Processor` (`non_send_fields_in_send_ty`).
- Also clean on Windows: `cargo clippy --target x86_64-pc-windows-gnu --all-targets`.
- `rustfmt.toml` sets `max_width = 120`; the code is formatted with it.

## Known gaps and shortcuts in the code

- Live MIDI is stamped with `Instant::now()` when midir's callback runs, not with the driver's
  timestamp (midir's is on another clock, and differs per platform). Good to well under 1 ms.
- `restartComponent` and `performEdit` from the plugin are ignored.
- Plugins run in our own process, so a plugin crash takes the app down. One that crashes while
  it is scanned, loaded or opens its editor is skipped at the next start (see "Plugins that
  crash onezan"); a crash while it plays is not caught.
- macOS module loading is not implemented (not a target).

## Reference code (consulted, not dependencies)

All of these use `vst3` 0.3 and are licensed compatibly with GPL-3:

- **transit**, https://github.com/transit-audio/transit (Apache-2.0). `crates/vst3-host/src/ffi/` holds
  `module.rs` (loading, entry points), `instance.rs` (set-up, `process`), `events.rs`,
  `host_context.rs`, `host_objects.rs` (IMessage, IAttributeList, MemoryStream/IBStream),
  `view.rs` and `run_loop.rs` (the editor window and the Linux IRunLoop).
- **suhina**, https://github.com/suhina-daw/suhina-daw (GPL-3.0). `crates/plugin-host` uses
  clack-host and vst3, and runs plugins out of process.
- Maolan (BSD-2), Lemon Studio (GPL-3), tripplyons/daw (MIT).
- Gridline (C++, GPL-3) has its own hosting code on Steinberg's raw headers. Not reusable from Rust.

Not kept in this repo; clone them when needed.
