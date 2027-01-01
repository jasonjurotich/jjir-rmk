# Where this comes from

**jjir-rmk is based on [RMK](https://github.com/rmk-rs/rmk)**, the Rust keyboard
firmware by Haobo Gu and its contributors, licensed MIT or Apache-2.0. It is not
the official RMK, and nobody of the RMK project is responsible for it. For a normal
keyboard use the original: it has documentation, many chips, Bluetooth and editors
for the keymap.

| Folder | What |
|---|---|
| `rmk/`, `rmk-config/`, `rmk-macro/`, `rmk-types/` | RMK, commit [`1b9a554eb`](https://github.com/rmk-rs/rmk/commit/1b9a554eb) (2027-01-01), with the changes below |
| `pest_stack_guard/` | [pest_stack_guard](https://github.com/pest-parser/pest_stack_guard) 1.0.1 by Tomas Tauber, MIT or Apache-2.0, rewritten in pure Rust |
| `keyboard/` | written for this project |

Not copied from RMK: its documentation, examples, `rynk` and its build scripts.

## What we changed in RMK

Every change in the code has a comment beginning with `jjir`, except the three
functions of number 4.

1. `rmk/src/keyboard.rs`: a layer toggle acts when the key goes down, as in ZMK.
   RMK does it when the key comes up.
2. `rmk/src/lib.rs`: `RawMutex` is the critical-section one on every chip. RMK's
   thread-mode mutex panics in an interrupt executor, where this firmware runs.
3. `rmk/src/matrix.rs`: 2 us instead of 5 us for the matrix to settle, on chips
   with a slow clock for time. Only tried on the nRF52840.
4. `rmk/src/keymap/mod.rs`: `activate_layer`, `deactivate_layer` and
   `set_action_at` are public, for the pointer grid.
5. `rmk/Cargo.toml`, `rmk-config/Cargo.toml`: `paste`, no longer maintained
   (RUSTSEC-2024-0436), is replaced by its successor `pastey`.

Used through Cargo: [Embassy](https://embassy.dev), the
[RustCrypto](https://github.com/RustCrypto) libraries, and the others in the
`Cargo.lock` files. The keymap, the MIDI part and the first version of the encrypted
link come from my own [zmk-pq-split](https://github.com/jasonjurotich/zmk-pq-split),
for [ZMK](https://zmk.dev).
