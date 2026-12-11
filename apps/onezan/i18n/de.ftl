# Die Texte von onezan auf Deutsch. Jede Meldung aus en.ftl steht auch hier, mit denselben
# Variablen (die Tests prüfen das). Siehe src/i18n.rs.

## Tests

test-plural = { $n ->
    [one] { $n } Note
   *[other] { $n } Noten
}

## Musik: Notennamen, Tonarten, Tonleitern, Akkorde, Intervalle (src/names.rs). $tonic und
## $root sind Notennamen in der Schreibweise des Benutzers; $lower dasselbe kleingeschrieben
## (Moll: fis-Moll).

naming-abc = C D E F G A B (englisch)
naming-ahc = C D E F G A H (Cis, Es, B für das erniedrigte H)
naming-doremi = Do Re Mi Fa Sol La Si

key-major = { $tonic }-Dur
key-minor = { $lower }-Moll
scale-major = { $tonic }-Dur
scale-natural-minor = { $lower }-Moll natürlich
scale-harmonic-minor = { $lower }-Moll harmonisch
scale-melodic-minor = { $lower }-Moll melodisch

hands-together = beide Hände
hands-right = rechte Hand
hands-left = linke Hand
hands-contrary = Gegenbewegung
hand-right = Rechte Hand
hand-left = Linke Hand

chord-major = { $root }-Dur
chord-minor = { $lower }-Moll
chord-dim = { $root } vermindert
chord-aug = { $root } übermäßig
chord-sus4 = { $root } mit Quartvorhalt
chord-sus2 = { $root } mit Sekundvorhalt
chord-7 = { $root }-Dominantseptakkord
chord-maj7 = { $root }-Dur mit großer Septime
chord-m7 = { $lower }-Moll mit kleiner Septime
chord-m7b5 = { $root } halbvermindert
chord-dim7 = { $root } verminderter Septakkord
chord-6 = { $root }-Dur mit Sexte
chord-m6 = { $lower }-Moll mit Sexte
chord-mmaj7 = { $lower }-Moll mit großer Septime
chord-7sus4 = { $root }-Dominantseptakkord mit Quartvorhalt
chord-add9 = { $root }-Dur mit None
chord-madd9 = { $lower }-Moll mit None
chord-9 = { $root }-Dominantnonakkord
chord-maj9 = { $root }-Dur mit großer Septime und None
chord-m9 = { $lower }-Moll mit kleiner Septime und None
chord-inversion = { $chord }, { $n }. Umkehrung
chord-bass = { $chord }, { $bass } im Bass

interval-unison = Prime
interval-minor-second = kleine Sekunde
interval-major-second = große Sekunde
interval-minor-third = kleine Terz
interval-major-third = große Terz
interval-fourth = reine Quarte
interval-tritone = Tritonus
interval-fifth = reine Quinte
interval-minor-sixth = kleine Sexte
interval-major-sixth = große Sexte
interval-minor-seventh = kleine Septime
interval-major-seventh = große Septime
interval-octave = Oktave

## Blattspiel: Lektionen, Ebenen, Sprünge

lesson-position = { $hand }, { $note }-Lage
lesson-position-wide = { $hand }, { $note }-Lage, Quarten und Quinten
lesson-treble-staff = { $hand }, das ganze System im Violinschlüssel
lesson-bass-staff = { $hand }, das ganze System im Bassschlüssel
lesson-ledger-lines = { $hand }, Hilfslinien
lesson-key = { $hand }, { $key }
lesson-key-with = { $hand }, { $key } mit { $note }

layer-step = Schritt
layer-third = Terz
layer-fourth = Quarte
layer-fifth = Quinte
layer-wide = Sexte+
layer-first = erste
layer-after-step = nach einem Schritt
layer-after-third = nach einer Terz
layer-after-fourth = nach einer Quarte
layer-after-fifth = nach einer Quinte
layer-after-wide = nach einer Sexte oder mehr
layer-after-first = als erste Note einer Zeile

moves-steps = Schritte
moves-skips = Terzsprünge
moves-fourths = Quarten
moves-fifths = Quinten

## Das Hauptfenster

chord-line-empty = Spiel einen Akkord, um seinen Namen und Fingersatz zu sehen
key-space = Leertaste
history-off = Der Übungsverlauf ist aus (siehe Log): Es wird nichts gespeichert

## Blattspiel lernen (src/features/sight_reading.rs)

reading-name = Blattspiel lernen
reading-hint = Noten vom Blatt lesen: onezan wählt, was als Nächstes kommt, und bringt neue Noten, sobald die bisherigen sicher sitzen
reading-progress = Fortschritt
reading-progress-hint = Wo du stehst, was als Nächstes kommt und warum, und die gelesenen Tage
reading-start = Spiel die Noten, während du sie liest
reading-review = Wiederholung: { $lesson }
reading-back = Zurück zu: { $lesson }
reading-review-tab = Wiederholung · { $lesson }
reading-lesson-done = Lektion geschafft!
reading-every-note-secure = Jede Note sitzt
reading-next-lesson = Nächste Lektion
reading-key-to-start = Leertaste oder eine Taste zum Starten
reading-key-to-start-count-in = Leertaste oder eine Taste zum Starten (vier Klicks zählen ein)
reading-now-on-beat = Jetzt im Takt
reading-beat-about = Dieselben Noten, jetzt mit dem Klick bei { $bpm } pro Minute, langsamer als beim Lesen mit Warten. Spiel weiter: Ein falscher Ton ist in Ordnung, Anhalten nicht. Zwei gute Zeilen hintereinander (7 von 8 im Takt), und der Klick wird schneller; sauber bei { $goal }, und die Lektion ist geschafft.
reading-beat-missed = { $n } verpasst
reading-beat-streak = { $clean } von { $streak } gut hintereinander
reading-beat-line = Im Takt: { $bpm } pro Minute, bis { $goal }   ·   { $streak }
reading-each-note = jede Note { $after }
reading-counts = heute { $today ->
    [one] { $today } Note
   *[other] { $today } Noten
}   ·   insgesamt { $total }
reading-position-free = Über eine Lage hinaus: Die Hand bewegt sich mit der Musik, deshalb steht kein Fingersatz da. Nimm, was bequem ist.
reading-position = Eine Fünffingerlage: Daumen auf { $thumb }, kleiner Finger auf { $little }, ein Finger für jede Taste dazwischen. Die Hand bleibt die ganze Lektion dort, so behält jede Note ihren Finger. Die erste Note einer Phrase zeigt ihn, bis du die Note kennst.

news-lesson = Neu: { $lesson }
news-note = Neue Note: { $note }
news-moves = Jetzt mit { $moves } ({ $lesson })
news-beat = Jetzt im Takt: { $bpm } pro Minute
news-faster = Schneller: { $bpm } pro Minute
news-slower = Langsamer: { $bpm } pro Minute

summary-paced = { $right } von { $notes } im Takt
summary-waiting = { $right } von { $notes } auf Anhieb richtig
summary-waiting-time = { $right } von { $notes } auf Anhieb richtig, { $secs } s pro Note

## Freies Spiel (src/features/free.rs)

free-name = Freies Spiel
free-hint = Einfach spielen: Die Noten steigen aus den Tasten auf oder werden ins Notensystem geschrieben, während du spielst. Nichts wird bewertet oder als Übung gezählt
free-clear = Leeren
free-clear-hint = Neu anfangen, ohne Geschriebenes
free-nothing-judged = Nichts wird bewertet. Leertaste: das Metronom
free-play-staff = Spiel: Jede Note und jeder Akkord wird als Viertelnote aufgeschrieben
free-play-falling = Spiel: Die Noten steigen aus den Tasten auf, im Tempo des Metronoms

## Übungsdurchläufe und die Ergebniskarte (src/features/practice.rs). $start ist die Taste
## zum Starten, „Leertaste".

practice-wait = Auf mich warten
practice-wait-hint = Die Noten halten an den Tasten an, bis du sie spielst, ohne Metronom
practice-play = Noten vorspielen
practice-play-hint = Während es läuft (Start oder Leertaste), spielt die App die Noten über das Instrument, zum Mithören
practice-score = { $hit } / { $all }   Serie { $streak }
practice-stopped-idle = Angehalten: Eine Zeile ging ungespielt vorbei. { $start }: neu starten, mit Metronom
practice-start-wait-staff = { $start }: Start. Die Musik wartet bei jeder Note, bis du sie spielst.
practice-start-wait = { $start }: Start. Die Noten warten an den Tasten, bis du sie spielst.
practice-start-silent = { $start }: Start. Das Metronom hält den Takt, unhörbar.
practice-start = { $start }: Start, mit Metronom
practice-played = { $played } von { $notes } Noten gespielt
practice-on-time = { $played } von { $notes } Noten im Takt
practice-best-streak = beste Serie { $streak }  ·  { $again }: noch einmal

gauge-timing = Gleichmäßiges Timing
gauge-lean = Früh · spät
gauge-loudness = Gleichmäßige Lautstärke
gauge-hands = Hände zusammen
gauge-timing-value = ±{ $ms } ms
gauge-lean-on-beat = auf dem Schlag
gauge-lean-late = { $ms } ms zu spät
gauge-lean-early = { $ms } ms zu früh
gauge-loudness-value = ±{ $v }
gauge-hands-value = { $ms } ms auseinander

## Tonleitern lernen (src/features/scales.rs)

scales-name = Tonleitern lernen
scales-hint = Die gewählte Tonleiter mit ihrem Fingersatz: Hände, Oktaven, eine Tempoleiter, eine Bewertung am Ende
scales-none = keine
scales-button = Tonleiter: { $scale }
scales-button-hint = Die Tonleiter wählen, in einem eigenen Fenster, mit der Übungszeit für jede
scales-choose = Wähle eine Tonleiter: der Knopf „Tonleiter“ oben
scales-start = Leertaste oder ein { $chord }-Akkord
scales-order = Reihenfolge
scales-order-learning = Lernreihenfolge
scales-order-name = Name
scales-no-scale = Keine Tonleiter
scales-hands-hint = Wie die Tonleiter gespielt wird: beide Hände (eine Oktave auseinander), eine Hand allein oder in Gegenbewegung (beide Daumen auf dem Grundton, die Hände bewegen sich auseinander und zurück)
scales-octaves = { $n ->
    [one] { $n } Oktave
   *[other] { $n } Oktaven
}
scales-octaves-hint = Wie weit die Tonleiter hinauf und wieder hinunter geht (Gegenbewegung: höchstens 2)
scales-per-beat = { $n } pro Klick
scales-per-beat-hint = Noten pro Klick des Metronoms. Die Tempoleiter geht nach dem schnellsten Klick (208) zu 2 und dann 4, beim halben Klicktempo, damit die Tonleiter immer schneller wird
scales-col-key = Vorzeichen
scales-col-scale = Tonleiter
scales-col-time = Übungszeit
scales-col-last = Zuletzt gespielt
scales-col-clean = Sauber bei
scales-col-clean-hint = Das schnellste Metronomtempo, bei dem die Tonleiter sauber gespielt wurde ({ $hands }, { $octaves }), mit dem Metronom: jede Note im Takt, das Timing innerhalb von ±{ $ms } ms
scales-favorites = Favoriten
scales-all = Alle Tonleitern

signature-none = Keine Vorzeichen
signature-sharps = { $n ->
    [one] { $n } Kreuz
   *[other] { $n } Kreuze
}
signature-flats = { $n } b

spent-secs = { $s } s
spent-mins = { $min } min
spent-hours = { $h } h { $min } min
ago-now = gerade eben
ago-mins = vor { $min } min
ago-hours = vor { $h } h
ago-yesterday = gestern
ago-days = vor { $days } Tagen

speed-per-beat = { $bpm }, { $n ->
    [2] zwei
   *[other] { $n }
} Noten pro Klick
verdict-next = Sauber bei { $now }: als Nächstes { $next }
verdict-top = Sauber bei { $now }, die Spitze der Leiter
verdict-down = Viele Noten verpasst: zurück auf { $next }
verdict-again = Noch nicht sauber (jede Note im Takt, Timing innerhalb von ±{ $ms } ms): noch einmal bei { $now }

## Ein Stück lernen (src/features/song.rs)

song-name = Ein Stück lernen
song-hint = Eine MIDI-Datei fällt auf die Tasten (oder steht im Notensystem), zum Mitspielen
song-label = Stück: { $name }
song-fingering = Fingersatz
song-fingering-hint = Die Tonleiter der Tonart mit ihrem Fingersatz auf den Tasten
song-hands = Üben: { $hands }
song-hands-hint = Eine Hand allein üben: „Auf mich warten“ wartet nur auf ihre Noten, und nur sie werden gezählt. Die Noten der anderen Hand sind blass gezeichnet, und die App spielt sie, zum Mitspielen. Welche Hand eine Note spielt, kommt aus der Datei: aus den Namen ihrer Stimmen, sonst den Noten entlang verfolgt.
song-click = Klick
song-click-hint = Das Metronom beim Mitspielen hören (die Noten halten seinen Takt so oder so)
song-close = Schließen
song-close-hint = Das Stück schließen
song-open = Stück öffnen…
song-open-hint = Eine MIDI-Datei (.mid); oder eine aufs Fenster ziehen
song-or-drop = oder eine MIDI-Datei hierher ziehen
song-nothing = Öffne ein Stück: eine MIDI-Datei, oder zieh eine hierher
song-key = Tonart: { $key }
song-key-none = keine
song-key-file = { $key } (aus der Datei)
song-key-guessed = { $key } (geschätzt)
song-key-hint = Die Tonart, in der das Stück steht: seine Vorzeichen im Notensystem und wie seine Noten geschrieben werden. Die aus der Datei, wenn sie eine angibt; sonst aus den Noten geschätzt; oder eine beliebige.
song-dialog-title = Ein Stück öffnen
song-dialog-filter = MIDI-Dateien
song-no-dialog = kein Dateidialog: { $why }
song-cannot-read = { $path } lässt sich nicht lesen: { $why }
song-not-midi = { $name }: keine MIDI-Datei ({ $why })
song-no-notes = { $name }: Die Datei enthält keine Noten

## Das Fortschrittsfenster des Blattspiels (src/reading_view.rs)

rv-grid-title = Jede Note, danach, wie sie erreicht wurde
rv-grid-title-hint = Eine Note direkt nach einem Schritt kann einfach die Richtung fortsetzen; nach einem Sprung oder als erste Note einer Zeile muss sie bekannt sein. Umrandet: worauf dieser Schritt wartet.
rv-waits-for = Worauf dieser Schritt wartet
rv-everything-else = Alles andere Gelesene
rv-review-share = Frühere Lektionen kommen in etwa { $share } % der Phrasen zur Wiederholung, die bedürftigste zuerst.
rv-way = Der Weg durch die Lektionen
rv-by-day = Nach Tagen
rv-how = Wie onezan entscheidet
rv-step-of = Schritt { $n } von { $all }: { $lesson }
rv-read-counts = { $total } Noten gelesen, { $today } heute, in { $phrases } Phrasen
rv-adds-start = { $notes } in { $moves }
rv-adds-beat = im Takt, mit dem Klick
rv-last-step = Der letzte Schritt: Alle Lektionen sind da. Die Noten kommen weiter zur Wiederholung.
rv-next = Als Nächstes: { $what }
rv-beat-now = Jetzt im Takt, bei { $bpm } pro Minute. Zwei gute Zeilen hintereinander ({ $clean } % im Takt oder mehr) machen den Klick schneller, zwei verpasste langsamer; zwei gute Zeilen bei { $goal } schließen die Lektion ab. Mit Warten gespielte Zeilen zählen hier nicht. Jetzt: { $good } gut, { $missed } verpasst hintereinander.
rv-after-next-phrase = Kommt nach der nächsten Phrase.
rv-comes-in-when = Es kommt, sobald jede Note dieses Schritts so sicher sitzt, wie der Schritt sie liest: nach einem Schritt, einer Terz, … (eine nach Schritten bekannte Note kann nach Sprüngen noch geraten sein). Es fehlen noch:
rv-col-after = Nach
rv-col-after-hint = Wie die Note erreicht wurde: der Schritt oder Sprung zu ihr, oder als erste Note einer Zeile
rv-col-after-graded-hint = Wie sie erreicht wurde: der Schritt oder Sprung zu ihr, oder als erste Note einer Zeile. Jedes wird getrennt bewertet
rv-cell = { $note }: { $tries } Versuche
rv-cell-waited = { $note }: { $tries } Versuche (der Schritt wartet darauf)
rv-short-tries = { $n } von { $min } Versuchen
rv-short-right = { $right } % auf Anhieb richtig, nötig sind { $need } %
rv-short-time = { $secs } s pro Note, nötig sind höchstens { $need } s
rv-col-note = Note
rv-col-note-hint = Die Note, in ihrem Notensystem
rv-col-tries = Versuche
rv-col-tries-hint = Gezählt: höchstens die letzten { $recent }; sicher braucht mindestens { $min }
rv-col-right = Richtig
rv-col-right-hint = Erste Taste richtig (mit Warten) oder im Takt (beim Mitspielen); sicher braucht { $need } %
rv-col-time = Zeit
rv-col-time-hint = Mittlere Zeit bis zur ersten Taste, mit Warten; sicher braucht höchstens { $need } s
rv-col-strength = Stärke
rv-col-strength-hint = Richtig × Tempo × bisherige Versuche; grün, wenn sicher
rv-col-review = Wiederholung
rv-col-review-hint = Verteilte Wiederholung: wann sie wieder fällig ist; eine gute Antwort, wenn fällig, hebt sie ein Fach höher, eine falsche oder langsame zwei tiefer
rv-col-picked = Gewählt
rv-col-picked-hint = Wie oft Phrasen sie gegenüber den anderen wählen: schwache, kaum versuchte und fällige Noten öfter
rv-note-hover = { $lesson } ({ $clef })
rv-all-told = { $n } insgesamt
rv-review-new = neu
rv-review-due = fällig
rv-review-in = noch { $span }
rv-at-once = sofort
rv-box = Fach { $n } von { $of }: Abstand nach einer guten Antwort { $after }
rv-weight = Gewicht { $weight }
rv-reached = Erreicht { $when }
rv-nothing-read = Noch nichts gelesen
rv-day = Tag
rv-day-waiting = Mit Warten
rv-day-right = Richtig
rv-day-time = Zeit
rv-day-along = Mitgespielt
rv-day-on-time = Im Takt
rv-rule-secure = Eine Note sitzt sicher, wenn bei ihren letzten { $recent } Versuchen (mindestens { $min }) die erste Taste in { $right } % der Fälle richtig war und die mittlere Zeit bis dahin höchstens { $secs } s betrug. Beim Mitspielen zählt „im Takt“ als richtig und schnell genug.
rv-rule-next = Die nächste Note (oder Lektion, oder der nächstgrößere Sprung) kommt, sobald jede Note des Schritts sicher sitzt, eine nach der anderen, in der Reihenfolge der Klavierschulen.
rv-rule-layers = Jede Note wird getrennt danach bewertet, wie sie erreicht wurde: nach einem Schritt (oder derselben Note), einer Terz, einer Quarte, einer Quinte, einer Sexte oder mehr, oder als erste Note einer Zeile. Direkt nach einem Schritt kann man einfach der Richtung folgen; ein größerer Sprung fragt, welche Note es ist. Ein Schritt ist geschafft, wenn jede Note auf der Ebene sicher sitzt, die er lehrt: zuerst nach einem Schritt, nach einer Terz, sobald Sprünge kommen, nach einer Quinte (oder so weit die Lage reicht) bei Quinten. Phrasen bringen eine Note, die auf einer Ebene schwach ist, auf diese Weise öfter.
rv-rule-pause = Mit Warten gilt eine Note, die länger als { $secs } s dauerte, als Pause: Sie zählt als richtig oder falsch, ihre Zeit nicht.
rv-rule-review-share = Etwa { $share } % der Phrasen kommen aus dem aktuellen Schritt, die übrigen wiederholen eine frühere Lektion, die bedürftigste.
rv-rule-picking = Innerhalb einer Phrase werden Noten danach gewählt, wie sehr sie Übung brauchen: schwache (falsche, langsame oder kaum versuchte) und fällige kommen öfter, die schwächste etwa siebenmal so oft wie eine sichere. Eine gerade neue Note kommt mindestens zweimal.
rv-rule-boxes = Wiederholungsfächer: { $boxes }. Eine gute Antwort, wenn eine Note fällig ist, hebt sie ein Fach höher (weitere in derselben Sitzung nicht); eine falsche oder langsame senkt sie um zwei.
rv-rule-away = Eine mitgespielte Zeile ohne angeschlagene Taste zählt nicht (du warst weg, nicht falsch).

clef-treble = Violinschlüssel
clef-bass = Bassschlüssel
span-under-minute = unter einer Minute
span-mins = { $n } min
span-hours = { $n } h
span-days = { $n } Tage
ago-today = heute

## Start, die Leiste und das Fenster „Optionen“ (src/gui.rs)

start-failed-title = onezan kann nicht starten
start-failed = onezan konnte sein Fenster nicht öffnen.

    { $reason }
start-failed-opengl = onezan zeichnet sein Fenster mit OpenGL 2.0 oder neuer, das mit dem Treiber der Grafikkarte kommt. Ohne passenden Treiber (oft in einer virtuellen Maschine) gibt es das nicht. Den Treiber der Grafikkarte zu installieren, sollte helfen.
bar-none = keins
bar-instrument = Instrument: { $name }
bar-instrument-hint = Klicken, um ein anderes zu wählen.

    { $about }
bar-midi-waiting = Keyboard anschließen
bar-mode-hint = Wofür onezan gerade da ist: ein Stück, Tonleitern oder Blattspiel lernen, frei spielen oder den Klang bearbeiten
bar-options = Optionen
bar-options-hint = Audioausgabe, MIDI-Timing, Sprache, der Klang des Klicks und Profile, in einem eigenen Fenster
edit-instrument = Instrument bearbeiten
edit-instrument-hint = Das eigene Fenster des Instruments, um seinen Klang zu ändern (was gerade lief, geht weiter)
audio-automatic-choice = die automatische Wahl
audio-failed = { $name } hat nicht funktioniert ({ $why }); die Wiedergabe läuft über die automatische Wahl

options-metronome = Metronom
options-no-audio = Kein Audio: nichts einzustellen.
options-audio = Audioausgabe
options-in-use = In Benutzung: { $what }
options-timing = MIDI-Timing
options-calibration = Timing-Kalibrierung
options-reading = Blattspiel
options-falling-names = Fallende Notennamen
options-falling-names-hint = Von jeder Note, die du hinter dir hast, fällt ihr Name aus dem Notensystem
options-language = Sprache
options-language-hint = Die Sprache von onezans Fenster. Automatisch: die des Systems, wenn onezan sie hat, sonst Englisch
options-note-names = Notennamen
options-note-names-hint = Wie Noten, Tonarten und Akkorde heißen: C D E F G A B (englisch), C D E F G A H (deutsch: Cis, Es, B für das erniedrigte H) oder Do Re Mi. Automatisch: so, wie es Lernende der Sprache beigebracht bekommen
options-automatic = Automatisch: { $choice }
options-appearance = Darstellung
options-dark = Dunkel
options-light = Hell
options-profiles = Profile
ok = OK
cancel = Abbrechen
volume = Lautstärke
run-start = ▶ Start
run-stop = ■ Stopp
view-falling = Fallende Noten
view-falling-hint = Die Noten fallen auf die Tasten
view-staff = Noten
view-staff-hint = Die Noten in Notenschrift, eine Seite nach der anderen

instrument-switch-failed = Wechsel fehlgeschlagen: { $why }
instrument-none-started = Kein Instrument ließ sich starten
instrument-no-window = { $name }

    Sein eigenes Fenster kann hier nicht gezeigt werden: { $why }
instruments-rescan = Neu suchen
instruments-rescan-hint = Noch einmal nach Instrumenten suchen, nachdem eins installiert wurde
instruments-installed = { $n } installiert
instruments-none-found = Keine VST3-Instrumente gefunden in:
    { $dirs }
instruments-all = Alle Instrumente
instrument-crashed = { $name }   (hat onezan abstürzen lassen)
instrument-crashed-hint = { $path }
    Es hat onezan beim letzten Mal { $during } abstürzen lassen und wird deshalb nicht von selbst geladen. Klicken, um es noch einmal zu versuchen.
instruments-skipped = Übersprungen
instruments-skipped-hint = Diese haben onezan beim Untersuchen abstürzen lassen und werden deshalb ausgelassen
instruments-skipped-one = { $path }
    Es hat onezan beim Durchsuchen abstürzen lassen.
instruments-try-again = Noch einmal versuchen
instruments-try-again-hint = Jetzt noch einmal untersuchen. Stürzt onezan wieder ab, wird es beim nächsten Start wieder übersprungen.
activity-scanning = beim Durchsuchen
activity-loading = beim Laden
activity-editor = beim Öffnen seines Editors
piano-name = Eingebautes Klavier
piano-credit = FreePats „Upright Piano KW“, ein Kawai-Klavier (gemeinfrei)
piano-built-in-hint = In onezan eingebaut: ein Kawai-Klavier (gemeinfrei)
piano-fallback = Kein VST3-Instrument ließ sich laden. Installiere eins und wähle es unter „Instrument“ für andere Klänge: Ein kostenloses für den Anfang ist Surge XT.

metronome-tap = Tippen
metronome-tap-hint = Das Tempo tippen: im Takt klicken oder T drücken (eine Pause von 3 s fängt neu an)
metronome-tempo-hint = Tempo: ziehen, scrollen oder tippen
metronome-switch-hint = Metronom: starten oder stoppen
metronome-sound = Klang
click-tick = Tick
click-wood = Holzblock
click-beep = Piep
pedal = Pedal
pedal-hint = Klicken, um das Haltepedal zu treten; noch einmal klicken oder das echte Pedal loslassen, um es zu lösen
menu-choose = Klicken zum Wählen.
menu-choose-about = Klicken zum Wählen.

    { $about }
midi-automatic = Automatisch: das erste gefundene Keyboard
midi-none = Keine MIDI-Eingänge: Schließ ein Keyboard an
audio-automatic = Automatisch: die geringste Latenz, die dieses System bietet
timing-auto = Auto: genau, wenn die Blöcke kurz sind, sonst sofort
timing-exact = Genau: Die Noten behalten ihre Abstände, einen Block später
timing-immediate = Sofort: keine zusätzliche Verzögerung, aber ungleichmäßig
explain-not-used = · { $name }
        nicht benutzt: { $why }
explain-unavailable = · { $name }
        nicht verfügbar: { $why }
explain-nothing = nichts gefunden

profiles-about = Für Menschen, die sich diesen Computer teilen: Jeder hat seinen eigenen Übungsverlauf, Lektionen, Instrument und Klang, Metronom, Sprache und Darstellung. Audio und Keyboard werden geteilt.
profiles-delete-confirm = { $name } und den ganzen Übungsverlauf löschen?
profiles-delete = Löschen
profiles-rename = Umbenennen
profiles-first-stays = Das erste Profil bleibt: Benenne es stattdessen um
profiles-switch-first = Wechsle zuerst zu einem anderen Profil
profiles-name = Name
profiles-add = Profil hinzufügen
profiles-add-hint = Ein neues Profil, frisch begonnen; onezan wechselt dorthin
profiles-menu-hint = Wessen Übung das ist: Klicken, um zu jemand anderem zu wechseln

calibration-running = Spiel bei jedem Klick eine beliebige Taste: { $n } von { $of }
calibration-stop = Stopp
calibration-not-done = Nicht kalibriert: Noten werden bewertet, wie sie ankommen
calibration-calibrate = Kalibrieren
calibration-hint = Das Metronom klickt bei { $bpm }: Spiel bei jedem Klick eine beliebige Taste, { $clicks }-mal nach den ersten zwei. onezan misst, wie spät deine Noten nach dem gehörten Klick ankommen (Tonausgabe, MIDI-Eingang, Bluetooth-Kopfhörer, deine eigene Gewohnheit), und zieht das beim Bewerten des Timings ab. Erneut nach einem Wechsel der Audioausgabe oder der Kopfhörer.
calibration-reset = Zurücksetzen
calibration-delay-unknown = Das Audiosystem sagt nicht, wie lange es dauert, bis ein Klick zu hören ist: Kalibriere dafür
calibration-delay = Das Audiosystem meldet { $ms } ms, bis ein Klick zu hören ist: bereits berücksichtigt
calibration-uneven = Die Noten waren zu ungleichmäßig zum Messen (±{ $ms } ms): Versuch es noch einmal, so gleichmäßig du kannst
calibration-none = Deine Noten kommen mit dem Klick an: nichts zu korrigieren
calibration-late = Deine Noten kommen { $ms } ms nach dem gehörten Klick an: wird beim Bewerten abgezogen
calibration-early = Deine Noten kommen { $ms } ms vor dem gehörten Klick an: wird beim Bewerten hinzugerechnet

## Tipps, Favoriten, Profile (src/tips.rs, src/widgets.rs, src/profiles.rs)

tip-keyboard = Noch kein Keyboard: Schließ eins an oder klick unten auf die Tasten, um es auszuprobieren
tip-scale = Spiel { $scale }: rechte Hand blau, linke Hand orange. Eine andere Tonleiter: „Tonleiter“, unter „Tonleitern lernen“
tip-metronome = Die Leertaste startet das Metronom, T tippt das Tempo
tip-learn-song = Der lila Knopf: ein Stück, Tonleitern oder Blattspiel lernen
favorite-add = Zu den Favoriten
favorite-remove = Aus den Favoriten entfernen
profiles-player = Spieler { $n }
