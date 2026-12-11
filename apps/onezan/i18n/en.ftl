# onezan's UI text in English: the reference. Every message here is in every other language too
# (the tests check it), with the same variables. Decimals come in as text, already written the
# language's way. See src/i18n.rs.

## Tests

test-plural = { $n ->
    [one] { $n } note
   *[other] { $n } notes
}

## Music: note naming, keys, scales, chords, intervals (src/names.rs). $tonic and $root are
## note names written the user's way; $lower is the same in lower case, for languages that
## write minor keys so (German: fis-Moll).

naming-abc = C D E F G A B
naming-ahc = C D E F G A H (Cis, Es, B for B flat)
naming-doremi = Do Re Mi Fa Sol La Si

key-major = { $tonic } major
key-minor = { $tonic } minor
scale-major = { $tonic } major
scale-natural-minor = { $tonic } natural minor
scale-harmonic-minor = { $tonic } harmonic minor
scale-melodic-minor = { $tonic } melodic minor

hands-together = hands together
hands-right = right hand
hands-left = left hand
hands-contrary = contrary motion
hand-right = Right hand
hand-left = Left hand

chord-major = { $root } major
chord-minor = { $root } minor
chord-dim = { $root } diminished
chord-aug = { $root } augmented
chord-sus4 = { $root } suspended fourth
chord-sus2 = { $root } suspended second
chord-7 = { $root } dominant seventh
chord-maj7 = { $root } major seventh
chord-m7 = { $root } minor seventh
chord-m7b5 = { $root } half-diminished seventh
chord-dim7 = { $root } diminished seventh
chord-6 = { $root } major sixth
chord-m6 = { $root } minor sixth
chord-mmaj7 = { $root } minor-major seventh
chord-7sus4 = { $root } dominant seventh suspended fourth
chord-add9 = { $root } added ninth
chord-madd9 = { $root } minor added ninth
chord-9 = { $root } dominant ninth
chord-maj9 = { $root } major ninth
chord-m9 = { $root } minor ninth
chord-inversion = { $chord }, { $n ->
    [1] first
    [2] second
   *[3] third
} inversion
chord-bass = { $chord }, { $bass } in the bass

interval-unison = unison
interval-minor-second = minor second
interval-major-second = major second
interval-minor-third = minor third
interval-major-third = major third
interval-fourth = perfect fourth
interval-tritone = tritone
interval-fifth = perfect fifth
interval-minor-sixth = minor sixth
interval-major-sixth = major sixth
interval-minor-seventh = minor seventh
interval-major-seventh = major seventh
interval-octave = octave

## Sight reading: lessons, layers, moves

lesson-position = { $hand }, { $note } position
lesson-position-wide = { $hand }, { $note } position, 4ths and 5ths
lesson-treble-staff = { $hand }, the treble staff
lesson-bass-staff = { $hand }, the bass staff
lesson-ledger-lines = { $hand }, ledger lines
lesson-key = { $hand }, { $key }
lesson-key-with = { $hand }, { $key } with { $note }

layer-step = step
layer-third = 3rd
layer-fourth = 4th
layer-fifth = 5th
layer-wide = 6th+
layer-first = first
layer-after-step = after a step
layer-after-third = after a 3rd
layer-after-fourth = after a 4th
layer-after-fifth = after a 5th
layer-after-wide = after a 6th or more
layer-after-first = as a line's first note

moves-steps = steps
moves-skips = skips (3rds)
moves-fourths = 4ths
moves-fifths = 5ths

## The main window

chord-line-empty = Play a chord to see its name and fingering
key-space = Space
history-off = Practice history is off (see the log): nothing is kept

## Learn sight reading (src/features/sight_reading.rs)

reading-name = Learn sight reading
reading-hint = Read music from the staff: onezan picks what to read next and brings in new notes as the ones so far become secure
reading-progress = Progress
reading-progress-hint = Where you are, what comes next and why, and the days read
reading-start = Play the notes as you read them
reading-review = Review: { $lesson }
reading-back = Back to { $lesson }
reading-review-tab = Review · { $lesson }
reading-lesson-done = Lesson done!
reading-every-note-secure = Every note secure
reading-next-lesson = Next lesson
reading-key-to-start = Space or a key to start
reading-key-to-start-count-in = Space or a key to start (four clicks count in)
reading-now-on-beat = Now on the beat
reading-beat-about = The same notes, now with the click at { $bpm } a minute, slower than you read them waiting. Keep going: a wrong note is fine, stopping is not. Two good lines in a row (7 of 8 on time) and the click gets faster; clean at { $goal }, the lesson is done.
reading-beat-missed = { $n } missed
reading-beat-streak = { $clean } of { $streak } good in a row
reading-beat-line = On the beat: { $bpm } a minute, to { $goal }   ·   { $streak }
reading-each-note = each note { $after }
reading-counts = today { $today ->
    [one] { $today } note
   *[other] { $today } notes
}   ·   all told { $total }
reading-position-free = Beyond one position: the hand moves with the music, so no fingering is given. Use what is comfortable.
reading-position = A five-finger position: thumb on { $thumb }, little finger on { $little }, one finger for each key between. The hand stays there for the whole lesson, so each note keeps its finger. A phrase's first note shows it, until you know the note.

news-lesson = New: { $lesson }
news-note = New note: { $note }
news-moves = Now with { $moves } ({ $lesson })
news-beat = Now on the beat: { $bpm } a minute
news-faster = Faster: { $bpm } a minute
news-slower = Slower: { $bpm } a minute

summary-paced = { $right } of { $notes } on time
summary-waiting = { $right } of { $notes } right first time
summary-waiting-time = { $right } of { $notes } right first time, { $secs } s a note

## Free play (src/features/free.rs)

free-name = Free play
free-hint = Just play: the notes rise from the keys, or are written on the staff, as you play. Nothing is judged or counted as practice
free-clear = Clear
free-clear-hint = Start again with nothing written
free-nothing-judged = Nothing is judged. Space: the metronome
free-play-staff = Play: each note or chord is written down as a quarter note
free-play-falling = Play: the notes rise from the keys, at the metronome's tempo

## Practice runs and the results card (src/features/practice.rs). $start is the key that
## starts, "Space".

practice-wait = Wait for me
practice-wait-hint = The notes stop at the keys until you play them, with no metronome
practice-play = Play the notes
practice-play-hint = While it runs (Start or Space), the app plays the notes through the instrument, to listen along
practice-score = { $hit } / { $all }   streak { $streak }
practice-stopped-idle = Stopped: a line went by unplayed. { $start }: start again, with the metronome
practice-start-wait-staff = { $start }: start. The music waits for each note until you play it.
practice-start-wait = { $start }: start. The notes wait at the keys until you play them.
practice-start-silent = { $start }: start. The metronome keeps the time, unheard.
practice-start = { $start }: start, with the metronome
practice-played = { $played } of { $notes } notes played
practice-on-time = { $played } of { $notes } notes on time
practice-best-streak = best streak { $streak }  ·  { $again }: again

gauge-timing = Timing evenness
gauge-lean = Early · late
gauge-loudness = Loudness evenness
gauge-hands = Hands together
gauge-timing-value = ±{ $ms } ms
gauge-lean-on-beat = on the beat
gauge-lean-late = { $ms } ms late
gauge-lean-early = { $ms } ms early
gauge-loudness-value = ±{ $v }
gauge-hands-value = { $ms } ms apart

## Learn scales (src/features/scales.rs)

scales-name = Learn scales
scales-hint = The chosen scale with its fingering: hands, octaves, a tempo ladder, a score at the end
scales-none = none
scales-button = Scale: { $scale }
scales-button-hint = Choose the scale, in a window of its own, with how much each was practised
scales-choose = Choose a scale: the Scale button above
scales-start = Space or a { $chord } chord
scales-order = Order
scales-order-learning = Learning order
scales-order-name = Name
scales-no-scale = No scale
scales-hands-hint = How the scale is played: hands together (an octave apart), one hand alone, or in contrary motion (both thumbs on the key-note, the hands moving apart and back)
scales-octaves = { $n ->
    [one] { $n } octave
   *[other] { $n } octaves
}
scales-octaves-hint = How far the scale goes up and back down (contrary motion: at most 2)
scales-per-beat = { $n } a click
scales-per-beat-hint = Notes to each click of the metronome. The tempo ladder goes to 2 and then 4 past the fastest click (208), at half the click tempo, so the scale keeps getting faster
scales-col-key = Key
scales-col-scale = Scale
scales-col-time = Time spent
scales-col-last = Last played
scales-col-clean = Clean at
scales-col-clean-hint = The fastest metronome tempo the scale was played clean at ({ $hands }, { $octaves }), playing along with the metronome: every note on time, the timing within ±{ $ms } ms
scales-favorites = Favorites
scales-all = All scales

signature-none = No sharps or flats
signature-sharps = { $n ->
    [one] { $n } sharp
   *[other] { $n } sharps
}
signature-flats = { $n ->
    [one] { $n } flat
   *[other] { $n } flats
}

spent-secs = { $s } s
spent-mins = { $min } min
spent-hours = { $h } h { $min } min
ago-now = just now
ago-mins = { $min } min ago
ago-hours = { $h } h ago
ago-yesterday = yesterday
ago-days = { $days } days ago

speed-per-beat = { $bpm }, { $n ->
    [2] two
   *[other] { $n }
} notes a click
verdict-next = Clean at { $now }: next { $next }
verdict-top = Clean at { $now }, the top of the ladder
verdict-down = Many notes missed: down to { $next }
verdict-again = Not clean yet (every note on time, timing within ±{ $ms } ms): again at { $now }

## Learn a song (src/features/song.rs)

song-name = Learn a song
song-hint = A MIDI file falls onto the keys (or shows on the staff), to play along
song-label = Song: { $name }
song-fingering = Fingering
song-fingering-hint = The key's scale with its fingering on the keys
song-hands = Practise: { $hands }
song-hands-hint = Practise one hand alone: Wait for me waits only for its notes, and only they are scored. The other hand's notes are drawn faint and the app plays them, to play along with. Which hand plays a note comes from the file: its parts' names, else followed through the notes.
song-click = Click
song-click-hint = The metronome heard while playing along (the notes keep its time either way)
song-close = Close
song-close-hint = Close the song
song-open = Open song…
song-open-hint = A MIDI file (.mid); or drop one on the window
song-or-drop = or drop a MIDI file here
song-nothing = Open a song: a MIDI file, or drop one here
song-key = Key: { $key }
song-key-none = none
song-key-file = { $key } (the file's)
song-key-guessed = { $key } (guessed)
song-key-hint = The key the song is written in: its key signature on the staff, and how its notes are spelled. The file's, when it gives one; else guessed from the notes; or any key.
song-dialog-title = Open a song
song-dialog-filter = MIDI files
song-no-dialog = no file dialog: { $why }
song-cannot-read = cannot read { $path }: { $why }
song-not-midi = { $name }: not a MIDI file ({ $why })
song-no-notes = { $name }: the file has no notes

## The sight-reading progress window (src/reading_view.rs)

rv-grid-title = Each note, by how it was come to
rv-grid-title-hint = A note right after a step may be the direction followed; after a skip or as a line's first note it has to be known. Framed: what this step waits for.
rv-waits-for = What this step waits for
rv-everything-else = Everything else read
rv-review-share = Earlier lessons are reviewed in about { $share }% of phrases, the one most in need first.
rv-way = The way through the lessons
rv-by-day = By day
rv-how = How onezan decides
rv-step-of = Step { $n } of { $all }: { $lesson }
rv-read-counts = { $total } notes read, { $today } today, in { $phrases } phrases
rv-adds-start = { $notes } in { $moves }
rv-adds-beat = on the beat, with the click
rv-last-step = The last step: every lesson is in. The notes keep coming back for review.
rv-next = Next: { $what }
rv-beat-now = On the beat now, at { $bpm } a minute. Two good lines in a row ({ $clean }% on time or better) make the click faster, two missed ones slower; two good lines at { $goal } finish the lesson. Lines played waiting do not count here. Now: { $good } good, { $missed } missed in a row.
rv-after-next-phrase = Comes in after the next phrase.
rv-comes-in-when = It comes in once every note of this step is secure the way the step reads it: after a step, a 3rd, ... (a note known after steps can still be a guess after skips). Still to go:
rv-col-after = After
rv-col-after-hint = How the note was come to: the move into it, or as a line's first note
rv-col-after-graded-hint = How it was come to: the move into it, or as a line's first note. Each is graded apart
rv-cell = { $note }: { $tries } tries
rv-cell-waited = { $note }: { $tries } tries (the step waits for this)
rv-short-tries = { $n } of { $min } tries
rv-short-right = { $right }% right first time, needs { $need }%
rv-short-time = { $secs } s a note, needs { $need } s or less
rv-col-note = Note
rv-col-note-hint = The note, on its staff
rv-col-tries = Tries
rv-col-tries-hint = Counted: the last { $recent } at most; secure needs at least { $min }
rv-col-right = Right
rv-col-right-hint = First key right (waiting) or on time (playing along); secure needs { $need }%
rv-col-time = Time
rv-col-time-hint = Median time to the first key, waiting; secure needs { $need } s or less
rv-col-strength = Strength
rv-col-strength-hint = Right × speed × tries so far; green when secure
rv-col-review = Review
rv-col-review-hint = Spaced repetition: when it is due again; a good answer once due moves it up a box, a wrong or slow one down two
rv-col-picked = Picked
rv-col-picked-hint = How often phrases pick it against the others: weak, barely tried and due notes more
rv-note-hover = { $lesson } ({ $clef })
rv-all-told = { $n } all told
rv-review-new = new
rv-review-due = due
rv-review-in = in { $span }
rv-at-once = at once
rv-box = Box { $n } of { $of }: { $after } after a good answer
rv-weight = Weight { $weight }
rv-reached = Reached { $when }
rv-nothing-read = Nothing read yet
rv-day = Day
rv-day-waiting = Waiting
rv-day-right = Right
rv-day-time = Time
rv-day-along = Along
rv-day-on-time = On time
rv-rule-secure = A note is secure when, over its last { $recent } tries (at least { $min }), the first key was right { $right }% of the time and the median time to it was { $secs } s or less. Played along, on time counts as right and fast enough.
rv-rule-next = The next note (or lesson, or larger move) comes in once every note of the step is secure, one at a time, in the order the method books use.
rv-rule-layers = Each note is graded apart by how it was come to: after a step (or the same note), a 3rd, a 4th, a 5th, a 6th or more, or as a line's first note. Right after a step can be the direction followed; a larger move asks which note it is. A step is passed when every note is secure on the layer it teaches: after a step at first, after a 3rd once skips come in, after a 5th (or as far as the position allows) at 5ths. Phrases bring a note weak on a layer more often that way.
rv-rule-pause = Waiting, a note that took over { $secs } s was a pause: it counts as right or wrong, its time does not.
rv-rule-review-share = About { $share }% of phrases come from the current step, the rest review an earlier lesson, the one most in need.
rv-rule-picking = Within a phrase, notes are picked in proportion to how much they need practice: weak (wrong, slow or barely tried) and due for review come up more, the weakest about seven times as often as a secure one. A note just come in appears at least twice.
rv-rule-boxes = Review boxes: { $boxes }. A good answer once a note is due moves it up a box (more in the same sitting do not); a wrong or slow one drops it two.
rv-rule-away = A line played along with no key struck is not counted (you were away, not wrong).

clef-treble = treble clef
clef-bass = bass clef
span-under-minute = under a minute
span-mins = { $n } min
span-hours = { $n } h
span-days = { $n } days
ago-today = today

## Start, the bar and the Options window (src/gui.rs)

start-failed-title = onezan cannot start
start-failed = onezan could not open its window.

    { $reason }
start-failed-opengl = onezan draws its window with OpenGL 2.0 or newer, which comes with the graphics card's driver. Without a proper driver (often so in a virtual machine) there is none. Installing the driver for the graphics card should help.
bar-none = none
bar-instrument = Instrument: { $name }
bar-instrument-hint = Click to choose another.

    { $about }
bar-midi-waiting = plug in a keyboard
bar-mode-hint = What onezan is for now: learn a song, scales or sight reading, play freely, or edit the sound
bar-options = Options
bar-options-hint = Audio output, MIDI timing, language, the click's sound and profiles, in a window of its own
edit-instrument = Edit instrument
edit-instrument-hint = The instrument's own window, to change its sound (what the feature was doing goes on)
audio-automatic-choice = the automatic choice
audio-failed = { $name } did not work ({ $why }); playing through the automatic choice

options-metronome = Metronome
options-no-audio = No audio: nothing to set.
options-audio = Audio output
options-in-use = In use: { $what }
options-timing = MIDI timing
options-calibration = Timing calibration
options-reading = Sight reading
options-falling-names = Falling note names
options-falling-names-hint = Each note you get past drops its name from the staff
options-language = Language
options-language-hint = The language of onezan's window. Automatic: the system's, when onezan has it, else English
options-note-names = Note names
options-note-names-hint = How notes, keys and chords are named: C D E F G A B (English), C D E F G A H (German: Cis, Es, B for B flat) or Do Re Mi. Automatic: the way the language's learners are taught
options-automatic = Automatic: { $choice }
options-appearance = Appearance
options-dark = Dark
options-light = Light
options-profiles = Profiles
ok = OK
cancel = Cancel
volume = Volume
run-start = ▶ Start
run-stop = ■ Stop
view-falling = Falling notes
view-falling-hint = The notes fall onto the keys
view-staff = Staff
view-staff-hint = The notes in music notation, a page at a time

instrument-switch-failed = Could not switch: { $why }
instrument-none-started = no instrument could be started
instrument-no-window = { $name }

    Its own window cannot be shown here: { $why }
instruments-rescan = Rescan
instruments-rescan-hint = Look for instruments again, after installing one
instruments-installed = { $n } installed
instruments-none-found = No VST3 instruments found in:
    { $dirs }
instruments-all = All instruments
instrument-crashed = { $name }   (crashed onezan)
instrument-crashed-hint = { $path }
    It crashed onezan { $during } last time, so it is not loaded by itself. Click to try it again.
instruments-skipped = Skipped
instruments-skipped-hint = These crashed onezan while it looked at them, so they are left out
instruments-skipped-one = { $path }
    It crashed onezan while it was scanned.
instruments-try-again = Try again
instruments-try-again-hint = Look at it again now. If it crashes onezan again, it is skipped again at the next start.
activity-scanning = while it was scanned
activity-loading = while it was loading
activity-editor = while it opened its editor
piano-name = Built-in piano
piano-credit = FreePats "Upright Piano KW", a Kawai upright piano (public domain)
piano-built-in-hint = Built into onezan: a Kawai upright piano (public domain)
piano-fallback = No VST3 instrument could be loaded. Install one and choose it under Instrument for other sounds: a free one to start with is Surge XT.

metronome-tap = Tap
metronome-tap-hint = Tap the tempo: click in time, or press T (a pause of 3 s starts over)
metronome-tempo-hint = Tempo: drag, scroll or type
metronome-switch-hint = Metronome: start or stop
metronome-sound = Sound
click-tick = Tick
click-wood = Woodblock
click-beep = Beep
pedal = Pedal
pedal-hint = Click to hold the sustain pedal down; click again, or release the real pedal, to let go
menu-choose = Click to choose.
menu-choose-about = Click to choose.

    { $about }
midi-automatic = Automatic: the first keyboard found
midi-none = No MIDI inputs: plug in a keyboard
audio-automatic = Automatic: the lowest latency this system offers
timing-auto = Auto: exact when blocks are short, else immediate
timing-exact = Exact: notes keep their spacing, one block later
timing-immediate = Immediate: no extra delay, but uneven
explain-not-used = · { $name }
        not used: { $why }
explain-unavailable = · { $name }
        unavailable: { $why }
explain-nothing = nothing found

profiles-about = For people sharing this computer: each has their own practice history, lessons, instrument and sound, metronome, language and theme. Audio and keyboard are shared.
profiles-delete-confirm = Delete { $name } and their practice history?
profiles-delete = Delete
profiles-rename = Rename
profiles-first-stays = The first profile stays: rename it instead
profiles-switch-first = Switch to another profile first
profiles-name = Name
profiles-add = Add profile
profiles-add-hint = A new profile, starting fresh; onezan switches to it
profiles-menu-hint = Whose practice this is: click to switch to someone else

calibration-running = Play any key on each click: { $n } of { $of }
calibration-stop = Stop
calibration-not-done = Not calibrated: notes are judged as they arrive
calibration-calibrate = Calibrate
calibration-hint = The metronome clicks at { $bpm }: play any key on each click, { $clicks } times after the first two. onezan measures how late your notes arrive after the click you hear (sound out, MIDI in, Bluetooth headphones, your own habit) and takes it off when judging timing. Again after changing the audio output or headphones.
calibration-reset = Reset
calibration-delay-unknown = The audio system does not say how long until a click is heard: calibrate for that
calibration-delay = The audio system reports { $ms } ms until a click is heard: already allowed for
calibration-uneven = The notes were too uneven to measure (±{ $ms } ms): try again, as steadily as you can
calibration-none = Your notes arrive with the click: nothing to correct
calibration-late = Your notes arrive { $ms } ms after the click you hear: taken off when judging
calibration-early = Your notes arrive { $ms } ms before the click you hear: added when judging

## Tips, favorites, profiles (src/tips.rs, src/widgets.rs, src/profiles.rs)

tip-keyboard = No keyboard yet: plug one in, or click the keys below to try it
tip-scale = Play { $scale }: right hand blue, left hand orange. Another scale: Scale, in Learn scales
tip-metronome = Space starts the metronome, T taps the tempo
tip-learn-song = The purple button: learn a song, scales or sight reading
favorite-add = Add to favorites
favorite-remove = Remove from favorites
profiles-player = Player { $n }
