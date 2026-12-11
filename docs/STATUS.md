# onezan: status

Last updated: 2026-12-11. Read this first when resuming.

## Handoff (2026-12-11, later): lesson 2 played, the pacing is right

The user played lesson 2 from its reset to the end (34 minutes: 141 lines waiting, 6 on the
beat at 40 to 44) and says it felt good: hard to learn, the beat step came soon after "now I
got it", and its tempo was doable but still challenging; it should not have been faster. So
**leave the rules as they are** (secure at 14 of 16, the beat step's start and its two steps
up), though the replay alone suggested otherwise: the skips step took 115 lines, the last 45 or
so for G3 after a 3rd only, and the beat step was 47 of 48 on time.

To watch in lesson 3, not changed: a line's first note is the weak spot (left hand: 23 of 101
wrong, about 5% elsewhere; D3 7 of 13, F3 5 of 10, mostly a neighbour played). No step is passed
on that layer, and D and F seldom start a line.

Known: resetting lesson 2 in a history from before the beat step existed keeps its first lines
(the replay ends lesson 1 only there).

## Handoff (2026-12-11): falling note names, resetting a lesson

The user is in the middle of lesson 2 (left hand) and asked for two things, both done: a way to
put a lesson back to its beginning, for developers only (`ONEZAN_DEV=1`, "Reset…" in the Progress
window), and the name of each note got past falling off the staff (`note_names.rs`; the user
wanted it bold, slow, drifting the way one reads). DESIGN.md has both. Next: how the names feel
at the piano (QA.md).

## Handoff (2026-12-09): practise one hand

The user asked to be surer about the hands in Learn a song, to practise one hand with Wait for
me. Done: a "Practise:" menu (both, right, left; `Song::only`) and one-track MIDI files split
note by note (`crates/music/src/hands.rs`) instead of at middle C; parts per channel of each
track, instrument names read, three parts or more by pitch. DESIGN.md has how; QA.md the hand
checks. Next if the guess still goes wrong in real files: MusicXML import (it says each note's
staff, often its finger), and a way to swap a part's hand by hand.

## Handoff (2026-12-07, later): languages

The user asked for i18n: English and German now (Russian later), Fluent, and note naming as a
setting of its own (ABC, AHC, Do Re Mi). Done: see DESIGN.md "Languages and note names". The
whole UI is in both languages except what that section lists as not translated yet. Still to
do: the user's review of the German wording, and the hand checks in docs/QA.md ("German, and
note names"); the main window and Options were seen in German, sight reading not yet.

## Handoff (2026-12-07)

The user's second session (6 Dec evening, after 702b166, fresh history; history file in the repo
root, untracked) went through lesson 1: steps in 15 lines, the beat step in 7 (40 to 44 a
minute), but skips took 115 lines (~19 min), held up by F after a 3rd alone. Early on rightly
(F read as E 19 times), but from line 67 it was right 21 times in a row and the step still
waited: old misses stayed in the count of 20, and D→F came in about a quarter of the lines.
Changed: secure is 14 of the last 16 (was 18 of 20); a note leading into a move the step waits
for is picked a little more (`LEAD_IN`; at line 77's state D→F in 46% of lines, was 34%). The
replay alone (same lines) passes at line 128, not 130: the rest was speed, F after a 3rd at a
median of 1.52 s against 1.5 s, so that part of the hold was fair. Next: the user plays lesson 2.

## Handoff (2026-12-06)

The user played the first lesson with a real keyboard (on their own machine; never look for
their practice data on this dev machine). Found and fixed:

- **Skips went straight to the metronome**: a note was secure on its own, so the skips step
  (no new note) passed on its first line, one made before skips came in. Now each note is
  graded per **layer**, by how it was come to (after a step, a 3rd, ... or as a line's first
  note), and a step is passed on the layer it teaches; phrases bring a note weak on a layer more
  often that way; the progress window shows a grid of notes against layers (DESIGN.md, "Sight
  reading"). The user's history replayed puts them at the skips step, each note after a 3rd.
- **The metronome started at 96** for a player reading 0.5 s a note: now half the waiting speed,
  at most 72.
- A 32 s pause counted as a slow note: waits over 10 s now count as right or wrong only.
- The progress window's ticks showed as boxes (font had no ✓).

Still open from the session: a drawing glitch when a run stopped ("a line went by unplayed"):
overlapping text, a bar twice as long. Not reproduced here (looked clean at 765 px wide); the
user sends a screenshot next time. Next: the user plays skips and the beat step again.

## Handoff (2026-12-02)

Step 4 (the sight-reading trainer) runs and was seen working on Linux, played by mouse clicks
from an empty history until F4 came in. Fixed from that first look:

- A reader faster than the tempo, waiting on the staff, had right keys thrown away and recorded
  as wrong (a note had to be within a beat of the music's clock). Now on the staff the next
  note can always be played and the cursor jumps to the note after it (`Run::ahead`).
- Playing along with nobody playing recorded every note as missed and dragged secure notes back
  down. Now a phrase with no key struck is not recorded and stops the run.
- The first note of a run was timed from when the run started (time spent getting ready).
- A note with few attempts was not picked more, though its bar showed it weak; "needs practice"
  now follows the bar. Played along, a note's bar could not pass half (no times).
- Short lines centred; no final double bar on the endless trainer; no "C major chord" in the
  start hint while reading.

**Since then** (same day): a progress window for the trainer ("Progress" next to "Sight
reading": where you are, what comes next and why, the lesson path, a row a day; DESIGN.md). It
showed two flaws, fixed: review boxes climbed one per right answer even within seconds (six
right in a row meant "review in 6 days"; now only an answer once due moves a note up), and the
phrase count counted phrases made, not read.

**Next**: the hand checks with a real keyboard (QA.md, "The sight-reading trainer"), above all
the paced mode, which clicks cannot play in time. Then step 5 or the rest of step 4 (ROADMAP.md).
Small things seen, not done: after a stop the page shows phrases that a restart replaces; Stop
while waiting restarts at once (waiting starts by itself), so the button does little there.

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
- Profiles for people sharing a computer: each their own practice history, lessons, metronome,
  theme, instrument and its sound; audio and keyboard shared (on `polish-0.3`, 2026-12-05).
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
