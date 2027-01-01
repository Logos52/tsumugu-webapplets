# Writing an applet

An applet is one Rust crate in `applets/`. It compiles to one `.wasm` file. All of it is Rust: the only JavaScript is the loader that `wasm-bindgen` generates.

Read these two first. They are short and use most of what is described here.

- `applets/a008-listen-and-pick`: questions, options, sound.
- `applets/a097-write-from-memory`: drawing, stroke data, a check of every stroke.

## Files

```
applets/a008-listen-and-pick/
  Cargo.toml        copy it from another applet and change the name and description
  src/lib.rs        the applet; split it into modules when it grows past about 600 lines
  tests/applet.rs   the tests
  play.json         written by the tests, replayed by the browser check; commit it
  play-typing.json  the same for a further mode, when there is one
```

The folder is `a` + three digits + `-` + the slug from `catalog/applets.json`. The workspace finds it by itself.

## Commands

```
cargo test -p a008-listen-and-pick          run its tests
cargo clippy -p a008-listen-and-pick --all-targets -- -D warnings
cargo fmt --all
cargo xtask look listen-and-pick            build it, replay play.json in Chrome, and put a picture of every
                                            state on one sheet: target/look/listen-and-pick/play-390x780.png
cargo xtask look listen-and-pick --size=1100x760 --dark
cargo xtask check listen-and-pick           the full browser check: mouse, finger, keyboard, every screen, offline,
                                            reload, embedding, requests, size. It must pass
cargo xtask check listen-and-pick --speed   the same and the speed, which takes about 40 seconds more
cargo xtask build --one-program             every applet in one program, dist/all, the way tsumugu.cc loads them
cargo xtask check --faults                  proves the check itself with faults planted in the smoke applet
cargo xtask thumbs listen-and-pick          the small picture for the README; then run cargo xtask site
```

The browser check needs Chrome, Chromium, Edge or Brave. It writes what it found to `target/check/{slug}.json`. Source files have no comments: `cargo xtask no-comments` refuses them.

## The shape of an applet

```rust
impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta { no, slug, title, how, packs, states, note };
    const CSS: &'static str = "";                       // styles for this applet only
    fn init(cx, saved) -> Result<Self, Fault>           // read packs; restore `saved`
    fn update(&mut self, msg, cx)                       // the only place where state changes
    fn view(&self, vx) -> Node<Msg>                     // describes the screen; changes nothing
    fn state(&self) -> &'static str                     // one of META.states
    fn save(&self) -> Value                             // what to keep for the next visit
    fn animating(&self) -> bool                         // true while `tick` should run each frame
    fn tick(&mut self, cx)
    fn store_changed(&mut self, cx)                     // another applet changed the learner's records
    fn card(&mut self, e: &CardEvent, cx)               // something happened on the dictionary card
}
ts_kit::applet!(App);
```

- `META.slug` and `META.title` are the ones in `catalog/applets.json`; a test compares them. `META.how` is one to three sentences that say what to do. `META.packs` lists the data packs it needs; `lexicon` and `vocab` are always there. `META.states` must hold `idle` and `error`, and `done` when a round can end.
- `cx` (`ts-core/src/app.rs`, `Cx`) is what an applet can ask for: results, sound, recording, camera, timers, focus, files, effects. It also has `now`, `rng`, `store`, `env`, `online` and `still` (the learner asked for less motion).
- `vx` (`Vx`) is what a view can read: `env`, `store`, `now`, `ruby`, `width`, `picked`, `still`, `online`, `notes`.
- `env` (`Env`) holds the learner's words (`env.words`), the dictionary (`env.lex`), the packs (`env.pack::<SentencePack>("sentences")`) and the settings from the host page (`env.option("rounds", 10)`).
- Time is `cx.now`, random choices are `cx.rng`. Do not use other sources, or tests cannot repeat a run.

What there is to use stands in `crates/ts-core/src/node.rs`, `app.rs`, `zh.rs`, `draw.rs`, `store.rs` and in the files of `crates/ts-kit/src`. Read their public functions. The types of the data packs are in `crates/ts-packs/src/lib.rs`.

## Parts to use

Use these before writing your own. They are tested with mouse, finger and keyboard.

| Part | What it does |
|---|---|
| `Run` | a round of items: progress line, marks, `applet:complete` |
| `start(..)`, `end(..)` | first and last screen. `.needs_recordings(vx, there_are)` closes the first screen when nothing can be heard, `.only_missed(msg)` offers a round of only the missed items |
| `screen::scene(strip, body, dock)` | layout of a round |
| `dock(..)`, `check(..)`, `verdict(..)` | the bar at the bottom: a note, a check button, the result with its reason |
| `choice(..)` | a setting with two to four values |
| `options(..)` | pick one of several; number keys work |
| `Tiles` | put tiles in order, from a bank or as a list. The other tiles make room for a dragged one. After a wrong order set `tiles.row` to the right order: the tiles slide there. Keep the learner's order in a field of its own and name it in the result. `row_view(..)` and `bank_view(..)` give the two parts alone, for example to put a full stop at the end of the row. Then put both into a `div().class("board")`: it gives the row the height that it needs in the end, so the bank stays where it is while the learner presses one word after another. `--room` and `--gap` on the board set the margins of both |
| `Sorting` | sort cards into groups, one card at a time. A right card goes straight into its group and the next one comes; a wrong one stays, so the reason can be shown |
| `Gaps` | fill gaps from a shared bank |
| `oneof::..` | rounds in which one of a few answers is right, with the reason |
| `Columns` | join two columns with lines |
| `Typed` | a text field with a zhuyin keyboard |
| `diff::..` | check a typed answer and correct it in its place: the right answer stands in the line, and under it what the learner wrote instead |
| `Speaker`, `Recorder`, `Ears` | play a recording, record the learner, recognise speech. `Play::after_the_answer()` waits until the sound for right or wrong is over |
| `voice::..` | the learner's recording: end it after a pause, know silence, cut off clicks and noise, draw how loud it is |
| `tone::..` | tones as pictures: `shape(..)` is small, `chart(..)` has five lines and shows the learner's tones and the dictionary's beside the spoken ones. `others(..)` and `others_in_one_place(..)` give wrong tones, never one that people use and never one that sounds like the word. `is_wrong(..)` judges a reading, `sounds_right(..)` judges by ear: 牛奶 with two third tones is a wrong reading that sounds right. `has_one_reading(..)` is true when no other tone is in use for the word and none changes in speech. Words such as 學生, whose last syllable is said with its full tone or lightly, have two readings |
| `Glyphs`, `Pad`, `Player`, `Quiz` | stroke data, drawing, showing the strokes, checking them. `Player::bar(..)` has play, steps and a slider through the strokes. `glyphs.practice(..)` gives the characters that can be written now. Without a connection these are only the loaded ones, so ask it again for each round, and return `Glyphs::why_none(..)` when it is empty |
| `texts::..`, `paste::..` | passages, stories from the host page and texts that the learner pastes: their words, where a word stands, how many words are known, recordings with the number of their line |
| `record::..` | pages that show results over time: a day, a list by day, the citation of a lesson, an example with a way out, a panel to try results |
| `pick::..` | words for a round (words that went badly come first), wrong answers that are easy to mix up |
| `review::..` | dates of the next review, shared by all applets |
| `order::why(..)`, `order::nearest(..)` | why an order of words is wrong, with time, place and manner before the verb first; the reason holds in every order that the sentence accepts, and there is none when nothing holds in all of them. The accepted order that is nearest to the one the learner laid |
| `zh::line`, `zh::cells`, `zh::pair`, `zh::word` | Chinese with zhuyin, pinyin or neither; words of a line open the dictionary card |
| `zh::line(..).closed()` | a whole sentence, its characters closed up and its pinyin in one line under it; with Zhuyin the sound stays beside each character |
| `zh::mixed(text)` | English text with Chinese in it |
| `ts_kit::title(slug)`, `ts_kit::time::day_label(..)` | the title of another applet, a day such as "17 Dec" |

Attributes the runtime understands, for parts of your own:

| Attribute | Effect |
|---|---|
| `.key(..)` on children and `data-flip` on their parent | children slide to their new place when the order changes |
| `data-fly` on a common parent | a tile that moves to another list or place inside it flies there. A tile that can no longer be dragged needs `data-tile` with the same payload |
| `.drag(payload)`, `.zone(id, f)`, `data-ordered` on a zone | dragging with mouse, finger and keyboard; in a `data-ordered` zone the tiles open a place where the dragged one will land |
| `data-spot="x,y"` on a canvas | where the choice lies that the arrow keys have marked, for a canvas on which a tap picks something. The browser check presses the arrow keys until this is the place of the tap, then Enter |
| `data-cell="40"` with `data-pen="x,y"` | for a grid on which a slide marks several fields: the width of a field and the middle of the one that the arrow keys are on, both in units of the `viewBox`. The browser check goes there with the arrow keys and presses Enter on the first and the last field |
| `.hotkey(key)` | this key presses the control from anywhere in the applet |
| `.focus_here()` | takes the focus when the focused control disappears |
| `data-told` on the part that explains a result | after the check the page scrolls to it when too little of it can be seen. Without it, the bar with the result is brought into view |
| `data-typing` around a field (`Look::boxed()` has it) | when a phone's keyboard opens, the page scrolls so that the field stands right above it and as much as possible of what is over the field can be seen |
| `data-roving` | one stop for the Tab key; the arrow keys move between the controls inside |
| `data-layer` | while it is on the screen, only hotkeys inside it work |
| class `noprint` | left out when the page is printed |

## Rules for every applet

**Text**
1. The interface is English. Chinese stands with its English meaning beside it. The one exception is a task that asks for the meaning: then the meaning comes with the result.
2. Use the words of the specification and say things plainly. Labels say what happens: "Check", "Next", "Play the word". No jokes, no praise beyond "Right", no exclamation marks, no capitals for whole words, no emoji.
3. Chinese characters are Traditional, as written in Taiwan. Chinese comes from the data packs. Do not write new Chinese sentences in code.
4. A lesson is named only with `Vx::citation(lesson)`.
5. Say what the learner sees or does, not how the program works.

**Results**
1. Every scored action sends exactly one `cx.result(..)`. Give it the item, right or wrong, the kind of mistake, the time, `.word(..)` and `.skill(..)`. `Skill` says what the action showed; other applets read it (the mastery ladder, the error notebook, the maps).
2. The end of a round sends `cx.complete(..)` once. `Run::next` does it.
3. After an answer the learner sees what was right and why.

4. `.word(w)` takes the word the action was about, in characters. When a character is written by hand, it takes that one character, and `.with("in", word)` the word around it. `.skill(..)`: `Recognise` picked it among several, `Recall` gave it from memory, `Produce` used it in a sentence, `Tone`, `Listen`, `Trace`, `Copy`, `Write` (from memory), `Component`, `Grammar`, `Read`, `Speak`, `Type`, `Plan`.
5. `.with(..)` adds details. Use these names: `sentence` (its id), `pattern` (its id), `chosen`, `expected`, `replays`, `mode`.
6. `Mark::Half` is for the learner's eyes: right, but with help or after a mistake that the learner corrected. The result then says `right(true)` with the number of `.hints(n)`. When the answer was shown, or was only nearly right, the result says `right(false)` with the kind of mistake.
7. Dates of reviews go through `review::rate`, so a word that was reviewed in one applet is not asked again in the next.

**Controls**
1. Everything works with a mouse, with a finger and with the keyboard alone. A control is a `btn`, `button`, `field` or a part from the kit. A canvas needs an `.aria(..)` text, and everything that can be done on it must also be possible from the keyboard or with a control beside it.
2. Enter presses the main button: give it `.hotkey("Enter")` and `.focus_here()`. Options use the number keys. The space bar plays the recording, when there is one.
3. Controls are at least 44 px high and wide. Only a word inside a sentence may be narrower, at least 24 px, so that Chinese text keeps its natural spacing. The layout works at 320 px width without scrolling sideways, and at 1100 px.
4. Colour never carries a result alone. Add a word or a mark.
5. Anything that moves by itself stops when `still` is true, except stroke playback.

**Sound**
1. No speech is made while an applet runs: never make speech in the program, and never use the speech of the device or the browser. Every voice is a recording made with a speech model before it was published, not a recording of a person, so never write that a person speaks or that a word was "recorded by a person". A test fails when a source file names that interface.
2. `env.say(voice, &thing)` gives the recording of a word, a sentence, a line of a text or a word of `sounds.json`, or nothing. `Voice::turn(n)` picks the voice: let it change from question to question and stay the same inside one question. `Voice::for_tones(n)` leaves out the voices whose tones are not checked yet; use it where the learner listens for a tone, and `Voice::for_tones(0).fits(&audio)` where an applet goes through the recordings itself. `env.clip_word(w)` is the first voice.
3. Without a connection `env.say` gives only what is already loaded. So load ahead: pick the items of the next round while the first and the last screen show, and give all their clips to `cx.preload(..)`, again after a change of mode and in `init` for a saved round. The shared tests and every recorded play fail when a clip plays that was not loaded ahead.
4. `Speaker::button(name, Option<Msg>)` shows no button when there is no recording. An exercise must make sense without it. When the question is the sound itself, return `screen::out_of_reach(vx, strip, Msg::LeaveOut)` in its place while `env.say` gives nothing, and record `Mark::Skip` for that message. In a test, `h.sounds_load(false)` stops the recordings from loading.
5. An exercise that cannot do without sound says so on its first screen, with `start(..).needs_recordings(vx, there_are)`. Its tests use `host::recorded(n)`, `host::unrecorded()` and `shared_checks_with(..)`.

**State**
1. `save` keeps everything that is needed to go on after a reload: the round, the item on the screen with its options, what was typed. `init` restores it. Check saved data against the packs, because they may have changed. The engine keeps one round for each lesson: when a page opens the applet with other words, the open round moves to a list beside it (`<slug>-rounds`) and comes back with its lesson. `known` and `speed` belong to the learner, so the newest ones win over those of a round that waited.
2. Do not keep timers or sounds. After a reload the learner presses play again.
3. When something is missing, say what and what to do. Return `Err(Fault::pack(..))` from `init` when the applet cannot work without it.

**Network**
1. After the first load an applet works offline, sound included, also for a second round. Files come only from `packs/`.
2. `cx.post` goes only to an address from the host page's settings. Without one, the feature shows that it is not available.

## The grammar check

`ts-grammar` looks for common mistakes in what a learner writes, with rules only. All it knows is in `packs/checker.json`; change that file by hand, not the code. An exercise with free writing uses `hints::checker(env)` and `Hints` from `ts-kit`, and names the pack `checker` in `META.packs`. “Describe the picture” shows how. `Hints::holds` goes into the exercise’s `holds`: it also ignores a second press in the half second after the hints have moved, because “It’s fine” can come up right under the finger that pressed Check.

It gives hints, never a grade. It finds fewer than half of the mistakes, so the page never calls a text right, and the learner can always answer “It’s fine”. A hint on a right sentence is worse than a missed mistake.

In the pack:

- `words`: every word with a cost; the cheapest way to cut a sentence wins. `n:` and so on give the kind.
- `classes`: names for groups of words. `of` puts a class into others.
- `measures`: the nouns and the measure words that go with them. A `!` at the end means no other one will do.
- `parts`: patterns with a name, used as `@name`.
- `rules`: `find` is what is wrong, `not` is where it's fine after all, `why` is the hint. The first rule that fits a place wins, so the order counts.

In a pattern, words and classes stand with spaces between them:

| Written | Fits |
|---|---|
| `在`, `n`, `n\|v-有`, `~n` | this word, this class, a noun or a verb but not 有, anything but a noun |
| `_`, `.` | any word, any word or mark |
| `?`, `*`, `+` at the end | none or one, any number, one or more |
| `( a b / c )` | `a b` or `c` |
| `[ … ]` | the piece that gets underlined |
| `=1` at the end, `\1` | keep it, the same word again. In `why`, `{1}` is what was kept, `{1:first}` its first character, `{1:rest}` the others |
| `^`, `^^`, `$` | the start of a clause, the same or after a word like 因為, the end of a clause |
| `^s`, `$s` | the start and the end of a sentence |
| `<a`, `<!a`, `>a`, `>!a`, `>( … )` | a stands before or after, or doesn't |

A word the pack doesn't know, such as a name, silences the rules around it.

Every rule needs a mistake in `crates/ts-grammar/tests/marked.txt`, with the rule and the piece after it. `unmarked.txt` holds right sentences, which must stay without a hint: add the right version of every new mistake. `cargo test -p ts-grammar` checks both, and this shows what the check says about your own sentences:

```
echo 我昨天見面他。 | cargo run -q -p ts-grammar --example marks -- packs/checker.json
```

## How it should feel

The learner should want to play another round. That comes from fast, physical answers to every touch, from seeing the goal, and from one thing that only this applet does.

- Every press answers in the next frame: something moves, or a sound plays. `Run::judge` already gives a right and a wrong answer their sound and movement. Use `cx.sfx`, `cx.fx` and `cx.buzz` for moments of your own.
- Find the movement that belongs to this exercise and build it well: the tiles that join to a word, the reels that stop one after another, the curve that is drawn while the sound plays. One such movement is enough. Keep it under 400 ms when the learner has to wait for it.
- A round is short: 5 to 12 items, about two minutes. The line at the top shows how far it is.
- Harder items come after easier ones. Words that went badly come back.
- The last screen shows the mark, what went well, and what to look at again. Enter starts the next round.

## How it should look

The look is the standard design of Tsumugu, the same as on tsumugu.cc, so that an applet and the page around it look like one thing. White paper with thin gray lines, or charcoal. Geist for English, Noto Sans TC for Chinese. One black button on a screen. Blue is for links and for where the learner is, green for right and finished. There is no red: a wrong answer turns gray, and the right one green beside it. The colors and sizes at the top of `crates/ts-core/src/style.css` are the site's own (`tsumugu.css`), so change them there first.

- An answer shows itself at once. Nothing fades, slides or bounces before the learner sees it, and nothing waits for a sound. `cargo xtask check <applet> --speed` measures it.
- Progress is "3 of 10" and a thin line. No points, streaks, percentages, stamps or clocks. The last screen says what to look at again.
- Icons come from Lucide, through `icon("name")`. A Chinese character is never an icon.

- Use the classes of `crates/ts-core/src/style.css` before adding your own. Add `const CSS` for what only this applet has. Use the variables (`--fg`, `--muted`, `--paper`, `--bg`, `--line`, `--grid`, `--accent`, `--ok`, `--bad`, `--warn`, `--hush`, `--role-…`), never fixed colors, so that light, dark and host themes work.
- Sizes that depend on the width of the applet use `@container applet (max-width: 430px)`, not `@media`.
- One thing on the screen is the largest: the word, the picture, the square to write in. Everything else is quieter.
- No boxes in boxes, no shadows as decoration, no color washes, no labels in capitals, no dots or arrows as decoration between words.

## What goes wrong easily

- Code with a type parameter is compiled once for every applet that uses it. The engine isn't: the web runtime runs `Engine<Erased>`, one copy for all (`crates/ts-core/src/erased.rs`). A pack is read by the one function its type has (`Pack` in `ts-packs`), and saved state that many applets keep goes through `kept!` in `ts-kit`. A new pack type needs a line in `crates/ts-packs/src/read.rs`.
- To sort, use `sort_by_cached_key`: it is compiled once for a kind of key, `sort_by_key` once for every place that calls it.
- A CSS grid around the whole exercise is measured again whenever one part of it changes, with everything inside. Put big parts under each other with `display: flex`.
- `cx.env` is shared. Write `let env = cx.env.clone();` before you use a word of it together with `cx`.
- `save` must give the same value after a reload. Clear what belongs to the last item when the round ends.
- A view that depends on time needs `animating` to be true, or it is not drawn again.
- Random choices belong in `update`. A `view` is called many times.
- Two elements with the same id break focus and effects. Ids inside a list carry the index.
- A sentence inside a button must not open the dictionary card: use `zh::line(..).plain()` there.
- In a sentence 一, 不 and 個 are written the way they are said (yí ge rén). `zh::line` does that, and `zh::in_line` gives the sounds where you draw the words yourself. A word that is still missing must not show in its neighbor's tone: pass only the words on screen, and `.within(..)` the whole sentence once the answer is there.
- A word of the learner's own list may be missing from a pack. Look it up and handle `None`; do not `unwrap`.
- Text that the learner has to recall must not be in the page before the answer, not even for screen readers. The same goes for ids, drag payloads and hotkeys: number the things on the screen by their place, not by their answer.
- A button that takes the place of another one is the same element for the browser and keeps its focus. Give both a `.key(..)`. The main button of `check(..)` and `verdict(..)` has the key `go`.
- A part with `data-fly` needs a `.key(..)` for each item, or the tiles of the next item fly in from the places of the last one.
- An example in a hint can be the answer. "ma3, mǎ or ㄇㄚˇ" gives it away when the word is read mǎ.
- A test with a word list of its own can hide that the real packs lack something. Each criterion that depends on the data needs one test with the real packs.

## Tests

`tests/applet.rs` drives the real applet without a browser (`crates/ts-core/src/host.rs`):

```rust
#[test]
fn shared() {
    shared_checks::<App>(play);      // the rules above that a program can check
}
```

`shared_checks` also presses, types, drags, draws and waits at random, with the built-in list, one word, five words, long meanings, no recordings and no connection. After every step the screen must be sound, something must be there to go on with, and a round must send `applet:complete` once. When a walk stops, it prints its last steps.

`play` is a function that plays a whole round as a learner would. Let it use every control at least once, answer some items wrong, and end on the last screen. The browser check repeats it with a real mouse, a finger and the keyboard, and draws every second stroke with a pen. If the applet has several modes, write a test of its own for each further mode and end it with `h.keep("play-typing")`. The check then plays that file too, with every hand and in light and dark.

Then write one test for each acceptance criterion of the specification, named after what it says. Test what the learner sees (`h.text()`, `h.controls()`, `h.state()`, `h.last()`), and go through all items of a pack when the criterion speaks about every item.

Then look at it: build it, open it at 390 px and at 1100 px in light and dark, and read every screen as a learner who sees it for the first time.
