
# Loopian Reference Manual

[Japanese Version is here](manual.md)


## Table of Contents

- [What is Loopian](#what-is-loopian)
- [Glossary](#glossary)
- [Starting and Exiting](#starting-and-exiting)
    - [How to Start](#how-to-start)
    - [Command Input](#command-input)
    - [Screen Display](#screen-display)
    - [Exiting](#exiting)
    - [Environment for Sound Output](#environment-for-sound-output)
- [Basic Operation Commands](#basic-operation-commands)
    - [Playback Control](#playback-control)
    - [Part Switching and Octave Operation](#part-switching-and-octave-operation)
- [Tempo, Time Signature, Key and Other Settings](#tempo-time-signature-key-and-other-settings)
- [Phrase Specification](#phrase-specification)
    - [Basic Format](#basic-format)
    - [Pitch Specification Methods](#pitch-specification-methods)
    - [Note Value Specification](#note-value-specification)
    - [Anacrusis Expression Function](#anacrusis-expression-function)
    - [Note Volume and Articulation Specification](#note-volume-and-articulation-specification)
    - [Function Notation Following Phrases](#function-notation-following-phrases)
- [Composition Specification](#composition-specification)
    - [Composition Basic Format](#composition-basic-format)
    - [Chord Duration Specification Methods](#chord-duration-specification-methods)
    - [Chord Root Specification Methods](#chord-root-specification-methods)
    - [Chord Notation Methods](#chord-notation-methods)
    - [Types of Chords and Scales](#types-of-chords-and-scales)
    - [Direct Scale Specification](#direct-scale-specification)
- [Common Specifications for Phrase/Composition and Their Coordination Features](#common-specifications-for-phrasecomposition-and-their-coordination-features)
    - [Dynamic Pattern](#dynamic-pattern)
    - [Part Specification Notation](#part-specification-notation)
    - [Phrase Parallel Specification](#phrase-parallel-specification)
    - [Variation Function](#variation-function)
    - [Specifying a Measure Number](#specifying-a-measure-number)
- [Other Phrase Functions](#other-phrase-functions)
    - [Cluster Memory Function](#cluster-memory-function)
    - [Multiple Phrase Addition Input Function](#multiple-phrase-addition-input-function)
- [File Loading and Saving](#file-loading-and-saving)
    - [Saving Log Files](#saving-log-files)
    - [Loading Files](#loading-files)
    - [File Description Rules](#file-description-rules)
    - [File Conversion](#file-conversion)
- [Additional Extended Specifications](#additional-extended-specifications)
    - [Playback Commands](#playback-commands)
    - [Tempo Changes within a Measure](#tempo-changes-within-a-measure)
    - [Direct Play Mode with the PC Keyboard](#direct-play-mode-with-the-pc-keyboard)
    - [Additional Set Command Specifications](#additional-set-command-specifications)
    - [More Detailed Control of Damper Pedal](#more-detailed-control-of-damper-pedal)
    - [Detailed Specifications of Musical Expression Functions](#detailed-specifications-of-musical-expression-functions)
- [Graphic](#graphic)
- [setting.toml Description](#settingtoml-description)
- [Performance with Loopian::ORBIT/QUBIT](#performance-with-loopianorbitqubit)
- [Use Cases](#use-cases)
    - [Data Playback Methods](#data-playback-methods)
    - [Data Input Methods](#data-input-methods)
- [Automatic Internal Application Processes](#automatic-internal-application-processes)

## What is Loopian

Loopian is a text-input piano sequencer developed for live coding and similar use cases. It has the following features:

- You can specify phrases, chords, and overall performance control commands by entering a single line of text.
- For more natural performance, velocity, pitch in chord conversion, and damper pedal are automatically calculated and controlled.
- Pitches are specified using movable-do notation.
- By automatically loading files, sequence data can be played back automatically.

This document explains all features of Loopian.

## Glossary

- Scale degree: Pitch designation using movable-do system. The pitches indicated by do-re-mi-fa-so-la-ti (`drmfslt`) move according to the key.
- phrase: Time-series note information such as melodies and chords
- composition: Chord/Scale information that modifies sounds when applied to phrases
- loop: Loopian basically repeats phrase/composition. This is the unit of repetition.
- part: Multiple independent sets of Loop playback are possible for phrase/composition. A set of phrase and composition is called a part.
- note value: The length of a note
- reference note value: If you specify a note value once, subsequent notes will inherit that value until another is specified. This is called the reference note value.
- measure: In command formats, which measure (a position) is written as `msr(M)`, and how many measures (a length) as `bar(N)`. The line dividing measures is called a bar line.
    - Position: `set.msr(M)`, `@msr(M)=`, `!msr(M)`
    - Length: `rit.bar(N)`, `graph.auto(bar,..)`

<img src="./image/design_part.png" width="80%">

## Starting and Exiting

### How to Start

1. Open a terminal
2. Move to the Loopian folder
   ```
   cd /path/to/loopian
   ```
3. Start the application
   ```
   ./loopian
   ```
4. To start with options:
   - Server mode: `./loopian --server`
5. To start from compiler:
   - For Raspberry Pi 5: `cargo build --features raspi`
   - With detailed logs: `cargo build --features verbose`

### Command Input

<img src="./image/v064.png" width="70%">

- When the application is launched, an input prompt like below appears in the Input Window at the bottom of the screen:
    - `L1>` : Input prompt. It indicates that the input state is Left 1.
- Enter commands or phrases at the cursor position after the prompt and press Return to confirm.
- Use the left/right arrow keys to move the cursor during input.
- Use the up/down arrow keys to recall previous inputs. (To prevent accidental operation, history recall is only available when the cursor is at the far left.)
- In Loopian, pressing the space bar is automatically converted to a dot (`.`).

### Screen Display

- After text entered in the Input Window is confirmed by pressing Return, it is added to the bottom line of the Scroll Text.
- The text added to the Scroll Text will scroll once it exceeds the number of display lines.
    - You can recall any line in the Scroll Text using the up/down arrow keys.
    - If you move the cursor to the right of the line head with the left/right keys, the recall operation will not work.
- The Status Indicator at the top of the screen displays the following information:
    - `>M:B:TTT`: Indicates playback information, showing the measure number (M), beat (B), and the tick (TTT) within the beat.
    - `bpm:BBB`: Displays the current tempo.
    - `meter:N/D`: Displays the current time signature.
    - `key:N`: Displays the current key.
    - `R2 ---`: Shows each part's playback position (position within the loop / total measures in the loop) and chord information.
        - If the position within the loop is `-1`, it indicates that a new Phrase is queued.
        - The total measures in the loop include the rest until the next measure start after the phrase has finished.
        - For a `nobar()` phrase, the total is not shown; only the position within the loop is shown.
- Any graphic pattern can be displayed in the background, and you can change this pattern.

### Exiting

- Enter `!quit` or `!q` in the Input Window and press Return to exit the application.
- You can also exit by pressing the window's close button.
    - However, log files will not be recorded in this case.

### Environment for Sound Output

- Loopian only outputs MIDI, so a separate sound source is required.
- You can select either a PC internal MIDI sound source or an external MIDI sound source, configured in `setting.toml` located in the same folder as Loopian.
    - Change the `[midi] midi_out` in `setting.toml` to the name of the desired connection before launching Loopian (see later section).
    - Verified PC sound sources:
        - On Mac, verified with the following applications:
            - Garage Band / Logic: DAW for MIDI performance on Mac by Apple
            - Pianoteq8: Physical modeling piano sound source by MODARTT
        - On Windows, verified with Microsoft GS Wavetable Synth
- Real-time performance is also possible by connecting a dedicated MIDI Controller (such as Loopian::ORBIT).

## Basic Operation Commands

### Playback Control

* `play` or `p`: Start sequence (from measure 1)
* `fermata`: Play the first beat of the next measure and stop the beat
    * `fermata(2)`: Hold for 2 seconds, then continue automatically (see [Tempo Changes within a Measure](#tempo-changes-within-a-measure))
* `resume`: When the beat is stopped, resume playback from the beginning of that measure
* `fine`: End sequence after current measure completes
* `stop`: End sequence immediately
* `panic`: Silence currently playing notes

### Part Switching and Octave Operation

* `left1` or `L1`: Set input part to left1
* `left2` or `L2`: Set input part to left2
* `right1` or `R1`: Set input part to right1
* `right2` or `R2`: Set input part to right2
* The figures below show octave specification methods for each part

<img src="./image/design_octfixed.png" width="70%">

<img src="./image/design_octcloser.png" width="70%">


## Tempo, Time Signature, Key and Other Settings

- `set.bpm(100)`: Set BPM (tempo) to 100
- `set.meter(4/4)`: Set time signature to 4/4
    - The time signature does not change in the middle of a rit. Whether `set.meter` is entered during a rit., or `rit.bar(N)` is entered right after a time signature change is reserved, the time signature changes from the measure where the rit. ends
    - `set.meter` entered during a fermata takes effect when playback is stopped and started again
    - If playback is stopped before the change takes effect, the new time signature applies from the measure where playback next starts (or resumes)
- `set.key(C4)`: Set key to C4
    - For Loopian, key represents the pitch when `[d]` (do) is specified
    - Default value is C4 (midi note number=60)
    - Note names are expressed in capital letters C-B, and can be preceded by # or b as needed
    - The number after the note name indicates the octave but can be omitted
        - When omitted, the currently set octave is applied
- `set.oct(+1)`: Raise one octave from current state
    - `set.oct(0)`: 0 ignores current value and returns to initial value
- `set.msr(5)`: When `resume` is next input, start from measure 5

## Phrase Specification

### Basic Format
- `[note].fn1().fn2()`: Phrase input format
- *note*: Input scale degree, note value expression, and volume information for each note
    - Notes written here are played in loop
    - If you enter a phrase during playback, it starts from its beginning after the current phrase has finished
- `[note]>`: With `>` at the end, playback switches to the same position in the new phrase's loop right after the input (chasing playback)
    - To add functions, write `[note]>.dyn(f)`
    - If the new phrase is shorter than the current one, or if a longer phrase is entered during the last measure, it works the same as without `>`
    - Cannot be added to a Variation, `@msr(M)=`, or pedal parts
- *fn*: Functions (note modulation functions, musical expression functions)
    - Functions are optional
    - Multiple functions can be appended, connected by `.`
- `[]`: Delete all data
- `[.....//]`: When // appears at the end, the Phrase stops playing without looping
    - Does not apply to variations described later

### Pitch Specification Methods
- Pitches are expressed in movable-do notation
    - Adding i raises by a semitone (e.g. di)
    - Adding a lowers by a semitone (e.g. da)

|Scale Degree|Do|Re|Mi|Fa|So|La|Ti|
|-|-|-|-|-|-|-|-|
|Notation|d|r|m|f|s|l|t|
|Semitone up|di|ri|mi|fi|si|li|ti|
|Semitone down|da|ra|ma|fa|sa|la|ta|

- When setting the octave of a pitch, there are two approaches: relative octave and absolute octave
    - In relative octave specification (input(closer)), if going to the nearest up/down, nothing is written. If not nearby, specify as follows:
        - `-d`: lower Do
        - `+d`: upper Do
        - `--d`: two octaves down
        - `++d`: two octaves up
    - In absolute octave specification (input(fixed)), `d-t` are included in the same octave, and nothing is written if within the part's default octave
        - Add `+` before the pitch for octaves above default
        - Similarly, add `-` before the pitch for octaves below default
    - In upcloser mode, the range is always one octave above the previous note (1..11)
    - Relative or absolute can be changed with `set.input` (default is input(closer))
    - For chord input, absolute octave cannot be used
    - In closer/upcloser, the lowest note of the current chord is compared to the previous chord to determine octave notation

- Note connections and symbols
    - `x`: Rest
    - `,`: Note separator. Consecutive separators are treated as omitted rests
        - If a note overflows the measure, it is cut at the bar line (notes that do not fit are discarded), and the warning `Set Phrase! Warning: notes overflow the measure!` is shown. The phrase is still accepted
    - `|` or `/`: Measure separator (bar line). Consecutive separators are treated as omitted rests
    - `dms`: Simultaneous playback (write notes consecutively)
        - Write pitches in order from lowest to highest
        - `[d+d]`: Do and the Do one octave above (when specifying relative octave)
    - `d*4`: Play Do four times consecutively

### Note Value Specification
- The note value adopted when entering a scale degree without any note value expression is called the **reference note value**
    - Default reference note value is quarter note
    - When writing a new note value, this specification becomes the reference note value and continues until another note value is written
- `h` half note (example: `[hd,r/m,f]`)
- `q` quarter note (example: `[qd,r,hm/qf,s,l,t]`)
- `e` eighth note (example: `[em,r,d,r,qm,r]`)
- `v` sixteenth note (example: `[em,vr,d,et,vd,r,em,vr,d,t,d,r,d]`)
- `w` thirty-second note
- `w(N)`: Specify arbitrary tick value for ornamental notes, etc. (N is tick count; a quarter note is 480 ticks)
    - `[w(24)d,r,m,f,s]`: Play five notes d,r,m,f,s at equal intervals within a sixteenth note
- `[3ed,r,m]`: Writing 3 before e creates triplet note value
    - Similarly, quintuplets are possible
    - Similarly, 3q for two-beat triplet
- `[h'd]` `[q'd]`: Writing h before ' creates dotted half note, q creates dotted quarter note
- `do/`: Extend Do until the end of that measure (characters between o and | are ignored)
- `d..`: Extend Do three times the reference note value (two more times)
    - Can cross measures like `d./..` (tie)
    - `do/o/` extends for 2 measures
- `hd_e`: Tie half note and eighth note
    - Can cross measures like `qd/_e` (tie)
    - Reference note value changes to the note value of the note after the tie
- Writing `_`, `.`, or `o` without a scale degree at the start of a measure extends the last note of the previous measure
    - Write note values as in `_h` or `_h_e`. `_o` extends until the end of the measure. Write four beats as `_h_h` (the `.` in `_h.` is ignored with a warning)
    - `[hd,dms/_qm,r]`: Writing a scale degree after `_` extends only that note of the chord
    - At the start of a Phrase, it extends the last note of the Phrase played just before. When `[_q,s,l,t]` is played after `[d,r,m,f]`, `f` lasts two beats
        - `[o]` extends the note for a whole measure
        - It becomes a rest instead when the previous note does not last until the end of the measure, when the previous phrase ends with a Dynamic Pattern, in a phrase with anacrusis, or when switched midway with `[..]>`

### Anacrusis Expression Function
- `[An:.....]`: At the beginning, writing A and any beat number allows you to write a phrase that starts from that beat as an anacrusis.
- `[A3:d,r/m,f,s,t/d]`: Rest for two beats, then the phrase starts from the third beat
- The anacrusis measure overlaps with the last measure of the previous phrase
- Rests are counted in quarter notes, so n can only be a value whose anacrusis fits in one measure
    - `A2`-`A4` in 4/4, `A2`-`A3` in 3/4 and 6/8, and only `A2` in 3/8
    - If n does not fit, `Auftakt beat is out of the measure!` is shown and the input is ignored (the phrase being played stays)
    - `A1` and `A0` are treated as a phrase without anacrusis
- **<Note!>** For the phrase that plays after an anacrusis phrase, if you enter it after the anacrusis part has started in the last measure, part of the anacrusis will already have sounded. Therefore, enter it before the anacrusis part starts, or add `//` to the anacrusis phrase so it does not repeat

### Note Volume and Articulation Specification
- `d^`: Adding `^` after a scale degree increases volume. Multiple can be added
- `d%`: Adding `%` after a scale degree decreases volume. Multiple can be added
- `d!`: Adding `!` at the end makes the note length half of the note value (stronger than stacc(),legato())
- `d~`: Adding `~` at the end makes the note length 120% of the note value (stronger than stacc(),legato())
- `<d,r,m>!`: Enclosing multiple Notes in `<>!` makes their lengths half of the note value
- `<d,r,m>~`: Enclosing multiple Notes in `<>~` makes their lengths 120% of the note value
- `[h$drm]`: When there is a `$` between simultaneous notes and note value information, arpeggio performance is executed.
- `[qs,(-1)ed,r..]`: When you write a number in parentheses immediately after a comma, you can specify a grace note. (-1) plays a grace note a semitone below the main note.

### Function Notation Following Phrases
- By specifying `.fn()` after the `[]` containing the Phrase, you can give instructions for the entire Phrase
- There are two types: note modulation functions that modify the note notation itself, and musical expression functions that apply effects to the entire Phrase
- **Note modulation functions**
    - `rpt(n)`: n=repeat count, if 2 then repeats total 3 times including itself
    - `move(n)` `mv(n)`: Move input notes up/down by n semitones (n=-60..+60 max)
    - `copy(n)` `cp(n)`: Add a new note at position n semitones away from the input note (n=-60..+60 max)
- **Musical expression functions**
    - `dyn(f)`: Specify phrase volume with arguments f,mf,mp,p,pp
    - `dmp(off)`: off: Specify Pedal Off even during chord specification
    - `stacc(50)`: Halve note value (adjustable from 1-100)
    - `legato(120)`: Increase note value by 20% (adjustable from 100-200)
    - `para()`: Specify parallel during chord conversion (same as parallel for all phrases)
    - `nobar()`: Do not divide the phrase by bar lines; the length of the notes as written becomes the phrase length, and the phrase starts right after the previous phrase (itself or a Variation) has finished (without it, it starts at the start of the next measure)
        - Bar lines (`/`, `|`) are used only to mark a tie at the start of a measure (`/_`). Notes are not cut at bar lines
        - The first time, it starts at the start of the measure after the input or play. `sync` returns it to its beginning at the start of the next measure
        - Cannot be used with anacrusis (`An:`). Cannot be added to a Variation (`@n=`) (`nobar() can't be used for variation!` is shown and the input is ignored)
        - The part display shows only the position within the loop
        - A phrase with `nobar()` does not need to be divided by bar lines
    - `asMin()` or `as(VI)`: When parallel is specified, treat Phrase as VI scale and move in parallel based on difference from VI

## Composition Specification

### Composition Basic Format
- `{chord}`: Composition format
    - *chord*: Write chords in time series, separated by beats and measures
        - Chords written here are played in LOOP
    - `{}`: Delete all data
    - `{.....//}`: When // appears at the end, stops LOOP and ends Composition playback

### Chord Duration Specification Methods
- `|` or `/`: Measure separator. Consecutive separators mean no chord
- `{I/IV/V}`: Chords change I -> IV -> V every measure
    - `/./` Putting period between measure lines means same chord as previous measure
- To change chords within same measure, separate by `,` for each beat
    - To use same chord for multiple beats, extend with `.`
    - When commas continue without writing anything like `,,`, treats that beat as having no chord
- Chord information is linked with piano Pedal information
    - Pedal is re-pressed with each chord change
    - Pedal is re-pressed with each measure change

### Chord Root Specification Methods

|Distance from Tonic|First|Second|Third|Fourth|Fifth|Sixth|Seventh|
|-|-|-|-|-|-|-|-|
|Root notation|I|II|III|IV|V|VI|VII|

### Chord Notation Methods
- `X`: No chord conversion (no pedal)
- `O`: No chord conversion (pedal)
- `I`: `dms` (I chord)
- `I#`: `dimisi` (adding # after the number raises the chord a half step; b lowers it a half step)
- `_chr, _ion, _dor, _lyd, _mix, _aeo` are special notations that shift the pitches of the Phrase in parallel
    - `Ichr, Iion, IIdor, IVlyd, Vmix, VIaeo` are the base and do not shift. With any other root, the notes shift by the difference
        - e.g. `IIchr` and `IIIdor` both shift up a whole step
    - `_chr` outputs the shifted notes as they are (no conversion)
    - `_ion, _dor, _lyd, _mix, _aeo` fit the shifted notes to the diatonic notes of the current key (converted to a church mode)
- `lydian`: Lydian scale with current key as root
- Adding `!` at end of chord adopts upper side when matching notes are equidistant (normally adopts lower side)
- When chord or scale is indeterminable, results in error and only plays key's tonic

### Types of Chords and Scales
- How to read
    - Underscore `_` takes root(I-VII)
    - For constituent notes, shows target note `o` or non-target note `x` in order from root

- Basic Chords
    |Chord Name|Chord Notation|Chord Constitution|
    |-|-|-|
    |Major triad|_|`oxxx-oxxo-xxxx`|
    |Minor triad|_m|`oxxo-xxxo-xxxx`|
    |Dominant seventh|_7|`oxxx-oxxo-xxox`|
    |Sixth chord|_6|`oxxx-oxxo-xoxx`|
    |Minor seventh|_m7|`oxxo-xxxo-xxox`|
    |Major seventh|_M7,_maj7|`oxxx-oxxo-xxxo`|
    |Major seventh with minor third|_mM7|`oxxo-xxxo-xxxo`|

- Tension Chords
    |Chord Name|Chord Notation|Chord Constitution|
    |-|-|-|
    |add9th|_add9|`oxox-oxxo-xxxx`|
    |Minor add9th|_madd9|`oxoo-xxxo-xxxx`|
    |Dominant ninth|_9|`oxox-oxxo-xxox`|
    |Minor ninth|_m9|`oxxo-xxxo-xxox`|
    |Major ninth|_M9,_maj9|`oxox-oxxo-xxxo`|
    |Major ninth with minor third|_mM9|`oxoo-xxxo-xxxo`|
    |Augmented triad|_+5,_aug|`oxxx-oxxx-oxxx`|
    |Augmented major seventh|_7+5,_aug7|`oxxx-oxxx-oxox`|
    |Dominant seventh flat ninth|_7-9|`ooxx-oxxo-xxox`|
    |Dominant seventh sharp ninth|_7+9|`oxxo-oxxo-xxox`|
    |Dominant ninth with major sixth|_M96|`oxox-oxxo-xoox`|
    |Diminished seventh|_dim|`oxxo-xxox-xxxx`|
    |Half-diminished seventh|_m7-5|`oxxo-xxox-xxox`|
    |Suspended fourth|_sus4|`oxxx-xoxo-xxxx`|
    |Dominant seventh suspended fourth|_7sus4|`oxxx-xoxo-xxox`|

- Church Modes and Other Scales
    |Mode Name|Mode Notation|Mode Constitution|
    |-|-|-|
    |Chromatic|_chr|`oooo-oooo-oooo`|
    |Ionian|_ion|`oxox-ooxo-xoxo`|
    |Dorian|_dor|`oxoo-xoxo-xoxo`|
    |Lydian|_lyd|`oxox-oxoo-xoxo`|
    |Mixolydian|_mix|`oxox-ooxo-xoox`|
    |Aeolian|_aeo|`oxoo-xoxo-oxox`|
    |Diatonic (no root)|diatonic|`oxox-ooxo-xoxo`|
    |Dorian (no root)|dorian|`oxoo-xoxo-xoxo`|
    |Lydian (no root)|lydian|`oxox-oxoo-xoxo`|
    |Mixolydian (no root)|mixolydian|`oxox-ooxo-xoox`|
    |Aeolian (no root)|aeolian|`oxoo-xoxo-oxox`|
    |Diminished (no root)|comdim|`oxoo-xoox-ooxo`|
    |Pentatonic (no root)|pentatonic|`oxox-oxxo-xoxx`|
    |Blues (no root)|blues|`oxxo-xooo-xxox`|

- Special Functions
    |Chord Name|Chord Notation|Chord Constitution|
    |-|-|-|
    |Through (no root)|O|`oooo-oooo-oooo`|
    |Through, no pedal (no root)|X|`oooo-oooo-oooo`|

### Direct Scale Specification

- You can specify a scale directly in a Composition by encoding the 12 on/off bits as a three‑digit hexadecimal number.
    - `Onnn` / `Xnnn`: write a three‑digit hexadecimal number (nnn) after `O` or `X`.
    - For example, Ionian mode is oxox-ooxo-xoxo, so write `Oad5`.

## Common Specifications for Phrase/Composition and Their Coordination Features

### Dynamic Pattern
- Dynamic Pattern automatically generates simultaneous chords or broken chords from the chord specified in Composition, without explicitly writing pitches in a Phrase.
- For simultaneous chords, use `Cls()` (Cluster), and for broken chords, use `Arp()` (Arpeggio).
    - You may omit lowercase letters, e.g. `C(), A()`.
    - Write it in a Phrase like `[hCls(),hArp()]`, where the duration before the function indicates the overall pattern length.
- `Cls(x,y,z)` takes comma-separated parameters in parentheses:
    - Up to three parameters are accepted. If four or more are given, extras are ignored.
    - If fewer parameters are given, defaults are used.
    - x (first): duration symbol. You can use h, q, e, v, w and their triplet, quintuplet, or dotted variants (default: q).
        - If `o` is specified, one full measure is used regardless of time signature.
    - y (second): number of chord notes (2-5, default: 4).
    - z (third): lowest note position (-6 to 7, default: 0).
    - If `$`, `$S`, or `$Q` appears before `C` as in `$C()`, the simultaneous chord is played as an arpeggio.
        - `$SC`: slow arpeggio.
        - `$QC`: quick arpeggio.
        - `h$C()`: duration information is written before the arpeggio symbol.
        - Although the naming overlaps with `Arp()`, `$` refers to the arpeggio notation symbol.
- For `Arp(x,y,z)`, each parameter means:
    - x: duration symbol. You can use h, q, e, v, w and their triplet, quintuplet, or dotted variants (default: q).
    - y: pattern direction, where u means ascending, d descending, ux cross ascending (pitch moves up-down-up), and dx cross descending (down-up-down).
    - z: lowest note position (-6 to 7, default: 0).
- You can append the same trailing functions as normal Phrase notation.
- Dynamic Pattern does not span across bar lines. If a pattern starts in the middle of a measure and the rest of the measure is shorter than the pattern's duration, the pattern is cut off at the end of the measure.

### Part Specification Notation
- For both Phrase and Composition, you can input to parts different from the prompt part by specifying at the beginning
    - `L1.[...]`: left1 part
    - `L.[...]`: Set same Phrase to both left1 and left2 parts simultaneously
    - `ALL.[...]`: Set same Phrase to all parts
    - `L1!.[...]`: All parts except left1

### Phrase Parallel Specification
- During chord conversion, the Phrase moves in parallel according to the root
- For `{IV}`, the entire Phrase moves a perfect fourth before chord note conversion occurs
- Note-by-note chord conversion specification is possible
    - `[>d,s,d,m,d,>>s]`: `>` indicates parallel movement, `>>` means no conversion
    - To specify multiple notes as parallel, enclose them in `< >p`
        - `[<d,m,s,d,s,m>p]`: Entire phrase is parallel
        - `[<d,s>p,m,d,s,m]`: First two notes d,s are parallel
    - To make multiple notes unconverted, use `<...>n`
- [`para()`](#function-notation-following-phrases) has the same effect as enclosing the entire phrase in `<...>p`
    - Use `para()` when you want to apply parallel to the entire phrase, and `<...>p` when you want to apply it only to part of the phrase

### Variation Function
- The Variation function allows inputting multiple Phrases to one part and specifying their playback order in Composition
    - This enables playing different Phrases periodically within a Loop
- `@n=[..]`: Add Variation by adding @n (n is number 1-9) at beginning of Phrase specification
- Added Variation Phrases can be specified in Composition as follows:
    - `{I/II@n}` Writing `@n`(n:1-9) after Chord specification starts playing Variation Phrase from beginning of this measure
    - When writing only `@n` without chord specification, the chord is treated the same as when nothing was written
    - When specified in Composition, interrupts previous Phrase even if mid-way and plays Variation Phrase
    - Even if Composition ends before Phrase, continues playing if Variation Phrase remains
- After the Variation Phrase ends, if no new Variation is specified, normal Phrase playback resumes

### Specifying a Measure Number
- `@msr(M)=[..]`: Input a Phrase that starts at the beginning of measure M
    - Playback switches at measure M even if the previous Phrase is mid-way. Without `//`, it repeats until the next Phrase starts
    - Entering again for the same measure of the same part replaces the previous one
    - It remains after playback stops, and is played the same way next time. `clear` deletes it
- In a file, writing it under `!msr(M)` has the same meaning (see [File Description Rules](#file-description-rules))

## Other Phrase Functions

### Cluster Memory Function
- You can pre-register one beat's worth of notes for use in Phrases.
- `@c=dms`: Play do-mi-so chord simultaneously.
- `[ec,x,x,c,c,x,x,c]`: Play the pre-registered chord at each `c` timing.

### Multiple Phrase Addition Input Function
- If you write `[...]+` after a Phrase and press Return, it does not play immediately and waits for the next Phrase input.
    - If you input `[bbb]` after `[aaa]+`, it is treated as `[aaabbb]` and playback data is generated.
    - Because strings are concatenated directly, `,` or `/` is also required after `c` in cases such as `[a,b,c,]+`.
- If you append rpt()+ like `[ax].rpt(2)+`, it is treated as `[axaxax]`.
    - Using this together with part specification like `L1.[...]+` results in an error.


## File Loading and Saving

### Saving Log Files

- When Loopian exits with `!quit/!q`, log files are automatically saved
    - A /log folder is automatically created in the application folder, and log files (with .lpn extension) are saved there
    - Files are named with date and time, like 2023-06-02_19-56-54.lpn
- `!save(n).`*filename*
    - Can save inputs from history line number n onwards with specified filename
    - If *filename* is omitted, date and time become the filename

### Loading Files

- `!load.`*filename* (or `!l.`*filename*): Loads the specified file
    - Only `lpn` files can be loaded, and you should omit the extension when specifying the filename
        - `*.lpn` files use the same format as log files
    - After loading a file once, entering `!load` by itself reloads the previously loaded file
- Files you want to load must be placed under the `/load` folder
    - The `/load` folder is created automatically in the application folder when you enter a load command for the first time
- You can also create subfolders under `/load` and place files there
    - To load a file from a subfolder, specify the subfolder name `xxx` with `set.path(xxx)` before loading
- `!transmit` (or `!t`): Transfers content loaded from a file
    - Valid lines after `!blk(..)` and `!msr(n)` (described later) are not played
    - Lines using `!rd(..)` (described later) are not played
- `!history.`*filename* (or `!h.`*filename*): Loads the specified file into history only
    - Commands loaded into history only are not played
    - They are shown in Scroll Text and can be selected with the up/down keys

### File Description Rules

- Each line in a file represents a single command that can be entered in the Input Window
- Lines beginning with `//` are treated as comments and are not loaded
- A blank line marks the end of the effect of `!`-based notations described below
- Lines after `!msr(n)` are transferred automatically during measure n-1 and take effect from the start of measure n
    - Phrases, Compositions, and pedals start at measure n even if the previous ones are mid-way. You can write one measure at a time, and mix in Phrases of two or more measures
    - Can be used together with `@msr(M)=[..]`
    - Users can still enter input in the Input Window during playback
- If a line is written as `!rd(n): xxx` in a file, then after loading the file, entering `!rd(n)` in the Input Window automatically inputs `xxx` (n can be any number)
- `!blk(a)`: Transfers lines starting from the line that begins with `!blk(a)` until the next blank line, or until another `!blk` or `!msr` appears
- `!blk(a,T,S..)`: You can substitute arbitrary strings within a block by increasing the number of arguments to two or more (e.g., T, S)
    - First, write `!blk(a,T)` in the file (`a` is the block name and `T` is the substitution variable), then write `T` in later lines where replacement should occur
    - For example, when you issue `!blk(a,R1)`, `T` in block `a` is replaced with `R1`
- `!msr(n)`: After entering this, running the `resume` command starts playback from the line that begins with `!msr(n)`
    - Playback starts in the same state as if played from the beginning, and Phrases continuing from earlier measures start mid-way. However, ties from the previous measure are not connected
- `!clear` (or `!c`) clears all content loaded from the file

### File Conversion

- Function to convert from part division notation to chronological notation
    - `!cnv2tl.`*filename* converts and saves with filename+tl.lpn
    - Refer to [Data Input Methods](#data-input-methods)

## Additional Extended Specifications

### Playback Commands

- `rit.`: Gradually slow tempo, return to original tempo at beginning of next measure
    - `rit.poco`: Weak slowdown
    - `rit.molto`: Strong slowdown
    - `rit.bar(2)`: Apply rit. over 2 measures
    - `rit.bpm(120)`: Continue at tempo 120 after rit.
    - `rit.fermata(2)`: Hold for 2 seconds after rit., then continue
    - `rit.fermata`: Play first beat of measure after rit. and stop
        - If ending performance, specify `fine`; to resume, specify `resume`
    - `rit.fine`: Apply rit. and end performance at the end of that measure
    - These can be combined, e.g. `rit.poco.bar(2).bpm(100)`
    - To start or end in the middle of a measure, see [Tempo Changes within a Measure](#tempo-changes-within-a-measure)
    - If you enter rit. during a rit. or a fermata, it continues as another rit. from where the current rit. ends, starting at the tempo reached there
        - Only one continuation can be reserved; the one entered later remains
        - After a fermata, it starts from where playback resumes
    - A rit. entered during `rit.fine` is ignored
    - If you re-enter a `rit.fine` that has not started yet as a rit. without fine, the fine is also canceled
- `sync`: Synchronize the part's Phrase and Composition at the beginning of the next measure
    - It also works when the input part is a Violin part (`V1`, `V2`)
    - `sync.right`: Right hand parts (right1/2)
    - `sync.left`: Left hand parts (left1/2)
    - `sync.all`: All parts
- `fine`: End sequence after current measure finishes
    - `fine.next`: End after next measure finishes
    - `fine.beat(2)`: End at 2nd beat of next measure (2,3,4)
- `clear`: Clear data
    - Without arguments, clears all parts and stops playback
    - `clear.L1`: Clear L1 part content. Similarly for L2,R1,R2
    - `clear.env`: Reset key, meter, bpm, oct to default values rather than data
- `efct`: MIDI Controller output
    - `efct.cc70(nn)`: Send nn(0-127) to cc70
    - `efct.dmp(nn)`: Send nn(0-127) when cc64 Damper turns on
- When you press Ctrl plus a number key during playback, the tempo is temporarily reduced by (number × 10) percent.
- Ctrl+V pastes the clipboard text into the input line.
- By writing `&&` and placing separate commands on both sides, you can specify multiple commands on a single line.
    - `&&` cannot be used within file descriptions.

### Tempo Changes within a Measure
- Add `.beat(N)` to change the tempo or hold at the start of beat N
    - `set.bpm(60).beat(3)`: Tempo 60 from beat 3
    - `fermata(1.5).beat(4)`: Play the note on beat 4, hold for 1.5 seconds, then continue
    - `rit.beat(4)`: Slow down from the beginning of the measure, return to original tempo at beat 4
- For `rit.`, `.from(N)` specifies the beat where it starts
    - `rit.from(2).beat(4)`: Slow down from beat 2, return to original tempo at beat 4
    - `rit.from(3).bar(2).beat(4)`: Slow down from beat 3, return to original tempo at beat 4 of the next measure
    - `rit.from(2).beat(4).fermata(2).bpm(60)`: Hold for 2 seconds at beat 4, then continue at tempo 60
- Write positions inside a beat as fractions. `beat(2:1/2)` is halfway through beat 2; `beat(2:1/3)` is the second note of a triplet on beat 2
- Under `!msr(M)` in a file, beats refer to measure M; in the Input Window, to the next measure

```
!msr(8)
rit.from(3).fermata(2)
[d,r,m,f]

!msr(9)
set.bpm(60).beat(3)
[s,f,m,r]
```

- Tempo changes and fermatas written in the middle of a rit. take effect where the rit. ends
- `.beat(N)` cannot be used with `fermata` without seconds, or with `rit.fine`
- `.beat(N)`, `.from(N)` and `fermata(S)` can be used only during playback or under `!msr(M)`

### Direct Play Mode with the PC Keyboard

- Direct play mode lets you use the PC Keyboard as a musical keyboard and play directly by typing on the PC Keyboard.
- `directplay` (or `dp`) enters direct play mode; Esc exits it.
- In this mode, each key below plays a note of the input part for as long as it is held (velocity 100). The prompt changes to something like `R1-`.
- Middle row `A` `S` `D` `F` `G` `H` `J` `K`: d r m f s l t +d
- Upper row `W` `E` `T` `Y` `U`: di ri fi si li
- Holding `Q` as well lowers the note by one octave; holding `I` raises it by one octave.
- The pitch follows the oct of the input part and the key.
- You cannot type text in this mode. Ctrl plus a number key still works.
- All notes stop when you exit the mode or when the Loopian window becomes inactive.
- When writing direct play mode in a file, write `directplay.off` (or `dp.off`) to exit the mode.

### Additional Set Command Specifications

- `set.input(fixed)`: Method for determining octave when inputting scale degrees
    - `fixed`: Input scale degrees are absolute positions (d-t within same octave)
    - `closer`: Without +- indication, uses pitch close to previous note (-5..6/s..fi) (default)
    - `upcloser`: Without +- indication, uses range one octave above previous note (1..11/d..t)
- `set.samenote(modeling)`: Behavior for repeated notes
    - `modeling`: For modeling sound sources, note off is sent only once (default)
    - `common`: For general MIDI sound sources, note off is sent as many times as note on
- `set.turnnote(5)`: Position to fold converted pitch in para specification (0-11, default=5)
- `set.path(name)`: Specify directory name under load to read from
- `set.flowreso(reso)`: Represent FLOW part tick resolution as note value.
- `set.flowvel(vel)`: Similar to `FLOW.dyn(xx)`, but directly specifies velocity value.
- `set.midi_input_ch(ch)`: Allow FLOW MIDI Input Ch to use channels other than 12/13ch.
- `set.elasticity(type, depth)`: Set tempo fluctuation within one measure.
    - type: choose fluctuation type (0:none, 1:Ballad, 2:Swing)
        - Swing works only in x/4 time. In other time signatures it is automatically disabled, and it works again when the time signature returns to x/4
    - depth: set strength of the selected type in range 0..10

### More Detailed Control of Damper Pedal

- `DAMPER.[]` `D.[]` can control the Damper Pedal.
- Inside `[]`, describe the pedal state using the symbols below. The measure separator is `/`.
    - `_`: press (pedal down)
    - `-`: half (half‑pedal)
    - `*`: release (pedal up)
- `[____/-*-*]`: Within a measure, write as many symbols as the number of beats.
    - `[__/_*/*____]`: If fewer than the number of beats, the last symbol continues; if there are extra symbols, they are ignored.
- `[_/*/_]`: If there is only one symbol between bar lines, that state continues for one measure.
- A `,` between beats causes a momentary release. `;` makes a momentary half‑pedal between beats.
- `!/`: To keep the pedal depressed across a bar line, put `!` before `/`.
    - In a measure that does not end with `!`, the pedal is always released at the end of the last beat.
- When the time signature changes, the loop does not stop, and each measure is read in the new time signature.
    - Symbols for beats that no longer fit are dropped; for missing beats, the last symbol continues.
- Even if `X``O` are specified in Composition, explicit pedal control takes precedence.
- Priority: `DAMPER.[]` > `.dmp(off)` > `{X/O}`

### Detailed Specifications of Musical Expression Functions

- `asMin()` or `as(VI)`: When parallel is specified, treat the Phrase as the VI scale and move it in parallel by the interval difference from VI.
- For musical expression functions that control volume or note length, you can also specify them by connecting a part name and function with a dot, without writing a Phrase.
    - `L2.stacc()`: Set L2 to staccato (also available: `legato()`).
    - `R1.dyn(mf)`: Immediately set R1 volume to mf.
        - `dyn(/f)`: Become f at the beginning of the next measure (not yet implemented).
        - `dyn(<f)`: If current LOOP volume is less than or equal to f, start crescendo from the beginning of this LOOP and become f at the beginning of the next measure.
        - `dyn(>p)`: If current LOOP volume is greater than or equal to p, start diminuendo from the beginning of this LOOP and become p at the beginning of the next measure.

## Graphic

- `graph.light`: Change to white-based screen
- `graph.dark`: Change to black-based screen
- `graph.title(XXX,YYY)`: Display XXX as title, YYY as subtitle at the top of screen.
- `graph.part(off)`: Hide the status of each part (`R1 ---`, etc.). `graph.part(on)` shows it again
- Graphic patterns can be set as follows:
    - `graph.ripple`: Water ripple pattern (default)
    - `graph.voice`: Pattern showing each separated voice as circles
    - `graph.lissa`: Pattern showing lines connecting two Lissajous figures
    - `graph.beatlissa(0/1)`: Pattern showing a Beat-synced Lissajous waveform (`0`: single figure, `1`: per beat count)
    - `graph.sinewave`: Sine wave synchronized with the sound
    - `graph.rain`: Pattern that simulates falling rain
    - `graph.fish`: Pattern that simulates fish swimming
    - `graph.jumping`: Pattern where shapes bounce with the beat
    - `graph.wavestick`: Pattern where stick-like shapes across the screen form a sine-wave pattern
    - `graph.circlethreads`: Pattern where random threads appear in a circle at the center of the screen
    - `graph.noteroll(v/h)`: Pattern where circles appear in a piano-roll style according to note pitch (`v`: vertical, `h`: horizontal)
    - `graph.spring`: Pattern where springs and weights are arranged side by side, with the weights swinging in time with the music
    - `graph.block(u/d)`: Pattern where stacked square blocks show the loudness of each pitch range like a graphic equalizer (low notes on the left, high notes on the right; `u`: bars rise from the bottom, `d`: bars hang from the top)
- `graph.list`: Display a numbered list of the patterns above
- `graph.ptn(N)`: Change to the pattern specified by number `N` shown in `graph.list`
- `graph.auto(bar,ptn)`: Automatically change patterns when measures change
    - `bar`: number of measures between changes, `ptn`: pattern ID sequence connected by hyphens such as `1-2-3`
    - For patterns with `(0/1)`, `(v/h)`, or `(u/d)`, add the option after the number (e.g. `graph.auto(4,1(1)-6(h))`). If omitted, `0`, `v`, or `u` is used. The same applies to `graph.ptn(6(h))`
    - If `bar` is `0`, auto mode is disabled
- Pressing shift + space changes Text display status in 8 stages as follows. After 8 returns to 1.
    - 1: Normal display. Graphic displays as layer behind text.
    - 2: Same as 1, but Input Window hidden.
    - 3: Scroll Text becomes slightly transparent. Graphic displays as layer in front of Scroll Text.
    - 4: Same as 3, but Input Window hidden.
    - 5: Scroll Text becomes very transparent. Graphic displays as layer in front of Scroll Text.
    - 6: Same as 5, but Input Window hidden.
    - 7: Scroll Text hidden. Only Graphic Pattern and Input Window displayed.
    - 8: Only Graphic Pattern, Scroll Text and Input Window hidden.

## setting.toml Description

- [window_size] sets default window size when launching application
- [midi] sets Loopian's MIDI environment
    - After `midi_out =`, write device name of sound source to play MIDI output from Loopian
    - After `midi_ext_out =`, write device name with MIDI OUT terminal to connect to Loopian::ORBIT when outputting MIDI
    - After `midi_device =`, write device name outputting MIDI when inputting MIDI from Loopian::ORBIT
    - Above device names are output on terminal when launching Loopian as follows:
        - After line saying `--MIDI Output List--`, list of MIDI Devices Loopian can output to is displayed
        - After line saying `--MIDI Input List--`, list of MIDI Devices that can input to Loopian is displayed
- [command] `init_commands` allows you to describe commands that you want to be automatically input at application startup as an array

## Performance with Loopian::ORBIT/QUBIT

- MIDI information from Loopian::ORBIT/QUBIT is received by an internal part called `FLOW` part, which performs appropriate processing
- `FLOW` part can input Composition with part specification like `FLOW.{...}`.
    - Cannot input Phrase.
- `FLOW.dyn(mp)`: Change the velocity value using the same specification method as dyn().
    - `FLOW.dyn()`: When no argument is provided, it uses the input velocity (default).
- `FLOW.static(...)`: Even when not playing, you can specify a chord via the arguments.
- Composition playing in FLOW part is output externally via USB MIDI, and input side receives via UART MIDI
    - Composition is transmitted in AAh-0rh-cch format
        - AAh: Send Poly After Touch to MIDI Ch.11
        - 0rh: root (0-11)
        - cch: CHORD_TABLE[] index number

## Use Cases

### Data Playback Methods

- Data in the load folder is played back using the following steps:
    1. Launch Loopian
    1. Specify folder name(xxx) containing song data with `set.path(xxx)`
    1. Specify song data with `!l.yyy` (to play yyy.lpn, specify only yyy)
    1. Transfer loaded data from a file with `!transmit` or `!t`
    1. Play with `play` or `p`
    1. After playback, stop with `stop` or `.`
- To play from middle of measure:
    1. Specify filename(yyy) and measure number(M) with `!l.yyy.msr(M)`
        - From the second time, you can omit the filename, as in `!l.msr(M)`
    1. Play with `resume`

### Data Input Methods

- When inputting song data, follow these steps:
    1. Create new folder under load folder as needed, create text file named `xxx.lpn`
    1. Write necessary settings, such as set commands, at the beginning for song playback
        - Write clear at start, then set meter, key, bpm
        - Set graph as needed so screen doesn't depend on state before load
    1. Input song data by part using `@msr(M)=[]` (part division notation)
    1. Comment out parts as needed to mute unnecessary parts for confirmation
    1. For playback, input `!l.*filename*.msr(n)` (n is measure number) then `resume` to play from arbitrary measure number for checking input content (filename can be omitted from second time)
        - Can also be split into `!l`,`!t`,`set.msr(M)`,`resume`
    1. After inputting all parts, rearrange parts in measure order and rewrite with `!msr(M)=[]` notation (chronological notation)
        - `!cnv2tl` command available to automatically convert part division notation to chronological notation
        - This notation is more visually enjoyable as it loads sequentially during automatic loading at playback
    1. Add tempo changes etc.
- Ties across measures can be written by putting `_` at the start of the next Phrase, so an entire song can be written one measure per line

## Automatic Internal Application Processes

- Automatically converts pitches according to specified chord
    - For phrases of eighth notes or shorter in succession, treats as arpeggio-like playing and tries to avoid same notes continuing
- Changes velocity (note strength) according to beat and tempo
    - Slightly shifts velocity randomly
- Unless `noped` is specified, automatically calculates pedal information according to the most detailed chord specification
    - When the same chord continues, re-presses once per measure