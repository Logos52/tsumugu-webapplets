# How it is put together

114 applets, 114 Rust crates, 114 `.wasm` files. Each file holds one exercise and everything it needs to run, except the data packs and the fonts, which all applets share.

```
catalog/     the list of applets and the studies behind them
applets/     one crate for each applet
crates/      what the applets share
packs/       words, sentences, stroke data and the other content, as JSON
fonts/       the two fonts, cut down to the characters in use
licenses/    licences and sources of the data and the fonts
docs/        this page, the guide for writing an applet, the pictures of the README
xtask/       the commands: build, look, thumbs, site, packs, strokes, fonts
```

## The crates

Each one uses only the ones above it.

| Crate | Holds | Knows about the browser |
|---|---|---|
| `ts-packs` | the types of the data packs | no |
| `ts-lang` | zhuyin and pinyin, tone changes, the dictionary, comparing answers, the zhuyin keyboard | no |
| `ts-sched` | dates of reviews (FSRS-6), rounds, levels, choice of the next item | no |
| `ts-ink` | matching a drawn stroke with its model, brush outlines, grids, printable pages | no |
| `ts-audio` | pitch of a recording, tone shapes, game sounds, cutting recordings | no |
| `ts-core` | the runtime: what an applet is, the screen as data, the frame around every applet | only in `web/` |
| `ts-kit` | parts that many applets use: tiles, options, a writing square, a round with its score | no |

Everything outside `ts-core/src/web` runs and is tested without a browser.

## How an applet runs

An applet is a value with four functions.

1. `init` reads the packs and the saved state.
2. `view` returns the screen as a tree of nodes. It changes nothing.
3. An event on the screen becomes a message.
4. `update` takes the message and changes the applet. Through `Cx` it asks for anything outside itself: a sound, a timer, a result event, the microphone.

After every message the runtime asks for the new tree, compares it with the old one and changes the page where they differ. In a test the same engine runs with a stand-in for the browser that records what was asked for.

`Cx` also holds the time and the random numbers. A test sets both, so a run can be repeated exactly.

## The page

`register` defines the element `<tsumugu-applet-{slug}>`. `crates/ts-all` registers every finished applet in one program. Its content is in a shadow root, so the styles of the page and of the applet do not touch each other. Configuration comes from the `config` property, from a JSON script inside the element, or from a `tsumugu:config` message when the applet is in a frame.

The only JavaScript is the loader that wasm-bindgen generates. The build stops when a dependency brings its own.

Everything on the screen is ordinary HTML: text, buttons, fields, lists. Screen readers and the keyboard need no second version. A canvas is used only where something is drawn: strokes, brush ink, pitch curves. It carries a text that says what it shows, and it can be drawn on with the arrow keys.

## Why not a game engine or a UI framework

The comparison with macroquad, Bevy, Leptos and Dioxus is not finished. Its numbers will stand here.

## Sound

The applets make no speech while they run, and they do not use the speech of the device. A word is heard only when a pack has a recording of it. The recordings in this repository are MP3 files in `packs/audio/`, made beforehand with the Qwen3-TTS speech model. A `url` that is not a whole address is read from `packs/`. Without a recording there is no play button, and an exercise that needs sound says that it has no recordings. The game sounds are short tones made in `ts-audio`.

Everything a round needs is fetched, decoded and cut to its first audible moment before the round starts: the recordings, the short sounds, the letters and the strokes. Until then the start button stays gray, for at most twelve seconds. A press then only starts a sound that is already in memory. The missed items of a round are made ready while the last screen is up. The code is in `ts-core/src/web/sound.rs` and `ts-audio/src/clip.rs`.

## What is kept, and where

Progress is in the browser's local storage, under keys that start with `tsumugu:{learnerId}:`. An applet's own state is under its slug. Some records belong to all applets: the results of every answer, the status of every word, the dates of reviews, and the cards the learner made. That is how a word missed in one applet comes back in another. When the browser refuses storage, the applet works and forgets everything on closing.

The settings of every applet can save all of this as one JSON file and read it back.

Nothing is sent anywhere. The exceptions are features that cannot work alone, and they say so on the screen: speech recognition is done by the browser's own service, and the conversation partner needs the address of a language model from the page it is embedded in.

## The data

`cargo xtask packs` checks every pack: only Traditional characters, every word in the dictionary, every answer key complete, every reference valid. It stops at the first pack that fails. The types are in `ts-packs`, with a comment on every field.

`cargo xtask strokes` builds the stroke data from AnimCJK and compares the order with the stroke types of CNS11643, the character database of the Taiwanese government. The characters in `xtask/src/more.txt` come from Make Me a Hanzi where AnimCJK has none, in the stroke order that the Ministry of Education shows. To add a character, put it there and run the command: it says when a stroke does not fit. Which strokes belong to which component is in `packs/strokes/parts.json`, in a format that `packs/strokes/README.md` explains. A character that is not in that file counts as one component.

Lessons of textbooks are named by book and lesson number only. No text, word list or audio from a textbook is in this repository.

## Tests

- **Without a browser.** `cargo test` plays every applet through its own interface. Each acceptance criterion has a test. `shared_checks` covers the rules that hold for all applets: the states, the events, reading without colour, saving and loading, missing packs.
- **In a browser.** The tests write down one full round as `play.json`. `cargo xtask look` repeats it in Chrome, reports every difference, and puts a picture of every state on one sheet. A larger check, `cargo xtask check`, is being prepared and is not in the repository yet. It will repeat the round with a mouse, with a finger and with the keyboard alone, offline and after a reload, and measure size and speed.
