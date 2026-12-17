# Stroke data

This folder and `../strokes.json` hold stroke outlines and centre lines of 2056 characters in Taiwan stroke order. They come from AnimCJK, which is derived from fonts by Arphic Technology Co., Ltd. They are under the Arphic Public License. The licence text is in `../../licenses/arphic/ARPHICPL.TXT`, and `../../licenses/arphic/NOTICE` says where the data comes from.

`../strokes.json` holds the 261 characters of the practice set. Every other character has its own file, named after its code point. `index.json` is one string with every available character. The format is that of Hanzi Writer: 1024 units wide, y pointing up, baseline at 124.

This file is written by `cargo xtask strokes`.

## Changes to the AnimCJK data, made on 2026-12-17

- The one file `graphicsZhHant.txt` was split into these files. The field with the character became the key or the field `c`. Everything outside the Unicode block U+4E00 to U+9FFF was left out, such as kana, single strokes and rare characters.
- Outlines were not changed, except for 巳. AnimCJK does not have 巳. It was made from 已 by raising the head of the last stroke to the height of the first stroke.
- The strokes of the characters below were put into the Taiwan order. The numbers are the stroke numbers of AnimCJK in their new order.

- 來: 1 6 2 3 4 5 7 8
- 儀: 1 2 3 4 5 6 7 8 9 10 11 12 13 15 14
- 圍: 1 2 4 3 5 6 7 8 9 10 11 12
- 婆: 1 2 3 5 4 6 7 8 9 10 11
- 感: 1 2 3 4 5 6 10 11 12 13 7 8 9
- 房: 1 4 2 3 5 6 7 8
- 昇: 1 2 3 4 5 7 6 8
- 獻: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 20 19
- 皮: 2 1 3 4 5
- 聯: 1 2 6 3 4 5 7 8 9 10 11 12 13 14 15 16 17
- 衛: 1 2 3 5 4 6 7 8 9 10 11 12 13 14 15
- 訊: 1 2 3 4 5 6 7 10 8 9
- 識: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 19 18
- 過: 1 2 4 3 5 6 7 8 9 10 11 12 13
- 違: 2 1 3 4 5 6 7 8 9 10 11 12 13
- 遍: 1 4 2 3 5 6 7 8 9 10 11 12 13
- 邁: 1 2 4 3 5 6 7 8 9 10 11 12 13 14 15 16 17
- 顧: 1 4 2 3 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21

## How the order was checked

The number of strokes and the type of every stroke were compared with the stroke sequence that Taiwan's CNS11643 data gives for the character (1 horizontal, 2 vertical, 3 left-falling, 4 dot or right-falling, 5 bend). The type was read from the shape of the centre line. Where a shape and its CNS type differ in a known way, the character was kept:

- dot leaning to the left: 345 characters
- drawn with a hook that CNS does not count: 6 characters
- drawn without the hook that CNS counts: 31 characters
- horizontal with a short turn at its end: 1 characters
- long right-falling stroke: 128 characters
- lower bend of 辶 drawn almost straight: 8 characters
- rising stroke coded as a dot: 198 characters
- shallow bend: 39 characters
- slanting vertical: 237 characters
- steep, flat or curved left-falling: 90 characters

For these characters CNS11643 and the order shown by the Ministry of Education differ, and the ministry's order is used: 幣聯關

Two swapped strokes of the same type cannot be found this way. The practice set was looked at stroke by stroke for that reason. The other characters were compared by program: with CNS11643, and with the mainland order of Make Me a Hanzi to find doubtful cases.

## Characters of AnimCJK that were left out

- The number of strokes is not the Taiwan number: 初徹毒眞着社祇祕祖祝神禍福禮緻衫被裙補裡複褲襪襯視
- A stroke does not have the type that CNS11643 gives: 关念芻藉鈴
- The order could not be decided: 癶
- CNS11643 has no stroke sequence: 亠冫勹
- Taiwan writes the character in another form: 内叹吕启
