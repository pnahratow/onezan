# onezan: roadmap

Written 2026-11-27, changed 2026-12-01: notation and sight reading are now the goal of 0.3.0
(see "Notation and sight reading" below). The rest is a proposal, not a commitment.

What 0.3.0 is for, then two parts: what to do about onezan's weaknesses, and how the people it
is for find it.

## Notation and sight reading (0.3.0)

Decided 2026-12-01. onezan learns to show music in standard notation, and to teach reading it.

**The aim is to learn music**, not to copy a typing trainer. One idea is taken from keybr.com,
and only one: onezan decides what to practise next from how the player is doing, as a spaced
repetition system does for flashcards. The player never has to plan the order of learning and
can trust that practising makes progress. Everything else (what is read, how, which skills
build on which) follows how sight reading is taught.

**The view**: the area above the keyboard shows falling notes or the staff, never both. The
player picks one; the choice is remembered.

Steps, in order:

1. **A staff renderer** (staff.rs, Bravura): a single staff and the grand staff; noteheads
   placed by the key's spelling, ledger lines, accidentals, key signature; a cursor at the
   note to play; each note coloured once played (right or wrong; early or late). Pitch only at
   first: no note lengths, beams or rests.
2. **Scale exercises in notation**: the exercise being played, on the staff, with finger
   numbers; the same run, judging and results card as with falling notes. The notes and their
   spelling are already known and tested, so this proves the renderer.
3. ~~**Research: how sight reading is taught**~~ Done: docs/research/sight-reading.md. What it
   changes: good readers read about a second ahead and in groups, and the amount of sight
   reading done predicts the skill best; no study shows flashcard drill carries over. So the
   trainer always shows phrases, tracks more than single notes, and moves on to a steady pulse
   early instead of only waiting.
4. **The sight-reading trainer** (research section 10). Started 2026-12-02: notes on their
   staff as items, lessons, spaced repetition, phrases, both modes, volume shown (DESIGN.md,
   "Sight reading"). Not yet: patterns as items, kinds of wrong key, the click's tempo ladder.
   *Moves done (2026-12-06), as layers: each note is graded apart by how it was come to (after
   a step, 3rd, 4th, 5th, 6th or more, or as a line's first note), and a step is passed on the
   layer it teaches (the user's point: a note right after steps may be the direction followed;
   bigger gaps bring the doubt back). Size only, not direction; the lessons are unchanged.*
   - **Items scheduled, phrases shown.** onezan tracks small items: a note on its staff (a
     spelled pitch in its clef and key), and later the move to it (step, skip, 4th, 5th) and
     short patterns (five-finger runs, broken triads). The player always reads a short phrase
     generated to read like music (one key and position, mostly steps, some skips, a motif
     repeated, ending on the tonic or dominant), never a lone note, never the same phrase
     twice.
   - **Per note**: whether the first key was right, which wrong key it was (neighbour, octave,
     accidental missed, ...), and the time to it; in paced mode how far from the beat.
   - **What comes next**: spaced repetition per item, across days. A phrase is mostly items
     that are due or weak, padded with secure ones, at most one new item. An item is secure
     at 90% first-key-right and a median under 1.5 s over its last 20 attempts (to test by
     hand). New material unlocks in the order the method books and exam boards use: right
     hand C position (C4–G4) steps, then skips; left hand C position (C3–G3); G and F
     positions; 4ths and 5ths; the melody passed between the hands; leaving the position and
     ledger lines; accidentals and key signatures (C, G, F, D, ...); hands together.
   - **Two modes**: waiting for each note, or with a click at a tempo stepped up like the
     scales' ladder (this trains keeping going and reading ahead, which waiting cannot). For
     now a manual switch, like "Wait for me" (the user's call, 2026-12-01). Open for later: the
     research suggests waiting for new material and the click once it is secure; whether
     onezan should switch, suggest, or leave it is a teaching question to settle then.
     *Being tried (2026-12-03, the user's call to see it first): each lesson ends with a step
     on the beat that onezan switches to by itself (DESIGN.md, "On the beat"). Keep or drop
     after a hand try.*
   - **Volume**: notes and phrases read, per day and in total, shown to the player.
   - Left to a teacher, and said so: posture, fingering, eyes off the hands, tone, ear.
5. **Later, still for 0.3.0 if it fits**: rhythm (note lengths, rests, rhythm cells as items),
   two notes at once, "light-out" trials that measure reading ahead.
6. **"Review known notes"** (asked for 2026-12-02): a mode of its own beside the lessons, with
   phrases mixing everything learned so far, both clefs, the weakest and most due first. For a
   warm-up, or a day without new material; it trains switching clefs on purpose. The lessons
   themselves review an earlier lesson only when its notes are due or weak, marked "Review"
   (done).

## Part 1: weaknesses

### Not doing

Lessons and a curriculum, a song library, microphone input for acoustic pianos, a phone
version. Each would make onezan a weaker copy of the subscription apps. Say so in the README.

### Now

1. **The RELEASE.md hand checklist** on Linux and real Windows. Nothing below matters if a new
   user trips in the first five minutes.
2. **A crashing plugin is survivable.** Before scanning or loading a plugin, write down which
   one; if onezan dies there, skip that plugin on the next start and say why in the window. One
   bad plugin then can't break every start. A scan cache comes with it and speeds up starting.
   *Done on `polish-0.3` (2026-11-27); waiting for a hand check.*
3. **The first run explains itself.** With no keyboard plugged in, onezan points to Scale,
   Learn Song and the on-screen keyboard instead of showing an empty state.
   *Done on `polish-0.3` (2026-11-27): C major on a first start, tips in the line above the
   keyboard, a note in Learn Song without a song, Surge XT suggested without a plugin.*

### Deepen the niche

4. **Scales as exercises.** onezan sees the timing and velocity of every note, so it can score
   how even a scale is; no other app does that. A tempo ladder (clean at 60, then 66, ...),
   hands separately, contrary motion. First in line.
   *Started on `polish-0.3` (2026-11-27), see docs/research/learning-scales.md for the
   teaching behind it. Done: hands (together an octave apart, one hand, contrary motion) and
   1 to 4 octaves; evenness after a run (timing, loudness, hands apart, lean); the tempo
   ladder with the fastest clean tempo in the scales window.* Next, from the research:
   - ~~**Notes per beat (2, 3, 4) at a fixed beat.**~~ Done: past 208 the ladder goes to 2,
     then 4 notes a click, up to about 10.7 notes a second.
   - **Where the unevenness is:** per position in the scale ("every right-hand thumb is early
     and loud"), the thumb crossings above all.
   - **Rhythm and accent variants** (dotted, reverse-dotted, groups of 3 or 4), then even
     again; staccato and dynamics (crescendo up, diminuendo down) checked from MIDI.
   - **Stages as presets** (one octave hands separately, contrary motion, two octaves hands
     together, ...) and a daily rotation of 2 to 4 keys.
5. **Exam scale lists.** Arpeggios, and ready-made sets such as "ABRSM Grade 3" or "RCM Level 5
   scales". A specific, findable audience with a reason to pick onezan.
6. **Falling notes, the cheap fixes that matter most.** Follow tempo changes in the file, loop
   a section, slow a song down. Not the rest of Synthesia's feature list.
7. **Plugins in their own process.** Only if people report crashes that item 2 doesn't cover.

## Part 2: getting found

### Now

1. **The repo says what onezan is.** The README's first line says what is different ("Drill
   every scale with the right fingering, through your own VST instrument"); a repo description
   and topics (`piano`, `midi`, `vst3`, `linux-audio`, `music-education`); a short GIF at the
   top of the README.
2. **Packages.** AUR first (easy, and onezan is developed on Arch). Then Flathub, the biggest
   way Linux users find apps: check early that the sandbox can be allowed to read the VST3
   folders (`~/.vst3`, `/usr/lib/vst3`, `$VST3_PATH`). On Windows: winget or Scoop.

### At the release

3. **Post where this audience already is**, one post written for each place: the LinuxMusicians
   forum, r/linuxaudio, r/pianolearning, r/piano, a KVR Audio product listing, AlternativeTo
   (as an alternative to Synthesia and Simply Piano), the Pianoteq forum, Show HN and r/rust
   (the Rust and egui angle).
4. **A 1 to 2 minute demo video**: plug in, pick a scale, play through Surge XT. Every post
   above links it.

### The longest payoff

5. **A website with one page per scale.** People search "B flat major scale fingering" every
   day. 48 static pages generated from the same tested fingering data: the keyboard picture,
   both hands, the sources, and "practice this with onezan". Accurate, doesn't age, and brings
   exactly the right people. GitHub Pages is enough.
6. **Teachers.** One teacher who recommends onezan brings a studio of students. The fingering
   sources are what earns their trust: give them their own page on the site.

## Open questions

- Do packaging and the website count as release work under the scope reset, or wait until
  after it? (They are not features of the app.)
- Flathub at the release, or AUR first and Flathub later?
