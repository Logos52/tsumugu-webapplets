# Tsumugu web applets

114 short exercises for learning Chinese as it is used in Taiwan: vocabulary, listening, grammar and handwriting. Every one is a small program written in Rust that runs in the browser.

**[Open the applets](https://logos52.github.io/tsumugu-webapplets/)**

Status: 1 of the 114 applets can be used, Write from memory. Listen and pick is built, but it needs recordings of a person and there are none yet. The others are not finished. The command `cargo xtask check` is not in the repository yet.

- Traditional characters, with zhuyin, pinyin or neither.
- Stroke order as it is taught in Taiwan.
- No computer voices. A word is heard only when there is a recording of a person.
- Free, without an account. Progress stays in the browser, and you can save it as a file.
- Works with a mouse, a finger or the keyboard, in light and dark.

## Put an applet on your own page

```html
<script type="module" src="https://logos52.github.io/tsumugu-webapplets/write-from-memory/write-from-memory.js"></script>

<tsumugu-applet-write-from-memory>
  <script type="application/json">
    { "ruby": "zhuyin", "learnerId": "mei" }
  </script>
</tsumugu-applet-write-from-memory>
```

Each applet is a custom element with its own styles. A frame works too: `<iframe src="…/write-from-memory/">`.

Settings are JSON. All of them are optional.

| Field | Meaning |
|---|---|
| `vocab` | Your own word list, see below. Without it the applet uses the list in `packs/vocab.json`. |
| `packs` | Data packs of your own: a name with an address or with the data itself. |
| `learnerId` | Keeps the progress of several learners apart. |
| `ruby` | `"zhuyin"`, `"pinyin"` or `"none"` |
| `theme` | `"light"`, `"dark"` or `"auto"` |
| `options` | Settings of one applet, such as the number of items. |

```json
{ "version": 1, "source": "student", "items": [
  { "id": "1", "hanzi": "圖書館", "zhuyin": "ㄊㄨˊ ㄕㄨ ㄍㄨㄢˇ", "pinyin": "tú shū guǎn", "gloss": "library" } ] }
```

A word of your list can have recordings: `"audio": [{ "speaker": "Mei", "url": "https://example.com/library.mp3" }]`.

The element sends these events. In a frame the same data goes to the parent page with `postMessage`.

| Event | When | Detail |
|---|---|---|
| `applet:ready` | it can be used | |
| `applet:result` | after every answer | the item, right or wrong, the kind of mistake, hints, time |
| `applet:complete` | the round is over | the totals |
| `applet:error` | something is missing | a code and a message |

Colours and fonts follow the custom properties `--ts-bg`, `--ts-fg`, `--ts-accent`, `--ts-ok`, `--ts-bad`, `--ts-font-ui`, `--ts-font-zh` and `--ts-radius` of your page.

## Build

You need Rust, [wasm-pack](https://github.com/drager/wasm-pack), [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen) 0.2.130 and [binaryen](https://github.com/WebAssembly/binaryen).

```
cargo xtask build          every applet, into dist/
cargo xtask site           the gallery
cargo test --workspace     the tests
cargo xtask check          every applet in Chrome: mouse, finger, keyboard, offline, reload, speed
```

- [How it is put together](docs/ARCHITECTURE.md)
- [How to write an applet](docs/BUILDING.md)

## Licences

The code and the texts are under the [Apache License 2.0](LICENSE). The stroke data comes from AnimCJK and is under the Arphic Public License. The fonts are under the SIL Open Font License. [licenses/](licenses) lists every source.

## The applets

The same list as data: [catalog/applets.json](catalog/applets.json). [Why these exercises](https://logos52.github.io/tsumugu-webapplets/why.html) gives the reason for each one, with sources.

<!-- applets: written by cargo xtask site -->

### Vocabulary

| | Applet | What you do |
|---|---|---|
| 1 | [Spaced recall card](https://logos52.github.io/tsumugu-webapplets/spaced-recall-card/) | Remember a word before you turn the card. A schedule picks the next day to see it. |
| 2 | [Typed-answer recall](https://logos52.github.io/tsumugu-webapplets/typed-answer-recall/) | Type the reading or the meaning of a word and see which part was different. |
| 3 | [Successive relearning](https://logos52.github.io/tsumugu-webapplets/successive-relearning/) | Missed words come back in the same session until you know them, then again on later days. |
| 4 | [Pre-test, then reveal](https://logos52.github.io/tsumugu-webapplets/pre-test-then-reveal/) | Guess the meaning of new words before you are told. |
| 5 | [Confidence-rated recall](https://logos52.github.io/tsumugu-webapplets/confidence-rated-recall/) | Answer, say how sure you are, and see over time how well the two agree. |
| 6 | [Mastery ladder](https://logos52.github.io/tsumugu-webapplets/mastery-ladder/) | See how far each of your words has come, from seen to used in a sentence. |
| 7 | [Four-way match board](https://logos52.github.io/tsumugu-webapplets/four-way-match-board/) | Match characters, readings, sounds and meanings on one board. |
| 8 | [Listen and pick](https://logos52.github.io/tsumugu-webapplets/listen-and-pick/) | Hear a word and pick it from four that are easy to mix up. Needs recordings. |
| 9 | [Picture-word card](https://logos52.github.io/tsumugu-webapplets/picture-word-card/) | Learn words for things you can see with a drawing and the sound. |
| 10 | [Keyword mnemonic builder](https://logos52.github.io/tsumugu-webapplets/keyword-mnemonic-builder/) | Write a sound-alike word and a picture idea that help you remember a word. |
| 11 | [Snap an object](https://logos52.github.io/tsumugu-webapplets/snap-an-object/) | Take a photo of a thing and get its Chinese name, measure word and sound. |
| 12 | [Tone ID drill](https://logos52.github.io/tsumugu-webapplets/tone-id-drill/) | Hear a syllable in changing voices and say which tone it has. |
| 13 | [Tone-pair drill](https://logos52.github.io/tsumugu-webapplets/tone-pair-drill/) | Hear a two-syllable word and pick its pair of tones. |
| 14 | [Pitch-contour mirror](https://logos52.github.io/tsumugu-webapplets/pitch-contour-mirror/) | Record a word and see the line of your voice over the line of the model. |
| 15 | [Minimal-pair listen](https://logos52.github.io/tsumugu-webapplets/minimal-pair-listen/) | Two words differ in one sound or tone. Say which one you heard. |
| 16 | [Zhuyin and pinyin keyboard trainer](https://logos52.github.io/tsumugu-webapplets/keyboard-trainer/) | Type words in zhuyin or pinyin and watch your speed and accuracy. |
| 17 | [Shadow a word](https://logos52.github.io/tsumugu-webapplets/shadow-a-word/) | Repeat a word right after you hear it, then compare your recording. |
| 18 | [Cloze card](https://logos52.github.io/tsumugu-webapplets/cloze-card/) | Find the word that is missing from a sentence. |
| 19 | [Tap-to-gloss reader](https://logos52.github.io/tsumugu-webapplets/tap-to-gloss-reader/) | Read a story, tap words for their meaning and mark the ones you know. |
| 20 | [Collocation builder](https://logos52.github.io/tsumugu-webapplets/collocation-builder/) | Put verbs with the nouns they go with. Wrong pairs tell you why. |
| 21 | [One word, many sentences](https://logos52.github.io/tsumugu-webapplets/one-word-many-sentences/) | Read one word in several sentences and pick what it means in each. |
| 22 | [Sentence-mining capture](https://logos52.github.io/tsumugu-webapplets/sentence-mining-capture/) | Turn a sentence you met while reading or listening into a card. |
| 23 | [Measure-word picker](https://logos52.github.io/tsumugu-webapplets/measure-word-picker/) | Pick the measure word for a thing. |
| 24 | [Classifier sort by shape](https://logos52.github.io/tsumugu-webapplets/classifier-sort/) | Sort things by the measure word that fits their shape. |
| 25 | [Speed round](https://logos52.github.io/tsumugu-webapplets/speed-round/) | Sixty seconds of words. The score counts how many were right. |
| 26 | [Boss review](https://logos52.github.io/tsumugu-webapplets/boss-review/) | One mixed round of everything that is due, played as a level. |
| 27 | [Word search and anagram](https://logos52.github.io/tsumugu-webapplets/word-search/) | Find words in a grid, or put the characters of a word in order. |

### Exercises

| | Applet | What you do |
|---|---|---|
| 28 | [Sentence dictation](https://logos52.github.io/tsumugu-webapplets/sentence-dictation/) | Write down a sentence you hear and see each character checked. |
| 29 | [Dictogloss](https://logos52.github.io/tsumugu-webapplets/dictogloss/) | Hear a short text twice, take notes, write it again and compare. |
| 30 | [Slow-down and loop player](https://logos52.github.io/tsumugu-webapplets/loop-player/) | Repeat one line as often as you like, at the speed you like. |
| 31 | [Listen and sequence](https://logos52.github.io/tsumugu-webapplets/listen-and-sequence/) | Hear a story and put its events in order. |
| 32 | [True or false on audio](https://logos52.github.io/tsumugu-webapplets/true-false-audio/) | Hear a short text and judge statements about it. |
| 33 | [Graded mini-story](https://logos52.github.io/tsumugu-webapplets/graded-mini-story/) | Read a short story at your level and answer questions about it. |
| 34 | [Mark the words](https://logos52.github.io/tsumugu-webapplets/mark-the-words/) | Mark every word of one kind in a text. |
| 35 | [Sentence-ordering paragraph](https://logos52.github.io/tsumugu-webapplets/paragraph-ordering/) | Put the sentences of a paragraph back in order. |
| 36 | [Coverage meter](https://logos52.github.io/tsumugu-webapplets/coverage-meter/) | See how many words of a text you already know before you read it. |
| 37 | [Read-aloud check](https://logos52.github.io/tsumugu-webapplets/read-aloud-check/) | Read a sentence aloud and see which characters were recognised. |
| 38 | [Picture description](https://logos52.github.io/tsumugu-webapplets/picture-description/) | Describe a picture with the words you are given, then see a model answer. |
| 39 | [Role-play dialogue](https://logos52.github.io/tsumugu-webapplets/role-play-dialogue/) | Choose what to say in a scene. The other person answers what you chose. |
| 40 | [Conversation partner](https://logos52.github.io/tsumugu-webapplets/conversation-partner/) | Talk with a partner who asks questions and says your sentences back correctly. |
| 41 | [Word-bank sentence build](https://logos52.github.io/tsumugu-webapplets/word-bank-sentence/) | Build a Chinese sentence from tiles to match an English one. |
| 42 | [Free translation with checklist](https://logos52.github.io/tsumugu-webapplets/free-translation/) | Translate a sentence freely, then mark your answer beside a model. |
| 43 | [Back-translation loop](https://logos52.github.io/tsumugu-webapplets/back-translation-loop/) | Translate into English today and back into Chinese later, then compare. |
| 44 | [Substitution drill](https://logos52.github.io/tsumugu-webapplets/substitution-drill/) | Put a new word into a model sentence. |
| 45 | [Expansion drill](https://logos52.github.io/tsumugu-webapplets/expansion-drill/) | Make a sentence longer by one part at a time. |
| 46 | [Question-answer drill](https://logos52.github.io/tsumugu-webapplets/question-answer-drill/) | Answer a short question with the word you are given. |
| 47 | [Fill in the blank](https://logos52.github.io/tsumugu-webapplets/fill-in-the-blank/) | Fill the blanks of a text from one shared list of words. |
| 48 | [Matching columns](https://logos52.github.io/tsumugu-webapplets/matching-columns/) | Join each item on the left with its partner on the right. |
| 49 | [Sentence slot machine](https://logos52.github.io/tsumugu-webapplets/sentence-slot-machine/) | Spin the parts of a sentence, judge the result and repair it. |
| 50 | [Open card sort](https://logos52.github.io/tsumugu-webapplets/open-card-sort/) | Sort cards into groups and write down your rule. |
| 51 | [Explorable explainer](https://logos52.github.io/tsumugu-webapplets/explorable-explainer/) | Switch one part of a sentence and watch what changes in its meaning. |
| 52 | [Skill check with hint ladder](https://logos52.github.io/tsumugu-webapplets/hint-ladder-check/) | Solve a task with up to three hints. Each hint costs some credit. |
| 53 | [Unit mastery map](https://logos52.github.io/tsumugu-webapplets/unit-mastery-map/) | See which skills of a lesson you have tried, know well or have mastered. |
| 54 | [Adaptive difficulty selector](https://logos52.github.io/tsumugu-webapplets/adaptive-difficulty/) | Each task is chosen so that you get about four of five right. |
| 55 | [Study-session planner](https://logos52.github.io/tsumugu-webapplets/session-planner/) | Set a goal, study, then note what you know and what needs another look. |
| 56 | [Error notebook](https://logos52.github.io/tsumugu-webapplets/error-notebook/) | Every mistake is kept by its kind and comes back for review. |

### Grammar

| | Applet | What you do |
|---|---|---|
| 57 | [Spot the pattern](https://logos52.github.io/tsumugu-webapplets/spot-the-pattern/) | Look at example sentences and find the rule before you are told. |
| 58 | [Input-processing choice](https://logos52.github.io/tsumugu-webapplets/input-processing-choice/) | Use the grammar of a sentence to tell who did what. |
| 59 | [Pattern card with slots](https://logos52.github.io/tsumugu-webapplets/pattern-card/) | See a sentence pattern as coloured slots with examples. |
| 60 | [Sentence unjumble](https://logos52.github.io/tsumugu-webapplets/sentence-unjumble/) | Put the words of a sentence in order. |
| 61 | [Insert the particle](https://logos52.github.io/tsumugu-webapplets/insert-the-particle/) | Put 了, 過, 著, 的, 地 or 得 where the sentence needs it. |
| 62 | [Complement builder](https://logos52.github.io/tsumugu-webapplets/complement-builder/) | Build verbs with a result, a direction or a possibility. |
| 63 | [Transformation drill](https://logos52.github.io/tsumugu-webapplets/transformation-drill/) | Change a statement into a question, a negative, a 把 or a 被 sentence. |
| 64 | [Combine the sentences](https://logos52.github.io/tsumugu-webapplets/combine-sentences/) | Make one sentence of two with a pair of connecting words. |
| 65 | [Aspect timeline](https://logos52.github.io/tsumugu-webapplets/aspect-timeline/) | Place an event on a line of time and pick the marker that fits. |
| 66 | [Minimal-pair grammar judge](https://logos52.github.io/tsumugu-webapplets/minimal-pair-grammar/) | Explain the difference between two sentences that look almost the same. |
| 67 | [Interleaved pattern quiz](https://logos52.github.io/tsumugu-webapplets/interleaved-pattern-quiz/) | First pick the pattern that fits, then use it. |
| 68 | [Grammaticality judgment](https://logos52.github.io/tsumugu-webapplets/grammaticality-judgment/) | Say whether a sentence is right, and repair it when it is not. |
| 69 | [Find and fix](https://logos52.github.io/tsumugu-webapplets/find-and-fix/) | Find the mistakes in a short text and correct them. |
| 70 | [Recast feedback](https://logos52.github.io/tsumugu-webapplets/recast-feedback/) | Write a few sentences and see them again in natural Chinese. |
| 71 | [Worked example, then faded practice](https://logos52.github.io/tsumugu-webapplets/worked-example/) | Follow a solved example, fill in some steps, then solve one alone. |
| 72 | [Annotated sentence X-ray](https://logos52.github.io/tsumugu-webapplets/sentence-x-ray/) | Press a word to see which part it plays in the sentence. |
| 73 | [Word-order rail](https://logos52.github.io/tsumugu-webapplets/word-order-rail/) | Drop words into lanes for subject, time, place, manner, verb and object. |
| 74 | [Grammar pattern map](https://logos52.github.io/tsumugu-webapplets/grammar-pattern-map/) | See which patterns build on each other and which are easy to mix up. |
| 75 | [Tone-sandhi visualizer](https://logos52.github.io/tsumugu-webapplets/tone-sandhi-visualizer/) | Type a phrase and see which tones change when it is spoken. |
| 76 | [Grammar sandbox](https://logos52.github.io/tsumugu-webapplets/grammar-sandbox/) | Choose a pattern and words, then judge the sentences they make. |

### Handwriting

| | Applet | What you do |
|---|---|---|
| 77 | [Stroke order, animate and trace](https://logos52.github.io/tsumugu-webapplets/stroke-order-trace/) | Watch a character being written, then trace it. |
| 78 | [Stroke stepper](https://logos52.github.io/tsumugu-webapplets/stroke-stepper/) | Go through a character one stroke at a time. |
| 79 | [Stroke-order rule cards](https://logos52.github.io/tsumugu-webapplets/stroke-order-rules/) | Learn the rules of stroke order and say which one decides. |
| 80 | [Next-stroke prediction](https://logos52.github.io/tsumugu-webapplets/next-stroke-prediction/) | Show where the next stroke of a half-written character goes. |
| 81 | [Stroke-order error replay](https://logos52.github.io/tsumugu-webapplets/stroke-error-replay/) | Write a character. After a wrong stroke you see the right one and try again. |
| 82 | [Taiwan stroke-order note](https://logos52.github.io/tsumugu-webapplets/taiwan-stroke-order-note/) | See where the order taught in Taiwan differs from the one in mainland China. |
| 83 | [Stroke-type drill](https://logos52.github.io/tsumugu-webapplets/stroke-type-drill/) | Name and draw the basic strokes. |
| 84 | [Guided tracing](https://logos52.github.io/tsumugu-webapplets/guided-tracing/) | Trace over a faint character. A wrong stroke shows you the right one. |
| 85 | [Fading trace](https://logos52.github.io/tsumugu-webapplets/fading-trace/) | The character under your pen fades until only the grid is left. |
| 86 | [Copy beside the model](https://logos52.github.io/tsumugu-webapplets/copy-beside-model/) | Copy a character into the cell beside it, then lay one over the other. |
| 87 | [Grid placement trainer](https://logos52.github.io/tsumugu-webapplets/grid-placement/) | See whether your strokes meet the lines of the practice grid. |
| 88 | [Practice-grid worksheet](https://logos52.github.io/tsumugu-webapplets/worksheet-export/) | Make practice sheets for your characters and print them. |
| 89 | [Copybook builder](https://logos52.github.io/tsumugu-webapplets/copybook-builder/) | Put together your own copybook and print or save it. |
| 90 | [Stroke-order copybook rows](https://logos52.github.io/tsumugu-webapplets/stroke-order-rows/) | Print rows that build up a character stroke by stroke. |
| 91 | [Photo check of paper writing](https://logos52.github.io/tsumugu-webapplets/photo-check/) | Photograph your handwriting and lay the model over it. |
| 92 | [Pressure-and-speed brush](https://logos52.github.io/tsumugu-webapplets/brush-canvas/) | Write with a brush whose width follows your pressure or speed. |
| 93 | [Ink on paper](https://logos52.github.io/tsumugu-webapplets/ink-diffusion/) | Write on paper that soaks up the ink and dries. |
| 94 | [The eight strokes of 永](https://logos52.github.io/tsumugu-webapplets/eight-strokes-of-yong/) | Practise the eight basic brush strokes found in 永. |
| 95 | [Script comparison](https://logos52.github.io/tsumugu-webapplets/script-comparison/) | See a character in regular, running, cursive, clerical and seal script. |
| 96 | [Brush-stroke replay](https://logos52.github.io/tsumugu-webapplets/brush-replay/) | Watch how the brush presses and lifts, then imitate it. |
| 97 | [Write from memory](https://logos52.github.io/tsumugu-webapplets/write-from-memory/) | See the meaning and the reading, and write the character without a model. |
| 98 | [Listen and write](https://logos52.github.io/tsumugu-webapplets/listen-and-write/) | Hear a word and write its characters by hand. |
| 99 | [Delayed recall writing](https://logos52.github.io/tsumugu-webapplets/delayed-recall-writing/) | Write a character again later today and on later days. |
| 100 | [Write the missing character](https://logos52.github.io/tsumugu-webapplets/missing-character/) | Write the character that is missing from a word or sentence. |
| 101 | [Finger-tracing recall](https://logos52.github.io/tsumugu-webapplets/finger-tracing-recall/) | Write with your finger and see the ink only at the end. |
| 102 | [Component explode view](https://logos52.github.io/tsumugu-webapplets/component-explode/) | Take a character apart and see what each part does. |
| 103 | [Sound-series explorer](https://logos52.github.io/tsumugu-webapplets/sound-series-explorer/) | See characters that share a sound part, and how far they can be trusted. |
| 104 | [Semantic family sort](https://logos52.github.io/tsumugu-webapplets/semantic-family-sort/) | Sort characters by the part that hints at their meaning. |
| 105 | [Build a character](https://logos52.github.io/tsumugu-webapplets/build-a-character/) | Put parts together to make the character that is asked for. |
| 106 | [Look-alike discriminator](https://logos52.github.io/tsumugu-webapplets/look-alike-discriminator/) | Two characters look nearly the same. Pick the one that fits the meaning. |
| 107 | [Component-first path](https://logos52.github.io/tsumugu-webapplets/component-unlock-path/) | Characters open up once you know the parts they are made of. |
| 108 | [Radical lookup](https://logos52.github.io/tsumugu-webapplets/radical-lookup/) | Find the radical of a character and count the other strokes, as in a paper dictionary. |
| 109 | [Component stroke-order carry-over](https://logos52.github.io/tsumugu-webapplets/component-carry-over/) | Write a part alone, then inside whole characters, in the same order. |
| 110 | [Structure layout sorter](https://logos52.github.io/tsumugu-webapplets/layout-sorter/) | Sort characters by how their parts are arranged. |
| 111 | [Stroke-level handwriting grader](https://logos52.github.io/tsumugu-webapplets/handwriting-grader/) | Write a character and get a remark on every stroke. |
| 112 | [Shape overlay score](https://logos52.github.io/tsumugu-webapplets/shape-overlay-score/) | Lay your character over the model and see how well the shapes agree. |
| 113 | [Handwriting and typing compared](https://logos52.github.io/tsumugu-webapplets/handwriting-vs-typing/) | Practise some characters by hand and some by typing, then test both. |
| 114 | [Writing progress map](https://logos52.github.io/tsumugu-webapplets/writing-progress-map/) | See for each character whether you can trace it, copy it and write it from memory. |

<!-- /applets -->
