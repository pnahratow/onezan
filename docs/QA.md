# onezan: hand checks still to do

The hand checks owed by work that is done in code but not yet tried by hand, newest first. Tick
one off by moving it to "Done" with the date, the system and the commit. Things found while
checking go into STATUS.md ("Known problems").

This is the to-do list. RELEASE.md's hand checklist is the full pass over a release build; it
still has to be done for 0.3.0, even for checks done here.

## Owed

### Falling note names, and resetting a lesson (branch `polish-0.3`, 2026-12-11)

Seen on Linux, played by mouse on a made-up history: names green, amber after a wrong key, the
last note of a line too; "Reset…" taking lesson 2 back to its first step. Owed:

- Playing along with the click: missed notes drop their names in red. (With a real keyboard,
  waiting, the names do not get in the way: the user, 2026-12-11. Options switches them off.)
- In the light theme; with German names and Do Re Mi ("Sol").

### Practise one hand, and hands followed in one-track files (branch `polish-0.3`, 2026-12-09)

Unit-tested only (splitter cases, waiting and play-along with one hand). Owed, with a real
keyboard:

- Learn a song, a two-track piano MIDI file: Practise: right hand. The left hand's notes are
  faint, falling and on the staff; with Wait for me, the song stops only for the right hand and
  goes on after its notes alone; the app plays the left hand as the song passes it. Score
  counts the right hand's notes only. Same for the left hand.
- Playing along (no waiting) with one hand: none of the other hand's notes turn grey as missed.
- Switching the menu mid-run stops the run; the choice survives a restart and opening another
  song.
- A one-track MIDI file (a recording, or a simple arrangement): the falling notes' colours
  (right blue, left orange) look right where a tune dips under middle C or the bass climbs over
  it. Note any file that splits badly (to turn into a test case).
- Opening a long piece (a few thousand notes) takes no noticeable time.

### The screen stays on while playing (branch `polish-0.3`, 2026-12-07)

Seen on the dev VM (no hypridle there): a MIDI note makes onezan ask for the inhibit; the VM has
no ScreenSaver service, so it logs "cannot keep the screen on" and goes on. Owed:

- On Omarchy (the quickshell idle service, stay-awake off): play past the idle timeout with only
  the MIDI keyboard; the screen neither dims, locks nor sleeps. `hyprctl layers` lists
  `onezan-awake` while playing. (2026-12-10, on Hyprland: an inhibitor-heeding idle watch stays
  quiet with the metronome on and reports idle once it is off; the full timeout is still owed.)
- Stop playing and leave it: about 10 minutes after the last note (metronome off), the usual
  idle timeout starts again.
- The metronome running alone keeps it on; stopping it lets go.
- On Windows: the display stays on while playing (`powercfg /requests` lists onezan).

### German, and note names (branch `polish-0.3`, 2026-12-07)

Seen on Linux (Hyprland, 765 points wide) with `LANG=de_DE.UTF-8`: the main window and Options
in German, nothing cut off; "Automatisch: Deutsch" and "Automatisch: C D E F G A H …" in the
new Language section; the built-in piano as "Eingebautes Klavier". Owed:

- Sight reading in German: the strip, banners ("Neue Note: Fis4"), the lesson card, the
  progress window (long hover texts, the rules); the Do Re Mi naming there ("Sol4").
- Scales and songs: the scales window's columns and "Sauber bei", the results card's gauges, a
  song's key menu ("fis-Moll (aus der Datei)").
- Switching language and note names in Options: everything changes at once, and stays after a
  restart; a second profile keeps its own choice.
- The chord line with a real keyboard: "H7/Dis", "H-Dominantseptakkord, 1. Umkehrung"; B flat as
  "B", B as "H".
- A narrow window (the smallest size) in German: the bar and the controls row.
- On Windows: the system language picked up (German Windows), umlauts in the window.
- The German wording itself (the user's review).

### Profiles (branch `polish-0.3`, 2026-12-05)

Seen on Linux (Hyprland) with throwaway config and data folders holding a copy of an existing
install: it starts as before, no profile button in the bar; adding "Anna" in Options switches
to her (100 BPM, falling notes, both hands: the defaults) and the bar shows her name; MIDI notes
sent while she is in use land in her history, not the first one's; switching back from the bar's
menu brings back the first profile's tempo, staff and hand, and its history; deleting her moves
her folders aside; renaming by Enter works. Her own instrument: switching to her loads Surge XT
("sound from last time", from her folder), back to the first profile the built-in piano. Owed:

- With a real keyboard: play as one profile, switch, play as the other; each one's sight-reading
  progress and scales window show only their own.
- Both on the same plugin with different patches (Surge XT): each hears their own after a switch.
- A plugin's editor open during a switch: the other's editor (or none) takes its place.
- Quit as the second profile and start again: it comes back as that profile, with the shared
  instrument, keyboard and audio.
- On Windows: the folders under `%APPDATA%\onezan\profiles`.
- A switch during a run, during sight reading, during calibration: all stop cleanly.

### Windows fit their content (branch `polish-0.3`, 2026-12-02)

Seen on Linux (Hyprland) with the windows floated by hand: Options and sight-reading progress
open showing all of their content, Instruments shrinks to its list, Scales takes the screen's
height and moves up to stay on it. Owed, on a floating desktop (Windows; GNOME or KDE):

- Options, Instruments, Scales and Progress each open with nothing cut off and no scroll bar,
  unless the content is taller than the screen.
- Scales (taller than most screens) stays on the screen, its bottom above the task bar.
- Resize one by hand: it keeps that size while open.
- Expand "How onezan decides" in Progress: it scrolls (the window does not grow after opening).
- With two screens, on the second one: a window stays on that screen.

### Light theme as paper (branch `polish-0.3`, 2026-12-02)

Seen on Linux in screenshots: falling notes, a scale on the staff, sight reading, the progress
window, selected buttons.

| Check | Linux | Windows |
|---|---|---|
| The results card after a scale run, in light: card, stars, gauges readable | | |
| Played notes (green), missed (red), hit after a wrong key (amber) on the staff, in light | | |
| The scales, instruments and Options windows in light: warm, no stark white | | |
| Dark theme unchanged | | |

### The feature button (branch `polish-0.3`, 2026-12-02)

Seen on Linux in screenshots: the menu, Learn a song without a song, Learn sight reading, Free
play; free play writing mouse-played notes on the staff and rising.

| Check | Linux | Windows |
|---|---|---|
| With a song open: Learn scales shows the scale, Learn a song brings the song back (its tempo too) | ✓ | |
| Opening or dropping a MIDI file while learning scales or sight reading switches to Learn a song | | |
| Free play: a running song or scale stops, nothing is judged, the scales window's time does not grow | | |
| Free play with a keyboard: notes rise at the BPM, as long as held; chords are one quarter on the staff | | |
| Free play: a fast run of notes keeps every one, in order; the staff turns its page as it fills | | |
| Free play, then back to Learn sight reading: the trainer is where it was | | |
| Edit instrument during a run: it goes on, the button reads "Edit instrument · … ▶ n/m" | | |
| The choice (and Free play) is remembered at the next start | | |
| A narrow window: the button shrinks to its icon, the menu still opens | | |

### Features as modules (branch `polish-0.3`, 2026-12-02)

Seen on Linux in screenshots: older settings (sight reading, Wait for me) came back as they were
and were written in sections; Scales at 114 BPM, Free play and Learn a song at 100, each kept
across switches; the Scale button and exercise in Learn scales' row only; no fingering in free
play; a song's key button showing its fingering; Edit instrument during a scale run.

| Check | Linux | Windows |
|---|---|---|
| Each feature keeps its own tempo across switches and restarts; opening a song takes the file's tempo | ✓ | |
| The metronome button only starts and stops the metronome; switching it off while playing along stops the run | | |
| A song's "Click" off: the run plays along unheard, clicks again when on | | |
| Learn scales: Scale button, scales window and exercise; the window closes with another feature and opens again on return | | |
| Sight reading's Progress window likewise | | |
| Space: starts and stops the run in a feature with runs; the metronome in free play and behind the editor | | |
| Settings from before (0.2 or an earlier 0.3 build): every feature starts as it was left | ✓ | |

### Waiting scales, shared keys, a song's key (branch `polish-0.3`, 2026-12-02)

| Check | Linux | Windows |
|---|---|---|
| Learn scales, Wait for me on: the scale is ready at once, no Start needed; after the results, the scale's first key starts the next run (and plays its first note) | | |
| Contrary motion: middle C struck once counts for both hands, at the start and where the hands meet again; the score is n of n with every note played once | | |
| Learn a song, a file without a key signature: the key is guessed (the menu says "guessed"); with one, the file's key | | |
| Sight reading, upper left: the lesson and its hand position (thumb and little finger named for position lessons, "no fingering is given" beyond one), changing as lessons change | | |
| Sight reading, a lesson finished: the run stops, "Lesson done!" with confetti, then the next lesson's card over its first page; Space or a key starts it (that key not read); waiting does not start by itself before | | |
| Sight reading, review: no earlier lesson's line until the new lesson's first new note is in; then one only when its notes are due or weak, marked "Review: ..." (blue) in the upper left | | |
| Choosing another key: the staff's signature changes and the notes are spelled by it; the choice is kept at the next start; opening another song goes back to the file's key | | |

### The sight-reading trainer (branch `polish-0.3`, 2026-12-02)

Seen on Linux by clicking keys with the mouse (xdotool), from an empty history to F4 coming in:
the page, both strips, waiting, judging (green, amber), the hand-over between phrases, the
page turns, history kept across a restart, a paced run left unplayed stopping by itself. Still
to do with a real keyboard:

| Check | Linux | Windows |
|---|---|---|
| Waiting, read a few minutes: phrases read like music, the weak note comes up more, new notes come in at a fair pace (not too fast, not stuck) | | |
| Playing along at a comfortable tempo: notes on time turn green, the summary says "n of 8 on time", the page turns in time to read ahead | | |
| Playing along, stop playing: the run stops after the line, nothing recorded for it | | |
| A later lesson: the left hand on the bass staff, a key signature, ledger lines | | |
| Sight reading on/off is remembered; off again, the scale or song is back as before | | |
| Progress window (button next to Sight reading): the step, what comes next and the notes it waits for, each with the rule it is short of; the notes table, review times, lesson path, a row a day; it updates while reading with it open | | |
| Over days: review times grow (minutes, then hours, then days) only as notes are answered well when due | | |
| Skips come in: lines with 3rds while waiting, the strip says "each note after a 3rd", and the notes start weaker there than after steps; the beat step only once every note is secure after a 3rd (seen 2026-12-06: it came after one line) | | |
| Progress window: the grid of notes against layers (step, 3rd, first, ...), the cells the step waits for framed; a note weak after a 3rd comes after a 3rd more often | | |
| A pause of a minute while waiting: the note is not counted slow | | |
| A lesson's notes all secure: the run stops on "Now on the beat", the metronome is set at about half your waiting pace (72 at most), "Wait for me" is off; a key or Space counts in and the same notes go with the click | | |
| On the beat: the upper left shows tempo, goal and good lines in a row; two good lines make it faster (from the next click, the run goes on), two missed ones slower; at the goal, "Lesson done!" and the next lesson waits again | | |
| On the beat: does it feel playable, and does it teach keeping going? (the try-out's question) | | |
| A review line: tinted band, blue bar at its left and a "Review · lesson" tab above it, seen a line ahead; the tab clear of the cursor and the notes, also on a grand staff | | |
| Reaching a review line: a blue "Review: …" banner above the music for a few seconds, then the summary again; the upper left a filled blue tag, the hand position aligned under it | | |
| Back from a review: a green "Back to …" banner; a step on ("New note: F4", "Now on the beat", "Faster: …"): a green banner | | |
| Banners while playing are noticed but not distracting; in the light theme too | | |

### The staff (branch `polish-0.3`, 2026-12-01)

Seen in screenshots on Linux (D major hands together 2 octaves; A melodic minor right hand),
not yet played through.

| Check | Linux | Windows |
|---|---|---|
| Staff in the notes view: the scale on the grand staff, clefs and key signature at the left, the notes moving past the cursor while playing along and with "Wait for me" | | |
| Played notes turn green, missed ones red; the results card at the end | | |
| Melodic minor (sharps up, naturals down) and harmonic minor: the accidentals are right, once a bar | | |
| A MIDI file with a key signature on the staff: its key, notes spelled by it | | |
| Falling notes / Staff is remembered at the next start | | |

### Plugins that crash onezan (branch `polish-0.3`, 2026-11-27)

Done in code, tested automatically, and from the command line on Linux and under Wine. Not yet
seen in the window, nor on real Windows.

Setup: `build/test-plugins/make.sh` builds two bundles that crash on purpose (`make.sh windows`
for Windows, with MinGW). Use a data folder of your own, so the real one stays untouched:

```sh
cargo build
build/test-plugins/make.sh
VST3_PATH=target/test-plugins XDG_DATA_HOME=/tmp/onezan-qa XDG_CONFIG_HOME=/tmp/onezan-qa target/debug/onezan
```

On Windows, copy `target/test-plugins-win` over, set `VST3_PATH` to it and move
`%APPDATA%\onezan` aside first.

| Check | Linux | Windows |
|---|---|---|
| First start: onezan crashes (CrashScan, while scanning). Second start: crashes again (CrashLoad is the first instrument). Third start: plays normally | | ✓ VM 00a4bc5 (command line) |
| The bar's Instrument hover: CrashLoad and CrashScan are listed as not used, saying why | | |
| Instruments window: "Crash On Load" is greyed out with "(crashed onezan)", the hover says why; "CrashScan.vst3" is under "Skipped" | | ✓ VM 00a4bc5 (hover not seen) |
| Clicking "Crash On Load": onezan crashes; the next start is normal again | | |
| "Try again" on CrashScan: onezan crashes; the next start is normal again | | |
| A plugin used last time that crashed: the next start plays another one, and the hover says why | | |
| With your real plugins (no test bundles): the second start is noticeably quicker when you have many plugins; Rescan finds a newly installed one | | |
| No crash dialog stays up on Windows after a crash (Windows Error Reporting may show one: note what it says) | — | |

### Found on the Windows VM (2026-11-27)

The Windows 10 VM (`claude@192.168.122.44`, see "The Windows VM" below) has no OpenGL driver;
onezan ran there with Mesa's software OpenGL. Each finding is in STATUS.md ("Known problems").
Check again once fixed:

| Check | Linux | Windows |
|---|---|---|
| Without OpenGL 2.0 (no graphics driver, a VM): onezan says why it cannot start, instead of exiting silently | | ✓ VM (message box, 2026-11-27) |
| On a 1024×768 screen the window fits: the bar's right end and the keyboard's finger numbers are visible (fixed: made to fit at start, and when sized to a plugin's editor) | | ✓ VM |
| The startup report's hints name what the window has (now "Options, Audio output" and "Options, MIDI timing") | | ✓ VM |
| `onezan list` with nothing found: the folders are shown as paths, one per line | | ✓ VM |

### The first run explains itself (branch `polish-0.3`, 2026-11-27)

Start with no settings: move `settings.json` aside (`~/.config/onezan`, `%APPDATA%\onezan` on
Windows). Wording is a first draft: change what reads wrong.

| Check | Linux | Windows |
|---|---|---|
| First start: C major's fingering is on the keys; Learn scales' row says "Scale: C major" | | ✓ VM (when it was in the bar) |
| No keyboard: the line above the keys says "No keyboard yet: plug one in, or click the keys below to try it" | | ✓ VM |
| Keyboard plugged in: "Play C major: right hand blue, left hand orange. Another scale: Scale, in Learn scales"; gone after about 8 notes | | |
| Then "Space starts the metronome, T taps the tempo"; gone once the metronome runs | | |
| Then "Learn Song: a MIDI file falls onto the keys, to play along"; gone once Learn Song is opened | | |
| Then the old line, "Play a chord to see its name and fingering"; the tips do not come back after a restart | | |
| Learn Song without a song: "or drop a MIDI file here. Until then, the chosen scale falls." after "Open song…" | | ✓ VM |
| No plugin installed: the built-in piano page suggests Surge XT | | ✓ VM |
| "No scale" chosen in the scales window stays "none" after a restart (not C major again) | | |
| The wording: does each tip read well? | | |

### Scale exercises, step 1: hands and octaves (branch `polish-0.3`, 2026-11-27)

In Learn Song with no song open, two choices next to "Play the notes": the hands (together,
right, left, contrary motion) and the octaves (1 to 4; contrary at most 2). The keys show the
fingering of the choice, and that is what falls.

| Check | Linux | Windows |
|---|---|---|
| Hands together: the hands an octave apart (C major: left C3 to C5, right C4 to C6) | | ✓ VM (shown) |
| Contrary motion: both thumbs on the key-note, the hands apart and back; playing along counts both hands | | ✓ VM (shown) |
| Right / left hand alone, 1 to 4 octaves: falls as shown, playable | | |
| 4 octaves on a 49-key keyboard: the on-screen keyboard widens; what can't be played is clear | | |
| In contrary motion the two hands' first falling note is on one key: only one shows (drawn on top of each other). Fine, or mark it? | | |
| The choices are remembered after a restart | | |

### Scale exercises, step 2: how even it was (branch `polish-0.3`, 2026-11-27)

After a run played along with the metronome, the end screen says how even it was, e.g. "28 of
29 on time · timing ±14 ms · loudness ±5 · hands 9 ms apart · a little late (+12 ms)". Timing
comes from when each key arrived over MIDI (to the millisecond), not from the frame.

| Check | Linux | Windows |
|---|---|---|
| A run played as evenly as you can: are the numbers believable (timing ±10 to 30 ms, loudness ±5 to 10)? | | |
| A run played unevenly on purpose (rushing, a loud thumb): the numbers get worse | | |
| "a little early / late": matches how it felt against the click | | |
| "Wait for me": no timing (it has no beat), loudness only | | |

### Scale exercises, step 3: the tempo ladder (branch `polish-0.3`, 2026-11-27)

A scale played along with the metronome (not "Wait for me"), once through: clean (every note
on time, the timing's spread within ±30 ms) moves the metronome up one marking (88 → 92); a
near miss (90 % on time or more) stays; fewer goes one marking down. The end screen says which.
Every such run is kept in the practice history; the scales window's "Clean at" shows the
fastest clean tempo per scale for the exercise chosen in Learn Song.

| Check | Linux | Windows |
|---|---|---|
| A clean run: "Clean at 88: next 92", the metronome now at 92 | | |
| A near miss: "Not clean yet ...: again at 88"; many misses: "Many notes missed: down to 84" | | |
| The scales window: "Clean at" shows it; another exercise (hands, octaves) shows its own | | ✓ VM (the column, empty) |
| ±30 ms: too strict or too lenient? (a guess: no teaching source gives a number) | | |
| Climbing feels right: one marking per clean run, not too slow, not too fast | | |

### Timing calibration and starting with the I chord (branch `polish-0.3`, 2026-11-27)

The click's beat now follows when the audio system says a block is heard (WASAPI and ALSA say;
JACK partly), not one block on. Options → Timing calibration: the metronome clicks at 80, a key
on each click, 16 times after the first two; the median offset is saved and taken off every
note when judging. A scale in Learn Song also starts by playing its I chord (any inversion).

| Check | Linux | Windows |
|---|---|---|
| Calibrate: the count goes up with each click played; the result reads believably (10 to 60 ms after) | | |
| Calibrate unevenly on purpose: "too uneven to measure", nothing saved | | |
| After calibrating, a scale played well reads "on time" with no early/late lean | | |
| With Bluetooth headphones: the offset is much larger (100 ms or more), and judging still works after calibrating | | |
| The I chord (e.g. C E G, or E G C) starts the run with the count-in; it is not judged; during a run it does nothing | | |
| The Options window: "The audio system reports N ms" under JACK, ALSA and WASAPI | | ✓ VM (WASAPI 10 ms) |

### Faster than 208, and the ladder's start (branch `polish-0.3`, 2026-11-27)

Past 208 the ladder keeps the click musical and plays more notes to it: 208 → 108 with two
notes a click (216 notes a minute), up to 208 ×2, then four a click from 108 to 160 (640 notes a
minute, about 10.7 a second). A third choice in Learn Song sets it by hand (1 to 4 a click).
"Clean at" shows e.g. "112 ×2" and compares notes a minute. Changing the scale, the hands or the
octaves (no song open) starts the ladder again: 60, one note a click.

| Check | Linux | Windows |
|---|---|---|
| A clean run at 208 moves to "108, two notes a click": the click slows, the notes come twice as close | | |
| Two and four notes a click: playable, judged right (the on-time window narrows with the notes) | | |
| Another scale, hands or octaves: the metronome back at 60, one note a click; a song's tempo untouched | | |
| "2 a click" control and notes at half-beat spacing | ✓ (shown) | |

### Results card and count-in (branch `polish-0.3`, 2026-11-27)

The end of a run is a card: five stars in step with the ladder (5 clean with every gauge good,
4 clean: both go up; 3 near miss: stays; 2 three quarters on time; 1 half), the notes on time and the ladder's verdict, and a gauge per measure (timing evenness,
early/late, loudness evenness, hands together) with green / yellow / red zones. A run started
on a click (a chord played in time) counts that click as "one": four clicks of count-in either
way. Seen drawn on the VM with a run played by mouse (few notes on time: mouse clicks are
seen once a frame, MIDI keys to the millisecond); not yet with a good run from a keyboard.

| Check | Linux | Windows |
|---|---|---|
| The card: readable, fits the window, stars and gauges match how it went | | drawn ✓ VM (a poor run) |
| Count-in: four clicks with Space and with the I chord, metronome on or off before | | |

### From before the branch (listed in STATUS.md until 2026-11-27)

"earlier": STATUS.md listed these for real Windows only.

| Check | Linux | Windows |
|---|---|---|
| The clef column in the scales window | earlier | ✓ VM 00a4bc5 |
| The exe's icon in Explorer and the task bar | — | task bar and title bar ✓ VM 00a4bc5; Explorer open |
| Falling notes (playing a song along, waiting) | earlier | |
| A MIDI keyboard unplugged and plugged back in while running | earlier | |
| Falling notes: the file dialog, dropping a file on the window, Space in the notes view | | |
| Falling notes: the mode button at narrow window widths (the bar's left part is cut off first; the button shrinks to its icon) | | ✓ VM, about 1000 points wide |
| Exact vs. immediate MIDI timing, by ear (needs short audio blocks: JACK or a low-latency PipeWire setup) | | |

## The Windows VM

A Windows 10 22H2 VM (German) on the host, reachable as `claude@192.168.122.44` with the SSH key
of this machine; VirtIO guest tools installed. It has no OpenGL driver: copy Mesa's
`opengl32.dll` and `libgallium_wgl.dll` (mesa-dist-win, x64) next to `onezan.exe` and set
`GALLIUM_DRIVER=llvmpipe`. Command-line checks run over SSH. The window only shows in the
logged-in session: the scheduled task `onezan-qa` runs `C:\Users\claude\qa\run.ps1` there,
which starts onezan, clicks and takes screenshots as `qa\steps.txt` says (`build/windows-vm/`
has the scripts). Audio there is the VM's emulated device: not for latency or timing by ear.

## Done

(nothing yet)
