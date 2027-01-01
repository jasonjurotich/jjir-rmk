# What every key does

Drawn from the firmware by a test (`keys/src/tests/sheet.rs`): do not edit it by
hand. After a change of the keymap, in `keys/`:

    KEYS_MD=write cargo test keys_md

| Sign | Meaning |
|---|---|
| `L: }` | the key L gives } on this layer |
| `W (Select)` | tap: W; hold: the layer or key in the brackets |
| `▼` | the key you are holding to be on this layer |
| `·` | **free**; until it gets a job it does what it does on the base layer |
| `–` | **free**, does nothing |
| `Half -6` | transpose by that many semitones |
| `Macro 6`, `Macro 7` | **free**: two empty macros for your own text (`keys/src/macros.rs`) |
| `Picture` | an area of the screen, with the grid app |
| ⌃ ⌥ ⇧ ⌘ | Ctrl, Alt (Option), Shift, Cmd |

The last row of each table are the thumbs: outer, middle and inner on the left,
then inner, middle and outer on the right. Before you give a free `·` key a job:
on the base layer some of them are Shift, Ctrl, Alt or Cmd when held, and here
that is lost.

On layer 11 many letters do something else when held (the main `README.md`).

| Layer | Name | How to get there | Free keys |
|---|---|---|---|
| 0 | Base | always there | 2 |
| 1 | Numbers | hold **D** or **K** | 4 |
| 2 | Navigation | hold **X** or **.** | 17 |
| 3 | Mouse | hold **S** or **L**; tap **right outer thumb** on layer 0 (Base) | 5 |
| 4 | Media | hold **A** or **Enter** | 14 |
| 5 | Symbols | hold **F** or **J** | 6 |
| 6 | Selection | hold **W** or **O** | 20 |
| 7 | MIDI notes | tap **Q** on layer 1 (Numbers); tap **right middle thumb** on layer 8 (Octave and transpose) | 0 |
| 8 | Octave and transpose | tap **right outer thumb** on layer 7 (MIDI notes); tap **right outer thumb** on layer 9 (Chords) | 16 |
| 9 | Chords | tap **Z** on layer 1 (Numbers); tap **right outer thumb** on layer 8 (Octave and transpose) | 2 |
| 10 | Pointer grid (iPhone, iPad) | **F**, **V**, **A** or **Z** on layer 3 (Mouse) | 2 |
| 11 | Pointer grid (any computer) | **X** on layer 3 (Mouse) | 2 |

## Layer 0: Base

| pinky     | ring       | middle  | index     | index |     | index | index     | middle       | ring       | pinky         |
| --------- | ---------- | ------- | --------- | ----- | --- | ----- | --------- | ------------ | ---------- | ------------- |
| Q         | W (Select) | E (⇧)   | R         | T     |     | Y     | U         | I (⇧)        | O (Select) | P             |
| A (Media) | S (Mouse)  | D (Num) | F (Sym)   | G     |     | H     | J (Sym)   | K (Num)      | L (Mouse)  | Enter (Media) |
| Z (⌃)     | X (Nav)    | C       | V (⌥)     | B     |     | N     | M (⌥)     | , (⌃)        | . (Nav)    | Bksp (⌘)      |
|           |            | Esc (⌘) | ⌃⌘Tab (⌘) | –     |     | –     | Space (⇧) | Mouse on/off |            |               |

Free: left inner thumb, right inner thumb.

## Layer 1: Numbers

Get there: hold **D** or **K**.

| pinky            | ring  | middle | index | index  |     | index  | index | middle | ring | pinky      |
| ---------------- | ----- | ------ | ----- | ------ | --- | ------ | ----- | ------ | ---- | ---------- |
| Q: MIDI on/off   | W: F7 | E: F8  | R: F9 | T: F10 |     | Y: \\  | U: 7  | I: 8   | O: 9 | P: -       |
| A: F10           | S: F4 | D: F5  | F: F6 | G: F11 |     | H: `*` | J: 4  | K: 5   | L: 6 | Enter: +   |
| Z: Chords on/off | X: F1 | C: F2  | V: F3 | B: F12 |     | N: .   | M: 1  | ,: 2   | .: 3 | Bksp: Bksp |
|                  |       | ·      | ·     | –      |     | –      | 0     | :      |      |            |

Free: left outer thumb, left middle thumb, left inner thumb, right inner thumb.

## Layer 2: Navigation

Get there: hold **X** or **.**.

| pinky | ring          | middle           | index | index         |     | index  | index       | middle    | ring    | pinky        |
| ----- | ------------- | ---------------- | ----- | ------------- | --- | ------ | ----------- | --------- | ------- | ------------ |
| Q: ·  | W: ·          | E: ·             | R: ·  | T: ·          |     | Y: ⇧⌘N | U: Dark     | I: Bright | O: ⌘[   | P: ⌘]        |
| A: ·  | S: iPad app ← | D: iPad all apps | F: –  | G: iPad app → |     | H: ⌃←  | J: ⌃⇧Tab    | K: ⌃↑     | L: ⌃→   | Enter: ⌃Tab  |
| Z: ·  | X: ▼          | C: ·             | V: ·  | B: ·          |     | N: End | M: PageDown | ,: PageUp | .: Home | Bksp: Delete |
|       |               | ·                | ·     | –             |     | –      | ·           | ·         |         |              |

Free: left Q W E R T A F Z C V B; left outer thumb, left middle thumb, left inner thumb, right inner thumb, right middle thumb, right outer thumb.

## Layer 3: Mouse

Get there: hold **S** or **L**; tap **right outer thumb** on layer 0 (Base).

| pinky                     | ring                        | middle      | index                   | index           |     | index       | index       | middle         | ring        | pinky          |
| ------------------------- | --------------------------- | ----------- | ----------------------- | --------------- | --- | ----------- | ----------- | -------------- | ----------- | -------------- |
| Q: ¡                      | W: Thumb: grid app (Select) | E: ¨ accent | R: Grid signs on/off    | T: radio strong |     | Y: ` accent | U: Click    | I: Right click | O: ~ accent | P: ´ accent    |
| A: Grid iPad (Media)      | S: ▼                        | D: đ        | F: Grid iPhone          | G: radio normal |     | H: Mouse ←  | J: Mouse ↓  | K: Mouse ↑     | L: Mouse →  | Enter: Enter   |
| Z: Grid iPad sideways (⌃) | X: Grid computer (Nav)      | C: Đ        | V: Grid iPhone sideways | B: radio low    |     | N: Scroll ← | M: Scroll ↓ | ,: Scroll ↑    | .: Scroll → | Bksp: ˇ accent |
|                           |                             | ·           | ·                       | –               |     | –           | Click       | ·              |             |                |

Free: left outer thumb, left middle thumb, left inner thumb, right inner thumb, right outer thumb.

## Layer 4: Media

Get there: hold **A** or **Enter**.

| pinky | ring  | middle | index      | index |     | index      | index      | middle   | ring     | pinky      |
| ----- | ----- | ------ | ---------- | ----- | --- | ---------- | ---------- | -------- | -------- | ---------- |
| Q: ·  | W: ·  | E: ·   | R: ·       | T: ·  |     | Y: Rewind  | U: Forward | I: Vol - | O: Vol + | P: Play    |
| A: ▼  | S: ⌥↑ | D: ·   | F: Picture | G: ⌥↓ |     | H: ←       | J: ↓       | K: ↑     | L: →     | Enter: Tab |
| Z: ·  | X: ·  | C: ·   | V: ⌃⌥Tab   | B: ·  |     | N: Macro 6 | M: Macro 7 | ,: ⌃⌘Q   | .: ⇧⌘4   | Bksp: /    |
|       |       | ·      | ·          | –     |     | –          | ⇧⌘5        | ⇧⌘3      |          |            |

Free: left Q W E R T D Z X C B; left outer thumb, left middle thumb, left inner thumb, right inner thumb.

## Layer 5: Symbols

Get there: hold **F** or **J**.

| pinky  | ring        | middle | index | index |     | index | index    | middle | ring | pinky    |
| ------ | ----------- | ------ | ----- | ----- | --- | ----- | -------- | ------ | ---- | -------- |
| Q: !   | W: @        | E: #   | R: $  | T: %  |     | Y: /  | U: &     | I: (   | O: ) | P: _     |
| A: Tab | S: backtick | D: <   | F: >  | G: =  |     | H: [  | J: ]     | K: {   | L: } | Enter: " |
| Z: ;   | X: ~        | C: ^   | V: \| | B: ·  |     | N: ;  | M: :     | ,: ¿   | .: ? | Bksp: '  |
|        |             | ·      | ·     | –     |     | –     | CapsLock | ·      |      |          |

Free: left B; left outer thumb, left middle thumb, left inner thumb, right inner thumb, right outer thumb.

## Layer 6: Selection

Get there: hold **W** or **O**.

| pinky | ring | middle | index | index |     | index  | index  | middle | ring   | pinky       |
| ----- | ---- | ------ | ----- | ----- | --- | ------ | ------ | ------ | ------ | ----------- |
| Q: ·  | W: ▼ | E: ·   | R: ·  | T: ·  |     | Y: ⇧⌘← | U: ⇧⌘↓ | I: ⇧⌘↑ | O: ⇧⌘→ | P: ¨ accent |
| A: ·  | S: · | D: ·   | F: ·  | G: ·  |     | H: ⇧←  | J: ⇧↓  | K: ⇧↑  | L: ⇧→  | Enter: đ    |
| Z: ·  | X: · | C: ·   | V: ·  | B: ·  |     | N: ⌥⇧← | M: ⌥⇧↓ | ,: ⌥⇧↑ | .: ⌥⇧→ | Bksp: Đ     |
|       |      | ·      | ·     | –     |     | –      | ·      | ·      |        |             |

Free: left Q E R T A S D F G Z X C V B; left outer thumb, left middle thumb, left inner thumb, right inner thumb, right middle thumb, right outer thumb.

## Layer 7: MIDI notes

Get there: tap **Q** on layer 1 (Numbers); tap **right middle thumb** on layer 8 (Octave and transpose).

| pinky  | ring   | middle  | index  | index  |     | index  | index  | middle    | ring   | pinky     |
| ------ | ------ | ------- | ------ | ------ | --- | ------ | ------ | --------- | ------ | --------- |
| Q: C5  | W: D5  | E: A4   | R: B4  | T: E5  |     | Y: C6  | U: D6  | I: A5     | O: B5  | P: E6     |
| A: C4  | S: D4  | D: E4   | F: F4  | G: G4  |     | H: C5  | J: D5  | K: E5     | L: F5  | Enter: G5 |
| Z: C#4 | X: D#4 | C: A#4  | V: F#4 | B: G#4 |     | N: C#5 | M: D#5 | ,: A#5    | .: F#5 | Bksp: G#5 |
|        |        | to Base | A3     | G3     |     | G6     | F6     | to Octave |        |           |

Free: none.

## Layer 8: Octave and transpose

Get there: tap **right outer thumb** on layer 7 (MIDI notes); tap **right outer thumb** on layer 9 (Chords).

| pinky      | ring       | middle      | index       | index       |     | index | index   | middle    | ring | pinky    |
| ---------- | ---------- | ----------- | ----------- | ----------- | --- | ----- | ------- | --------- | ---- | -------- |
| Q: Half -6 | W: Half -5 | E: Half -4  | R: Half -3  | T: Half -2  |     | Y: ·  | U: ·    | I: ·      | O: · | P: ·     |
| A: Half -1 | S: Half +0 | D: Half +1  | F: Half +2  | G: Half +3  |     | H: ·  | J: ·    | K: ·      | L: · | Enter: · |
| Z: Half +4 | X: Half +5 | C: Octave 1 | V: Octave 2 | B: Octave 3 |     | N: ·  | M: ·    | ,: ·      | .: · | Bksp: ·  |
|            |            | to Base     | Octave -1   | Octave 0    |     | –     | to MIDI | to Chords |      |          |

Free: right Y U I O P H J K L Enter N M , . Bksp; right inner thumb.

## Layer 9: Chords

Get there: tap **Z** on layer 1 (Numbers); tap **right outer thumb** on layer 8 (Octave and transpose).

| pinky     | ring       | middle  | index | index     |     | index     | index     | middle    | ring     | pinky       |
| --------- | ---------- | ------- | ----- | --------- | --- | --------- | --------- | --------- | -------- | ----------- |
| Q: C high | W: C# high | E: A    | R: B  | T: D high |     | Y: bass   | U: bass 3 | I: maj7   | O: dim   | P: aug      |
| A: C      | S: D       | D: E    | F: F  | G: G      |     | H: bass 4 | J: bass 5 | K: 7      | L: minor | Enter: add9 |
| Z: C#     | X: D#      | C: A#   | V: F# | B: G#     |     | N: bass 7 | M: bass 9 | ,: 6      | .: flat5 | Bksp: sus4  |
|           |            | to Base | –     | –         |     | sus2      | flat9     | to Octave |          |             |

Free: left middle thumb, left inner thumb.

## Layer 10: Pointer grid (iPhone, iPad)

Get there: **F**, **V**, **A** or **Z** on layer 3 (Mouse).

| pinky | ring | middle | index | index |     | index | index | middle | ring | pinky        |
| ----- | ---- | ------ | ----- | ----- | --- | ----- | ----- | ------ | ---- | ------------ |
| Q: Q  | W: W | E: E   | R: R  | T: T  |     | Y: Y  | U: U  | I: I   | O: O | P: P         |
| A: A  | S: S | D: D   | F: F  | G: G  |     | H: H  | J: J  | K: K   | L: L | Enter: Close |
| Z: Z  | X: X | C: C   | V: V  | B: B  |     | N: N  | M: M  | ,: ,   | .: . | Bksp: Back   |
|       |      | Close  | Close | –     |     | –     | Space | Close  |      |              |

Free: left inner thumb, right inner thumb.

## Layer 11: Pointer grid (any computer)

Get there: **X** on layer 3 (Mouse).

| pinky | ring | middle | index | index |     | index | index | middle | ring | pinky        |
| ----- | ---- | ------ | ----- | ----- | --- | ----- | ----- | ------ | ---- | ------------ |
| Q: Q  | W: W | E: E   | R: R  | T: T  |     | Y: Y  | U: U  | I: I   | O: O | P: P         |
| A: A  | S: S | D: D   | F: F  | G: G  |     | H: H  | J: J  | K: K   | L: L | Enter: Enter |
| Z: Z  | X: X | C: C   | V: V  | B: B  |     | N: N  | M: M  | ,: ,   | .: . | Bksp: Back   |
|       |      | Close  | Close | –     |     | –     | Space | Close  |      |              |

Free: left inner thumb, right inner thumb.

## Two keys together

| Layer | Keys | What |
|---|---|---|
| 7 MIDI notes | left middle + left inner thumb | back to the base layer |
| 7 MIDI notes | right inner + right middle thumb | to octave and transpose |
| 7 MIDI notes, 9 Chords | left outer + right outer thumb | all notes off |

## Keys that change

The left middle thumb is ⌃⌘Tab on the Mac, where it opens a grid app that is not
part of this repository; give it any job there. In an iPhone or iPad it opens the
pointer grid that was used last there (F, V, A or Z on the mouse layer), also after
the dongle lost power. In Windows and Linux, and after X, it opens the grid for
any computer, and F on the media layer takes its picture with it. W: ⌃⌘Tab, until the
keyboard moves or a grid is opened. Held it is always ⌘. How it knows: the main `README.md`.
