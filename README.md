# Tsumugu web applets

[![Test and publish](https://github.com/Logos52/tsumugu-webapplets/actions/workflows/publish.yml/badge.svg)](https://github.com/Logos52/tsumugu-webapplets/actions/workflows/publish.yml)

Short browser exercises for learning Traditional Chinese as it is used in Taiwan: vocabulary, reading, listening, grammar and handwriting. Each applet is a small Rust program compiled to WebAssembly, with 114 applets planned in the catalogue.

- **[Open the applets](https://logos52.github.io/tsumugu-webapplets/)**
- [Why these exercises](https://logos52.github.io/tsumugu-webapplets/why.html): the reason for each one, with sources
- [The list of all 114 applets](#all-applets)

## At a glance

<!-- glance: written by cargo xtask site -->

**2 of the 114 applets can be used now.** 112 are not finished. Each one gets its picture here when it is finished. Press a picture to open the applet.

<table>
<tr>
<td align="center" valign="top"><a href="https://logos52.github.io/tsumugu-webapplets/listen-and-pick/"><img src="docs/thumbs/listen-and-pick.webp" width="96" alt="Picture of the applet Listen and pick"></a><br><sub>Listen and pick</sub></td>
<td align="center" valign="top"><a href="https://logos52.github.io/tsumugu-webapplets/write-from-memory/"><img src="docs/thumbs/write-from-memory.webp" width="96" alt="Picture of the applet Write from memory"></a><br><sub>Write from memory</sub></td>
</tr>
</table>

<!-- /glance -->

As of December 2026, 2 of the 114 applets are live and ready to use on `main`, #8 Listen and pick and #97 Write from memory. Recordings in six cast voices landed on December 20, 2026 and made Listen and pick usable. More applets are in progress in local work branches before review and rebase onto `main`.

## How this fits in Tsumugu

Tsumugu is a set of tools and sites for learning Traditional Chinese as used in Taiwan, with Simplified characters kept hidden when stored.

| Project | Visibility | Role |
|---|---|---|
| [tsumugu-webapplets](https://github.com/Logos52/tsumugu-webapplets) (this repo) | Public | Browser practice applets in Rust and WebAssembly, live at [logos52.github.io/tsumugu-webapplets](https://logos52.github.io/tsumugu-webapplets/) |
| [tsumugu-wiki](https://github.com/Logos52/tsumugu-wiki) | Public | Parked Quartz v4 site holding older Traditional Chinese reading bundles, pedagogy pages and vocabulary clips |
| Tsumugu Encoding Dictionary | Private repo, live at [tsumugu-ed.com](https://tsumugu-ed.com) | Character, word and grammar reference dictionary |
| Tsumugu Core | Private repo, live at [tsumugu.cc](https://tsumugu.cc) | Graded Traditional Chinese reading site with English and Vietnamese rails |
| Cast voice generation, Story Board, macOS reader | Private repos | Offline cast voice rendering, local story planning tool and planned macOS reader |

## What the applets do

- They use Traditional characters, with zhuyin, pinyin or neither.
- They teach the stroke order of Taiwan.
- They answer every action at once. A wrong answer gets a reason, for example a different tone or a stroke in the wrong place.
- Words that went badly come back, in the same applet and in others.
- They work with a mouse, with a finger and with the keyboard alone, in light and in dark.
- They are free and need no account. Progress stays in the browser, and you can save it as a file.
- Once an applet is open, it works without a connection.
- They make no speech while they run. Every voice is a recording made beforehand, and a word is heard only when a recording exists for it.

## Run it on your computer

You need four tools.

| Tool | How to get it |
|---|---|
| Rust | [rustup.rs](https://rustup.rs). The version and the WebAssembly target in `rust-toolchain.toml` are installed at the first build. |
| wasm-pack 0.15.2 | `cargo install wasm-pack --version 0.15.2` |
| wasm-bindgen 0.2.130 | `cargo install wasm-bindgen-cli --version 0.2.130` |
| binaryen 134 | `brew install binaryen`, or a [release](https://github.com/WebAssembly/binaryen/releases) |

```bash
git clone https://github.com/Logos52/tsumugu-webapplets
cd tsumugu-webapplets
cargo xtask build
cargo xtask site
python3 -m http.server 8000 --directory dist
```

Then open `http://localhost:8000`.

| Command | What it does |
|---|---|
| `cargo test --workspace` | runs the tests |
| `cargo xtask build [applet ...]` | builds all applets, or the ones you name, into `dist/` |
| `cargo xtask site` | writes the gallery, and the pictures and lists of this page |
| `cargo xtask look <applet>` | plays an applet in Chrome and puts a picture of every screen on one sheet |
| `cargo xtask thumbs [applet ...]` | takes the small pictures of this page |
| `cargo xtask packs` | checks the words, the sentences and all other data |
| `cargo xtask strokes` | builds the stroke data from its sources |
| `cargo xtask fonts <folder>` | cuts the fonts down to the characters in use |

## Put an applet on your own page

```html
<script type="module" src="https://logos52.github.io/tsumugu-webapplets/write-from-memory/write-from-memory.js"></script>

<tsumugu-applet-write-from-memory>
  <script type="application/json">
    { "ruby": "zhuyin", "learnerId": "mei" }
  </script>
</tsumugu-applet-write-from-memory>
```

Each applet is a custom element with its own styles. A frame works too: `<iframe src="https://logos52.github.io/tsumugu-webapplets/write-from-memory/">`.

### Settings

Settings are JSON. All of them are optional.

| Field | Meaning |
|---|---|
| `vocab` | Your own word list, see below. Without it the applet uses the list in `packs/vocab.json`. |
| `packs` | Data packs of your own: a name with an address or with the data itself. |
| `learnerId` | Keeps the progress of several learners apart. |
| `ruby` | `"zhuyin"`, `"pinyin"` or `"none"` |
| `theme` | `"light"`, `"dark"` or `"auto"` |
| `bare` | `true` leaves out the title, the help button and the settings, for a page that has its own. |
| `options` | Settings of one applet, such as the number of items. |

While it runs, an applet takes a new reading or look without starting again: `applet.dispatchEvent(new CustomEvent("tsumugu:look", { detail: { ruby: "zhuyin", theme: "dark" } }))`. The event `tsumugu:help` opens its help. An applet with the attribute `page-keys` also hears its number keys, letters and Enter when a button of the page or nothing is in focus, but not while the student types or a dialog is open.

A page that offers several applets loads all of them as one program, `all/all.js`. It is about 690 KB, less than two single applets, and moving from one to the next needs no further program.

A word list looks like this. `audio` is optional and holds recordings of the word.

```json
{ "version": 1, "source": "student", "items": [
  { "id": "1", "hanzi": "圖書館", "zhuyin": "ㄊㄨˊ ㄕㄨ ㄍㄨㄢˇ", "pinyin": "tú shū guǎn", "gloss": "library",
    "audio": [{ "speaker": "Mei", "url": "https://example.com/library.mp3" }] } ] }
```

A `url` is a whole address, or the name of a file in the `packs/` folder of this site, such as `audio/shenwen/word-baba.mp3`. Sentences, lines of a text, grammar sentences and the words in `sounds.json` can carry `audio` in the same shape.

### Events

The element sends these events. In a frame the same data goes to the parent page with `postMessage`.

| Event | When | Detail |
|---|---|---|
| `applet:ready` | it can be used | |
| `applet:result` | after every answer | the item, right or wrong, the kind of mistake, hints, time |
| `applet:complete` | the round is over | the totals |
| `applet:error` | something is missing | a code and a message |

### Colours and fonts

An applet follows these custom properties of your page: `--ts-bg`, `--ts-fg`, `--ts-accent`, `--ts-ok`, `--ts-bad`, `--ts-font-ui`, `--ts-font-zh` and `--ts-radius`.

## How the code is organised

```text
applets/     one crate for each applet
crates/      what the applets share
packs/       words, sentences, stroke data and the other content, as JSON
catalog/     the list of applets and the studies behind them
fonts/       the two fonts, cut down to the characters in use
docs/        how it works, how to write an applet, the pictures of this page
licenses/    licences and sources of the data and the fonts
xtask/       the commands above
```

| Crate | What is in it |
|---|---|
| `ts-packs` | the types of the data packs |
| `ts-lang` | zhuyin and pinyin, tone changes, the dictionary, comparing answers |
| `ts-sched` | dates of reviews, rounds, levels, choice of the next item |
| `ts-ink` | comparing a drawn stroke with its model, brush outlines, grids, printable pages |
| `ts-audio` | the pitch of a recording, tone shapes, game sounds |
| `ts-core` | the runtime: the screen as data, events, storage, and the frame around every applet |
| `ts-kit` | parts for many applets: options, tiles, a writing square, a round with its score |

An applet is a value with a few functions. `init` reads the data and the saved state. `view` describes the screen. `update` takes what the learner did and changes the applet. The runtime compares the old and the new screen and changes the page where they differ. The applets contain no hand-written JavaScript. The only JavaScript is the loader that wasm-bindgen generates.

- [How it is put together](docs/ARCHITECTURE.md)
- [How to write an applet](docs/BUILDING.md)

## Add an applet

1. Choose one that is not finished in [the list](#all-applets). Its row in [catalog/applets.json](catalog/applets.json) gives the name and the purpose.
2. Copy `applets/a097-write-from-memory` and change it. [docs/BUILDING.md](docs/BUILDING.md) explains the rules and the shared parts.
3. Write a test for everything the exercise promises. `shared_checks` tests what holds for all applets.
4. Run `cargo xtask look <applet>` and look at every screen.
5. Run `cargo xtask thumbs <applet>` and `cargo xtask site`. They add the picture and the state to this page.

## Tests

`cargo test --workspace` plays every applet through its own interface, without a browser. The test also writes the steps of one whole round to `play.json`. `cargo xtask look` repeats these steps in Chrome and reports every difference. On every push GitHub checks the format, the data and the code, runs the tests, builds all applets and publishes the site.

## The words of Book 1

Some exercises can use the words of one lesson of Book 1. That list, `packs/book1.json`, is not in this repository, because its lessons follow a textbook. Everything builds without it, and the exercises then use the everyday words. The tests of the exercises that use it fail without it.

The same file can name painted pictures for a lesson (`pictures`), one file each in `packs/painted/`, which isn't here either. “Pick the picture” uses them on the page of a lesson that has at least four, and the line drawings of `packs/pictures.json` everywhere else.

## Sound

The recordings in this repository were made with the Qwen3-TTS speech model on a computer, before they were published. They are not recordings of people. There are six voices, named 沈文, 金多恩, 白龍, 星野, 阿迪 and 阮草. The files are MP3 files in `packs/audio/`.

The 333 recordings in `packs/audio/reader/` were made with Kokoro, another speech model, and checked by speech recognition only.

- 沈文 says every word: the 326 words of the word list and the 45 words of `sounds.json` that are not in it. The other five voices say the 312 words of the list that have one or two syllables, and the 10 words with 一 or 不.
- 97 of the 191 sentences, all 43 lines of the texts and 16 sentences about grammar have one recording each, in one of the six voices. "Put it in order" plays the sentences. No applet plays the texts or the grammar sentences yet.

The applets make no speech while they run, and they do not use the speech of your device. A play button appears only when there is a recording. An exercise that cannot do without sound says on its first screen that recordings are missing. The short sounds for a right or a wrong answer are tones, not speech.

## Privacy

Progress is kept in the local storage of your browser and is sent nowhere. There are no accounts, no cookies and no statistics. GitHub hosts the pages and sees the address of every visitor, as any web server does.

## Licences

The code and the texts are under the [Apache License 2.0](LICENSE). The stroke data comes from AnimCJK and Make Me a Hanzi and is under the Arphic Public License. The list of which strokes make which component comes from the dictionaries of the same two projects and is under the GNU Lesser General Public License. The words of the grammar check come from jieba and are under the MIT License. The fonts are under the SIL Open Font License. The folder [licenses/](licenses) lists every source.

## All applets

The same list as data: [catalog/applets.json](catalog/applets.json).

<!-- applets: written by cargo xtask site -->

### Vocabulary

| No. | Applet | What you do | State |
|---|---|---|---|
| 1 | Spaced recall card | Remember a word before you turn the card. A schedule picks the next day to see it. | not finished |
| 2 | Type it from memory | Type the reading or the meaning of a word and see which part was different. | not finished |
| 3 | Successive relearning | Missed words come back in the same session until you know them, then again on later days. | not finished |
| 4 | Pre-test, then reveal | Guess the meaning of new words before you are told. | not finished |
| 5 | Confidence-rated recall | Answer, say how sure you are, and see over time how well the two agree. | not finished |
| 6 | Mastery ladder | See how far each of your words has come, from seen to used in a sentence. | not finished |
| 7 | Four-way match board | Match characters, readings, sounds and meanings on one board. | not finished |
| 8 | [Listen and pick](https://logos52.github.io/tsumugu-webapplets/listen-and-pick/) | Hear a word and pick it from four that are easy to mix up. | ready |
| 9 | Picture-word card | Learn words for things you can see with a drawing and the sound. | not finished |
| 10 | Keyword mnemonic builder | Write a sound-alike word and a picture idea that help you remember a word. | not finished |
| 11 | Snap an object | Take a photo of a thing and get its Chinese name, measure word and sound. | not finished |
| 12 | Which tone? | Hear a syllable in changing voices and say which tone it has. | not finished |
| 13 | Which two tones? | Hear a word of two syllables and say which two tones it has. | not finished |
| 14 | Pitch-contour mirror | Record a word and see the line of your voice over the line of the model. | not finished |
| 15 | Minimal-pair listen | Two words differ in one sound or tone. Say which one you heard. | not finished |
| 16 | Zhuyin and pinyin keyboard trainer | Type words in zhuyin or pinyin and watch your speed and accuracy. | not finished |
| 17 | Shadow a word | Repeat a word right after you hear it, then compare your recording. | not finished |
| 18 | Fill the gap | Find the word that is missing from a sentence. | not finished |
| 19 | Tap-to-gloss reader | Read a story, tap words for their meaning and mark the ones you know. | not finished |
| 20 | Collocation builder | Put verbs with the nouns they go with. Wrong pairs tell you why. | not finished |
| 21 | One word, many sentences | Read one word in several sentences and pick what it means in each. | not finished |
| 22 | Sentence-mining capture | Turn a sentence you met while reading or listening into a card. | not finished |
| 23 | Measure-word picker | Pick the measure word for a thing. | not finished |
| 24 | Classifier sort by shape | Sort things by the measure word that fits their shape. | not finished |
| 25 | Speed round | Sixty seconds of words. The score counts how many were right. | not finished |
| 26 | Boss review | One mixed round of everything that is due, played as a level. | not finished |
| 27 | Word search and anagram | Find words in a grid, or put the characters of a word in order. | not finished |

### Exercises

| No. | Applet | What you do | State |
|---|---|---|---|
| 28 | Sentence dictation | Write down a sentence you hear and see each character checked. | not finished |
| 29 | Dictogloss | Hear a short text twice, take notes, write it again and compare. | not finished |
| 30 | Slow-down and loop player | Repeat one line as often as you like, at the speed you like. | not finished |
| 31 | Listen and sequence | Hear a story and put its events in order. | not finished |
| 32 | True or false on audio | Hear a short text and judge statements about it. | not finished |
| 33 | Graded mini-story | Read a short story at your level and answer questions about it. | not finished |
| 34 | Mark the words | Mark every word of one kind in a text. | not finished |
| 35 | Sentence-ordering paragraph | Put the sentences of a paragraph back in order. | not finished |
| 36 | Coverage meter | See how many words of a text you already know before you read it. | not finished |
| 37 | Read-aloud check | Read a sentence aloud and see which characters were recognised. | not finished |
| 38 | Picture description | Describe a picture with the words you are given, then see a model answer. | not finished |
| 39 | Role-play dialogue | Choose what to say in a scene. The other person answers what you chose. | not finished |
| 40 | Conversation partner | Talk with a partner who asks questions and says your sentences back correctly. | not finished |
| 41 | Word-bank sentence build | Build a Chinese sentence from tiles to match an English one. | not finished |
| 42 | Free translation with checklist | Translate a sentence freely, then mark your answer beside a model. | not finished |
| 43 | Back-translation loop | Translate into English today and back into Chinese later, then compare. | not finished |
| 44 | Substitution drill | Put a new word into a model sentence. | not finished |
| 45 | Expansion drill | Make a sentence longer by one part at a time. | not finished |
| 46 | Question-answer drill | Answer a short question with the word you are given. | not finished |
| 47 | Fill in the blank | Fill the blanks of a text from one shared list of words. | not finished |
| 48 | Match the pairs | Press a word and the meaning or the sound that belongs to it. | not finished |
| 49 | Sentence slot machine | Spin the parts of a sentence, judge the result and repair it. | not finished |
| 50 | Open card sort | Sort cards into groups and write down your rule. | not finished |
| 51 | Explorable explainer | Switch one part of a sentence and watch what changes in its meaning. | not finished |
| 52 | Skill check with hint ladder | Solve a task with up to three hints. Each hint costs some credit. | not finished |
| 53 | Unit mastery map | See which skills of a lesson you have tried, know well or have mastered. | not finished |
| 54 | Adaptive difficulty selector | Each task is chosen so that you get about four of five right. | not finished |
| 55 | Study-session planner | Set a goal, study, then note what you know and what needs another look. | not finished |
| 56 | Error notebook | Every mistake is kept by its kind and comes back for review. | not finished |

### Grammar

| No. | Applet | What you do | State |
|---|---|---|---|
| 57 | Spot the pattern | Look at example sentences and find the rule before you are told. | not finished |
| 58 | Input-processing choice | Use the grammar of a sentence to tell who did what. | not finished |
| 59 | Pattern card with slots | See a sentence pattern as coloured slots with examples. | not finished |
| 60 | Put it in order | Put the words of a sentence in order. | not finished |
| 61 | Insert the particle | Put 了, 過, 著, 的, 地 or 得 where the sentence needs it. | not finished |
| 62 | Complement builder | Build verbs with a result, a direction or a possibility. | not finished |
| 63 | Transformation drill | Change a statement into a question, a negative, a 把 or a 被 sentence. | not finished |
| 64 | Combine the sentences | Make one sentence of two with a pair of connecting words. | not finished |
| 65 | Aspect timeline | Place an event on a line of time and pick the marker that fits. | not finished |
| 66 | Minimal-pair grammar judge | Explain the difference between two sentences that look almost the same. | not finished |
| 67 | Interleaved pattern quiz | First pick the pattern that fits, then use it. | not finished |
| 68 | Grammaticality judgment | Say whether a sentence is right, and repair it when it is not. | not finished |
| 69 | Find and fix | Find the mistakes in a short text and correct them. | not finished |
| 70 | Recast feedback | Write a few sentences and see them again in natural Chinese. | not finished |
| 71 | Worked example, then faded practice | Follow a solved example, fill in some steps, then solve one alone. | not finished |
| 72 | Annotated sentence X-ray | Press a word to see which part it plays in the sentence. | not finished |
| 73 | Word-order rail | Drop words into lanes for subject, time, place, manner, verb and object. | not finished |
| 74 | Grammar pattern map | See which patterns build on each other and which are easy to mix up. | not finished |
| 75 | Tone-sandhi visualizer | Type a phrase and see which tones change when it is spoken. | not finished |
| 76 | Grammar sandbox | Choose a pattern and words, then judge the sentences they make. | not finished |

### Handwriting

| No. | Applet | What you do | State |
|---|---|---|---|
| 77 | Stroke order | Trace each component of a character by itself, then put the character together. | not finished |
| 78 | Stroke stepper | Go through a character one stroke at a time. | not finished |
| 79 | Stroke-order rule cards | Learn the rules of stroke order and say which one decides. | not finished |
| 80 | Next-stroke prediction | Show where the next stroke of a half-written character goes. | not finished |
| 81 | Stroke-order error replay | Write a character. After a wrong stroke you see the right one and try again. | not finished |
| 82 | Taiwan stroke-order note | See where the order taught in Taiwan differs from the one in mainland China. | not finished |
| 83 | Stroke-type drill | Name and draw the basic strokes. | not finished |
| 84 | Guided tracing | Trace over a faint character. A wrong stroke shows you the right one. | not finished |
| 85 | Fading trace | The character under your pen fades until only the grid is left. | not finished |
| 86 | Copy beside the model | Copy a character into the cell beside it, then lay one over the other. | not finished |
| 87 | Grid placement trainer | See whether your strokes meet the lines of the practice grid. | not finished |
| 88 | Practice-grid worksheet | Make practice sheets for your characters and print them. | not finished |
| 89 | Copybook builder | Put together your own copybook and print or save it. | not finished |
| 90 | Stroke-order copybook rows | Print rows that build up a character stroke by stroke. | not finished |
| 91 | Photo check of paper writing | Photograph your handwriting and lay the model over it. | not finished |
| 92 | Pressure-and-speed brush | Write with a brush whose width follows your pressure or speed. | not finished |
| 93 | Ink on paper | Write on paper that soaks up the ink and dries. | not finished |
| 94 | The eight strokes of 永 | Practise the eight basic brush strokes found in 永. | not finished |
| 95 | Script comparison | See a character in regular, running, cursive, clerical and seal script. | not finished |
| 96 | Brush-stroke replay | Watch how the brush presses and lifts, then imitate it. | not finished |
| 97 | [Write from memory](https://logos52.github.io/tsumugu-webapplets/write-from-memory/) | See the meaning and the reading, and write the character without a model. | ready |
| 98 | Listen and write | Hear a word and write its characters by hand. | not finished |
| 99 | Delayed recall writing | Write a character again later today and on later days. | not finished |
| 100 | Write the missing character | Write the character that is missing from a word or sentence. | not finished |
| 101 | Finger-tracing recall | Write with your finger and see the ink only at the end. | not finished |
| 102 | Component explode view | Take a character apart and see what each part does. | not finished |
| 103 | Sound-series explorer | See characters that share a sound part, and how far they can be trusted. | not finished |
| 104 | Semantic family sort | Sort characters by the part that hints at their meaning. | not finished |
| 105 | Build a character | Put parts together to make the character that is asked for. | not finished |
| 106 | Look-alike discriminator | Two characters look nearly the same. Pick the one that fits the meaning. | not finished |
| 107 | Component-first path | Characters open up once you know the parts they are made of. | not finished |
| 108 | Radical lookup | Find the radical of a character and count the other strokes, as in a paper dictionary. | not finished |
| 109 | Component stroke-order carry-over | Write a part alone, then inside whole characters, in the same order. | not finished |
| 110 | Structure layout sorter | Sort characters by how their parts are arranged. | not finished |
| 111 | Stroke-level handwriting grader | Write a character and get a remark on every stroke. | not finished |
| 112 | Shape overlay score | Lay your character over the model and see how well the shapes agree. | not finished |
| 113 | Handwriting and typing compared | Practise some characters by hand and some by typing, then test both. | not finished |
| 114 | Writing progress map | See for each character whether you can trace it, copy it and write it from memory. | not finished |

<!-- /applets -->
