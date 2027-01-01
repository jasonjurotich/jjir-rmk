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
