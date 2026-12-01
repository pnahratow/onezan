# onezan: status

Last updated: 2026-12-02. Read this first when resuming.

## Handoff (2026-12-02, mid-work)

Work stopped in the middle of step 4 (the sight-reading trainer). State:

- **Done and committed**: the staff renderer as a page (lines of bars, half-page turns,
  clef changes, warning clefs); scale exercises on the staff; the research
  (docs/research/sight-reading.md) and the roadmap built on it.
- **Written, builds, clippy clean, all tests pass, NOT yet seen running** (last commit):
  - `reading.rs`: lessons (15, method-book order), items, per-item stats (last 20 attempts,
    secure at 90% right and median ≤ 1.5 s), spaced-repetition boxes, phrase generator (ends
    on the key note, steps/skips, motif, no repeats), `Trainer` replayed from the history,
    `Session` (keeps a phrase ahead, judges phrases, drops two finished at a time).
  - `waterfall.rs` `Run`: `attempts` (first key and time while a note is next), `look`,
    `start_now`, `extend`, `rebase`, `first_try_wrong`, `next_note`.
  - `progress.rs`: `readings` table, `record_reading`, `readings()`, `today_start_ms()`.
  - `gui.rs`: "Sight reading" button in the notes controls (remembered: `reading` in
    settings.json); staff forced; waiting starts by itself; strip above (last phrase, new
    note) and below (lesson, note strength bars, notes today / all told); keyboard shows no
    scale while reading. `staff.rs`: amber for a note hit after a wrong first key.
- **Next**:
  1. Launch with the trainer on and look: `build/windows-vm`-style screenshot helper is in
     the session scratchpad only; write settings with `"notes_view":true,"reading":true` to
     a throwaway XDG_CONFIG_HOME (see QA.md's plugin-crash setup for the pattern). Check the
     page, both strips, playing by mouse clicks, the phrase hand-over and page turns.
  2. Fix what that shows; then the paced mode (with the click) through a few phrases.
  3. DESIGN.md section "Sight reading", QA.md checks, ROADMAP step 4 marked started.
  4. Later (decided): wait vs. click stays a manual switch for now; automating it is an open
     teaching question.


## Where we are

**Branch `polish-0.3`**: everything for 0.3.0 goes here (the name is older than the plan; it
stays). master stays at 0.2.0 until 0.3.0 is out. Done there so far: plugins that crash onezan
are skipped at the next start, and scanning is cached (ROADMAP.md, Part 1, item 2); the first
run explains itself (item 3); a message box when the window cannot open; the window fits small
screens; scale exercises (item 4: hands, octaves, evenness, tempo ladder, calibration, a results
card with stars, up to 4 notes a click; research in docs/research/learning-scales.md). Hand
checks owed: QA.md.

**New goal for 0.3.0 (2026-12-01): music notation and sight reading.** The scope reset of
2026-11-26 ("no new features until a release") is lifted for this. 0.3.0 shows the scale
exercises in standard notation and has a sight-reading trainer that adapts to the player. The
plan is in ROADMAP.md, "Notation and sight reading". Polish and the hand checks still come
before the release.

Still dropped from before the reset: ASIO, CLAP plugins, more falling-notes features. The old
notes are in git: `git show 10463f2:docs/STATUS.md`.

## What the release contains

- Plays a MIDI keyboard through any installed VST3 instrument, with its own editor embedded in
  the window, or through the built-in piano (with a volume control).
- Automatic choice of MIDI keyboard, audio output (JACK, else ALSA; WASAPI on Windows),
  instrument and MIDI timing; each can be changed in the window. Keyboards can be plugged in
  and out while it runs.
- An on-screen keyboard (49 keys, widening when needed) showing velocity, the pedal, the chosen
  scale and its fingering for both hands; playable with the mouse.
- Fingering for 48 scales (major, natural, harmonic and melodic minor in all keys), with clef and
  key signature in the scales window; chord names and, where sources agree, chord fingering.
- A metronome with tap tempo.
- Practice history per scale; favorite scales and instruments.
- Falling notes ("Learn Song"): a MIDI file or the chosen scale falls onto the keys, played
  along with the metronome or waiting for each chord.
- Dark or light theme. Everything is remembered between starts, best effort.
- Releases: a Linux tarball and AppImage (glibc 2.30+), a Windows zip; built by GitHub Actions
  from a tag (see BUILDING.md).

How each part works: DESIGN.md. Hand checks still to do: QA.md. Release steps and the full hand
checklist: RELEASE.md. Tests: TESTING.md.
What could come next, and how people find onezan: ROADMAP.md (a proposal, written 2026-11-27).

## Releases

- **0.2.0** (2026-11-26): the state at the scope reset, tagged as is; the hand checklist in
  RELEASE.md was not yet gone through for it.

## Open decisions

- **Which known limits are fine for the release** (the list below), and which must be fixed.

## Rough edges known

To go through one by one: fix, or accept and say so (README or DESIGN.md).

**Not yet checked by hand**: the list is in QA.md.

**Known problems**
- Without OpenGL 2.0 (no graphics driver, a VM) onezan cannot start. It now says so in a message
  box, with the reason and "install the graphics driver" (on `polish-0.3`; on Linux the box needs
  zenity). Still open: whether to run anyway, with a renderer that does not need OpenGL (wgpu:
  DirectX 12 has a software fallback on Windows).
- The mod wheel has no audible effect in Surge XT's default patch; unclear whether anything is
  wrong.
- The octave button on a held note (set aside by the user earlier; to look at again).
- Under Wine, after the window grows, a strip at its right edge can stay unpainted until the next
  repaint (seen once). Not seen on real Windows.
- Keyboard focus inside the embedded plugin editor is not handled (typing into a plugin's text
  field may not work).
- Under fractional scaling the window (XWayland) may look soft.
- A plugin editor that keeps its proportions (Surge XT) leaves an empty dark band between it and
  the bar when the window is taller than the editor needs (about 180 px in a square window).

**Noise and naming**
- The JACK client is called `cpal_client_out` (cpal 0.16 fixes the name).
- Without JACK, pipewire-jack prints two warnings to stderr before the fallback; listing ALSA
  outputs prints "Unknown PCM" lines.

**Limits by design** (probably fine for the release; decide)
- Plugins run in onezan's own process: a plugin crash takes the app down. One that crashes while
  it is scanned, loaded or opens its editor is skipped at the next start (on `polish-0.3`); a
  crash while it plays is not caught.
- Falling notes ignore tempo changes in a MIDI file (the first tempo is used) and show no
  fingers for songs.
