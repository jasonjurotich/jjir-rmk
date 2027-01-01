# jjir-rmk

Firmware for a wireless split keyboard, all in Rust: two halves, and a small USB
dongle that is the keyboard, mouse and MIDI device of a computer, iPhone or iPad.
The radio link is encrypted with post-quantum keys.

**Based on [RMK](https://github.com/rmk-rs/rmk) by Haobo Gu and contributors.** This
is not the official RMK. What comes from there and what we changed in it is in
[`NOTICE.md`](NOTICE.md).

> **Still being tested.** It has run on one keyboard, mine, since 2026-12-25. Expect
> changes and mistakes. Nobody outside has checked the encryption. Use it at your own
> risk, and keep the files of your old firmware as the way back.

## What it runs on

| Part | Board |
|---|---|
| Left and right half | Corne with 5 columns, each with a nice!nano (nRF52840) |
| Dongle | Seeed XIAO nRF52840, in a USB port |

Another keyboard needs its own pins (`keyboard/corne/src/board.rs`), its own keymap
size and, with another bootloader, its own start address
(`keyboard/corne/build.rs`). There is no configuration file for that.

## What we added

- **Our own radio link** instead of Bluetooth: IEEE 802.15.4 frames on the same chip,
  through Embassy's Rust driver. RMK's Bluetooth on Nordic chips links two closed
  libraries of Nordic. Here the firmware has no C and no closed library.
- **Encryption, always on:** ML-KEM-768 (post-quantum) and X25519, together with a
  secret that is stored at pairing; HKDF-SHA-384; ChaCha20-Poly1305. New keys on every
  connection. Changed and repeated frames are refused.
- **The key that wakes a half is typed.** A half turns itself off after 15 minutes. Any
  key starts it, and the first six keys wait for the link, about 0.5 s.
- **A weak signal loses no keys:** the connection and the pressed keys survive gaps of
  a few seconds.
- **Radio strength on three keys,** for quiet or crowded places.
- **A pointer grid:** two letters put the pointer somewhere on the screen and click. For
  iPhone, iPad and any computer, with nothing to install there.
- **A thumb key that knows where the keyboard is** and opens the right grid.
- **MIDI:** notes, chords, octaves and transposing.
- **A journal** of the last 24 connections, to find out why a half dropped. It never
  says which key was pressed.
- **Virtual boards:** `boardsim` runs the finished firmware files with three boards,
  radio and USB. `testpair` flashes and checks two real spare boards.

Left out of RMK: Bluetooth, Vial and Rynk (editors for the keymap), displays and
encoders. **Without the dongle the keyboard does not work.**

## The layers

The keymap is the one I use, without my two private text macros. All 12 layers, key by
key: **[`keyboard/KEYS.md`](keyboard/KEYS.md)**. The base layer, with what a key does
while it is held in brackets:

| pinky     | ring       | middle  | index     | index |     | index | index     | middle       | ring       | pinky         |
| --------- | ---------- | ------- | --------- | ----- | --- | ----- | --------- | ------------ | ---------- | ------------- |
| Q         | W (Select) | E (⇧)   | R         | T     |     | Y     | U         | I (⇧)        | O (Select) | P             |
| A (Media) | S (Mouse)  | D (Num) | F (Sym)   | G     |     | H     | J (Sym)   | K (Num)      | L (Mouse)  | Enter (Media) |
| Z (⌃)     | X (Nav)    | C       | V (⌥)     | B     |     | N     | M (⌥)     | , (⌃)        | . (Nav)    | Bksp (⌘)      |
|           |            | Esc (⌘) | ⌃⌘Tab (⌘) | –     |     | –     | Space (⇧) | Mouse on/off |            |               |

| Layer | For |
|---|---|
| 0 Base | letters |
| 1 Numbers | numbers, F1 to F12, the way to MIDI |
| 2 Navigation | desktops, tabs, pages, the next app on an iPad |
| 3 Mouse | pointer, clicks, scrolling, accents, pointer grids, radio strength |
| 4 Media | arrows, volume, pictures of the screen |
| 5 Symbols | brackets and signs |
| 6 Selection | arrows with Shift, for marking text |
| 7, 8, 9 | MIDI notes; octave and transposing; chords |
| 10, 11 | the letters of the pointer grids: iPhone and iPad; any computer |

- To change a key, edit `keyboard/keys/src/keymap.rs`. Then draw `KEYS.md` again, as its
  first lines say; a test fails until you do.
- Macros are in `keyboard/keys/src/macros.rs`. Numbers 6 and 7 are empty, on N and M of
  the media layer. Put no passwords there: whoever has the dongle can read them.
- The accents and `¿ ¡ đ` need the input source "Unicode Hex Input" on a Mac.

## Build and flash

You need [Rust](https://rustup.rs). The right version and target come by themselves.
Only tried on a Mac.

    cd keyboard/flashfiles
    cargo run

This writes the files to `keyboard/flash/`:

| File | For |
|---|---|
| `left.uf2`, `right.uf2`, `dongle.uf2` | the keyboard |
| `unpair-half.uf2`, `unpair-dongle.uf2` | makes a board forget its partner |
| `test-dongle.uf2`, `test-half-that-plays.uf2` | two spare boards, for `testpair` |

1. Connect one board by USB and tap its reset twice, quickly. It shows a drive.
2. Copy its file to that drive. The board restarts by itself.
3. Do the same with the other two.
4. Plug the dongle into the computer, and switch both halves off and on.

The boards need the Adafruit bootloader with the usual start addresses, 0x26000 on the
nice!nano and 0x27000 on the XIAO. It stays on them and is written in C. A double tap on
a half that sleeps only wakes it: do it again. The firmware ends before 0xEA000 and keeps
its secrets up to 0xEC000. ZMK keeps its settings after that, so they survive.

### Pairing

Dongle and halves find each other alone, in the first 5 minutes after power-on. Once
paired, a board accepts no other partner.

**Known limit:** the first contact trusts whoever answers. Somebody within radio range
in those minutes could take the place of a half. Pair at home.

To change one board, copy the unpair file to ALL of them. Each one shows its drive again
when it is done. Then copy the real files.

## Pointer grid

On the mouse layer, with S or L held:

| Key | What |
|---|---|
| F, V | grid for an iPhone; the same sideways |
| A, Z | grid for an iPad; the same sideways |
| X | grid for any computer |
| R | the pointer shows the way, or not; the dongle remembers it |
| W | the left middle thumb is ⌃⌘Tab until the keyboard moves |

Then two letters, column and row: the pointer goes there and clicks. Which cell is where:
[`keyboard/maps`](keyboard/maps). On an iPhone or iPad, AssistiveTouch must be on. Nothing
can draw over other apps there, so the pointer shows that the grid waits: at the top in
the middle for the column, at the top of a column for the row. The blue light of the
dongle is on meanwhile.

While it is open, **Space** means go there without a click, and **Backspace** takes the
first letter back. **Enter** or a thumb closes it, and so do 8 s without a key.

The grid for any computer has 28 columns and rows, and more keys:

| Keys | What |
|---|---|
| third key | clicks in one of 10 x 4 smaller cells, as on the keyboard. The row of the numbers: Q to P with F or J held, or the numbers with D or K held |
| Enter, Space | click in the middle of the cell. With Shift right, with Cmd double, with Ctrl middle |
| Alt + third key or Enter | a drag begins, and ends the same way |
| a pinky held + H J K L | one step further, with Shift ten |
| right pinky + F, 2 letters, 2 letters | a picture of that area. Enter instead of letters: the window in front |
| Backspace | one step back |

The picture is made by the computer: Cmd+Shift+4 on a Mac, Win+Shift+S on Windows, Print
on Linux.

### What the left middle thumb opens

| Where | How the dongle knows | What it does |
|---|---|---|
| Mac | the program `corne-here` says it every 2 s | ⌃⌘Tab, which opens a grid app of mine that is not in this repository |
| iPhone, iPad | nobody says anything | the grid used last there, also after unplugging |
| iPad with a remote desktop app in front | the app says it over MIDI every 2 s | ⌃⌘Tab |
| Windows, Linux | by what they ask over USB | the grid for any computer |

Over USB an iPhone looks like a Mac, so without `corne-here` a Mac counts as an iPhone.
Install it with `keyboard/testpair/corne-here.plist`, or press X on the mouse layer to
have the grid for any computer. The messages are at the top of
`keyboard/midi/src/sysex.rs`.

## Battery

Each half sends one sign of life per second, normally at 0 dBm, and radio and crystal
are off in between. Simulated, for the chip alone: 21 uA awake without typing, about
0.3 mA while typing 5 keys per second, 3 uA asleep.

On the real keyboard, by the level it reports itself, from 2026-12-26 to 2027-01-01:

| Half | From | To | Per day |
|---|---|---|---|
| Left | 89 % | 80 % | about 1.5 % |
| Right | 98 % | 84 % | about 2.4 % |

With ZMK the same keyboard used about 1.5 % per day. Why the right half uses more is not
known yet.

## Tested, and not tested

| What | How |
|---|---|
| A key reaches USB within about 5 ms with a good radio | simulator |
| 1200 key presses with a bad radio: none lost, repeated or stuck | simulator |
| The key that wakes a half is typed; a weak signal loses no keys | simulator; on the real keyboard not checked one by one |
| Power cuts at any moment, and boards that freeze: works again in seconds | simulator |
| 17,988 notes in 30 minutes without a mistake | two real spare boards, an earlier version |
| Typing, mouse, MIDI, pointer grids on iPhone, iPad and Mac | my keyboard, an earlier version |
| Windows and Linux | **simulator only** |
| Encryption checked by somebody outside | **no** |
| Any other keyboard | **no** |

The tests, in any folder of `keyboard/` except `corne/`:

    cargo nextest run

Every test needs its own process, which [nextest](https://nexte.st) gives it. `boardsim`
tests the files in `keyboard/flash/`, so run `flashfiles` first.

### Two spare boards

`keyboard/testpair` flashes and checks a spare XIAO and a spare nice!nano on a Mac,
without anybody touching them again. Before that, write the serial numbers of the boards
of your real keyboard in `testpair/never.txt`, one per line (`cargo run -- list` shows
them): these are never flashed. Then double-tap each spare board and run
`cargo run -- add`; after that `cargo run -- flash` and `cargo run -- check`.

## The folders in `keyboard/`

| Folder | What |
|---|---|
| `radiolink/` | order, acknowledgements, repeats; no hardware |
| `seclink/` | key exchange, sealed frames, the stored secret |
| `airlink/` | both together, for a half and the dongle, with a simulated radio |
| `midi/` | notes, chords, USB packets, the questions a computer can ask |
| `keys/` | keymap, holding, combos, macros, mouse, pointer grids, battery level |
| `corne/` | the firmware programs |
| `flashfiles/` | builds them and writes the `.uf2` files |
| `boardsim/` | virtual boards |
| `rmktests/` | runs RMK's own behaviour tests on this copy |
| `testpair/` | two spare boards on a Mac, and `corne-here` |

What changed and when: [`CHANGES.md`](CHANGES.md).

## Licence

MIT or Apache-2.0, as you prefer, the same as RMK: [`LICENSE-MIT`](LICENSE-MIT),
[`LICENSE-APACHE`](LICENSE-APACHE).
