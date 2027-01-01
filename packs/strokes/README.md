# Stroke data

This folder and `../strokes.json` hold stroke outlines and centre lines of 2321 characters in Taiwan stroke order. They come from AnimCJK and Make Me a Hanzi, which are derived from fonts by Arphic Technology Co., Ltd. They are under the Arphic Public License. The licence text is in `../../licenses/arphic/ARPHICPL.TXT`, and `../../licenses/arphic/NOTICE` says where the data comes from.

`../strokes.json` holds the 261 characters of the practice set. Every other character has its own file, named after its code point. `index.json` is one string with every available character. The format is that of Hanzi Writer: 1024 units wide, y pointing up, baseline at 124.

This file is written by `cargo xtask strokes`.

## Components

`parts.json` says which strokes belong to which component, for the 2000 characters that have more than one. The entry of 國 is `囗2- 或8 -囗1`: two strokes of 囗, the eight strokes of 或, then the last stroke of 囗. A hyphen marks a component whose strokes are not written in one go. The name of a component is only a name, because some of them are rare or not characters at all. This file is made by hand from the dictionaries of AnimCJK and Make Me a Hanzi and is under the GNU Lesser General Public License, see `../../licenses/lgpl/NOTICE`.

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

- The number of strokes is not the Taiwan number: 眞着緻
- A stroke does not have the type that CNS11643 gives: 关芻藉
- The order could not be decided: 癶
- CNS11643 has no stroke sequence: 亠冫勹
- Taiwan writes the character in another form: 内叹吕启

## Characters added on 2026-12-26

`xtask/src/more.txt` lists characters that the words of the exercises and the readings need. Their strokes are in the order that the Ministry of Education shows on its stroke order website. That order was read from the package `taiwan-strokes`. Its outlines are not used here.

- From AnimCJK. The ministry counts one stroke less than CNS11643 in some of them, and its count is used: 初毒社祇祕祖祝神禍福禮衫被裙補裡複褲襪襯視
- From Make Me a Hanzi: 僧冤剌副劑叭吐呃呵呼咧喇喉喘嗚嘔嘲囉固圈型塑塞夾奉契婪嫁嫉宇宙寧射尚尾屯岸巷帆幻府忌怖恩悔悠悲惘愈慰扶拌拳拾捉捏掰援摧攪攻敦斑施既昏暗杖桃桐棉棋椒檸殭毀氛沈沉沫沿波泰洛淒淹渾漁漆潮炎燭爆爐牢牧狂狼狽猴獸玻珠甲番疤盆盔盛盞盟盾眠砍硬稻端笛筒箕簾粒粗粥糟紐素索絞絲綿緣繩罩聖薑蘇螺蠻袍詭謊謗譜賊趟跌跨酷醃醇采鈕鋸雄雕靶韓魯黎
- With a part from another character, because Taiwan writes that part in another form: 侍吳咪喚喵嚨妒尼屍幕徹念悅慕憾扁扇探控插攙柴梁梳棠槌檬款泥瀟熬燦獵璃瓷甄癮碌碟禁紫肌股胞胡腰腺膩臂艘芬芳芽茄茼菇菲葬蒜蒸蒿蓮薄薇薯藏蠟謎貪躲迪述逃透逐邦邪鈴阮阻陳雷颳魔

The strokes of these were put into the ministry's order. The numbers are the stroke numbers of the source:

- 夾: 1 4 5 6 7 2 3
- 怖: 1 3 2 4 5 6 7 8
- 悔: 1 3 2 4 5 6 7 8 10 9
- 惘: 1 3 2 4 5 6 7 8 9 10 11
- 攪: 1 2 3 8 9 10 11 4 5 6 7 12 13 14 15 16 17 18 19 20 21 22 23
- 波: 1 2 3 5 4 6 7 8
- 玻: 1 2 3 4 6 5 7 8 9
- 盛: 1 2 3 4 6 5 7 8 9 10 11
- 盞: 1 2 4 3 5 6 8 7 9 10 11 12 13
- 薑: 1 2 4 3 5 6 7 8 9 10 11 12 13 14 15 16 17
- 蘇: 1 2 4 3 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20
- 謊: 1 2 3 4 5 6 7 8 9 11 10 12 13 14 15 16 17
- 賊: 1 2 3 4 5 6 7 8 9 10 11 13 12
- 韓: 1 2 3 4 5 6 7 8 10 9 11 12 13 14 15 16 17

These got a part from another character of this folder, moved and scaled to fit:

- 扁: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 房
- 扇: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 房
- 探: strokes 4 5 6 7 8 9 10 11 of Make Me a Hanzi became strokes 4 5 6 7 8 9 10 11 of 深
- 插: strokes 4 of Make Me a Hanzi became strokes 1 of 干
- 攙: strokes 11 12 of Make Me a Hanzi became strokes 5 6 of 些
- 柴: strokes 1 2 3 4 5 6 of Make Me a Hanzi became strokes 1 2 3 4 5 6 of 些
- 款: strokes 6 of Make Me a Hanzi became strokes 3 of 示
- 泥: strokes 4 5 6 7 8 of Make Me a Hanzi became strokes 4 5 6 7 8 of 呢
- 碌: strokes 6 7 8 9 10 11 12 13 of Make Me a Hanzi became strokes 7 8 9 10 11 12 13 14 of 綠
- 貪: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 含
- 念: strokes 1 2 3 4 of AnimCJK became strokes 1 2 3 4 of 含
- 鈴: strokes 9 10 11 12 13 of AnimCJK became strokes 3 4 5 6 7 of 冷
- 雷: strokes 1 2 3 4 5 6 7 8 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 of 雪
- 颳: strokes 1 2 3 4 5 6 7 8 9 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 9 of 颱
- 憾: strokes 4 5 6 7 8 9 10 11 12 13 14 15 16 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 9 10 11 12 13 of 感
- 徹: strokes 4 5 6 7 8 9 10 11 of AnimCJK became strokes 1 2 3 4 5 6 7 of 育
- 熬: strokes 1 2 3 4 5 6 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 of 敖
- 瀟: strokes 8 9 10 11 12 13 14 15 16 17 18 19 20 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 9 10 11 12 of 肅
- 梳: strokes 5 6 7 8 9 10 11 of Make Me a Hanzi became strokes 4 5 6 7 8 9 of 流
- 檬: strokes 5 6 7 of Make Me a Hanzi became strokes 1 2 3 4 of 夢
- 璃: strokes 5 6 7 8 9 10 11 12 13 14 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 9 10 11 of 離
- 瓷: strokes 7 8 9 10 of Make Me a Hanzi became strokes 1 2 3 4 5 of 瓦
- 瓷: strokes 1 2 of Make Me a Hanzi became strokes 1 2 of 次
- 甄: strokes 10 11 12 13 of Make Me a Hanzi became strokes 7 8 9 10 11 of 瓶
- 艘: strokes 7 8 9 10 11 12 13 14 15 of Make Me a Hanzi became strokes 6 7 8 9 10 11 12 13 14 15 of 瘦
- 芬: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 芳: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 芽: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 茄: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 茼: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 菇: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 葬: strokes 4 5 6 7 8 9 of Make Me a Hanzi became strokes 1 2 3 4 5 6 of 死
- 葬: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 蒜: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 蒸: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 蒿: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 薯: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 藏: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 薄: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 落
- 逃: strokes 7 8 9 of Make Me a Hanzi became strokes 7 8 9 10 of 迷
- 透: strokes 8 9 10 of Make Me a Hanzi became strokes 7 8 9 10 of 迷
- 逐: strokes 8 9 10 of Make Me a Hanzi became strokes 7 8 9 10 of 迷
- 述: strokes 6 7 8 of Make Me a Hanzi became strokes 7 8 9 10 of 迷
- 述: strokes 1 2 3 4 5 of Make Me a Hanzi became strokes 4 5 6 7 8 of 術
- 迪: strokes 6 7 8 of Make Me a Hanzi became strokes 7 8 9 10 of 迷
- 蓮: strokes 12 13 14 of Make Me a Hanzi became strokes 7 8 9 10 of 迷
- 謎: strokes 14 15 16 of Make Me a Hanzi became strokes 7 8 9 10 of 迷
- 陳: strokes 1 2 of Make Me a Hanzi became strokes 1 2 3 of 院
- 阻: strokes 1 2 of Make Me a Hanzi became strokes 1 2 3 of 院
- 阮: strokes 1 2 of Make Me a Hanzi became strokes 1 2 3 of 院
- 蠟: strokes 16 of Make Me a Hanzi became strokes 4 of 樂
- 蠟: strokes 17 of Make Me a Hanzi became strokes 4 of 樂
- 蠟: strokes 19 of Make Me a Hanzi became strokes 4 of 樂
- 蠟: strokes 20 of Make Me a Hanzi became strokes 4 of 樂
- 蒜: strokes 6 of Make Me a Hanzi became strokes 3 of 示
- 蒜: strokes 11 of Make Me a Hanzi became strokes 3 of 示
- 肌: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 肚
- 股: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 肚
- 胞: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 肚
- 腰: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 肚
- 腺: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 肚
- 膩: strokes 1 2 3 4 of Make Me a Hanzi became strokes 1 2 3 4 of 肚
- 臂: strokes 14 15 16 17 of Make Me a Hanzi became strokes 6 7 8 9 of 背
- 嚨: strokes 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 of 龍
- 侍: strokes 3 4 5 6 7 8 of Make Me a Hanzi became strokes 4 5 6 7 8 9 of 待
- 咪: strokes 4 5 6 7 8 9 of Make Me a Hanzi became strokes 1 2 3 4 5 6 of 迷
- 躲: strokes 8 9 10 11 12 13 of Make Me a Hanzi became strokes 1 2 3 4 5 6 of 朵
- 梁: strokes 8 9 10 11 of Make Me a Hanzi became strokes 6 7 8 9 of 染
- 柴: strokes 7 8 9 10 of Make Me a Hanzi became strokes 6 7 8 9 of 染
- 碟: strokes 11 12 13 14 of Make Me a Hanzi became strokes 6 7 8 9 of 染
- 燦: strokes 14 15 16 17 of Make Me a Hanzi became strokes 6 7 8 9 of 染
- 梁: strokes 6 of Make Me a Hanzi became strokes 2 of 染
- 喚: strokes 4 5 6 7 8 9 10 11 12 of Make Me a Hanzi became strokes 4 5 6 7 8 9 10 11 12 of 換
- 喵: strokes 4 5 6 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 妒: strokes 4 5 6 7 of Make Me a Hanzi became strokes 1 2 3 4 of 房
- 尼: strokes 1 2 3 4 5 of Make Me a Hanzi became strokes 4 5 6 7 8 of 呢
- 屍: strokes 4 5 6 7 8 9 of Make Me a Hanzi became strokes 1 2 3 4 5 6 of 死
- 幕: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 慕: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 菲: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 薇: strokes 1 2 3 of Make Me a Hanzi became strokes 1 2 3 4 of 草
- 悅: strokes 4 5 6 7 8 9 10 of Make Me a Hanzi became strokes 8 9 10 11 12 13 14 of 說
- 控: strokes 4 5 6 7 8 9 10 11 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 of 空
- 槌: strokes 11 12 13 of Make Me a Hanzi became strokes 7 8 9 10 of 迷
- 獵: strokes 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 of Make Me a Hanzi became strokes 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 of 蠟
- 癮: strokes 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 of 隱
- 禁: strokes 9 10 11 12 13 of Make Me a Hanzi became strokes 1 2 3 4 5 of 示
- 紫: strokes 1 2 3 4 5 6 of Make Me a Hanzi became strokes 1 2 3 4 5 6 of 些
- 邦: strokes 5 6 of Make Me a Hanzi became strokes 9 10 11 of 都
- 邪: strokes 5 6 of Make Me a Hanzi became strokes 9 10 11 of 都
- 魔: strokes 4 5 6 7 8 9 10 11 of Make Me a Hanzi became strokes 4 5 6 7 8 9 10 11 of 麻
- 魔: strokes 12 13 14 15 16 17 18 19 20 of Make Me a Hanzi became strokes 1 2 3 4 5 6 7 8 9 10 of 鬼
- 吳: strokes 1 2 3 4 5 6 7 of Make Me a Hanzi became strokes 8 9 10 11 12 13 14 of 誤
- 胡: strokes 6 7 8 9 of Make Me a Hanzi became strokes 1 2 3 4 of 肚
- 棠: strokes 9 10 11 12 of Make Me a Hanzi became strokes 6 7 8 9 of 染
- 邦: strokes 1 of Make Me a Hanzi became strokes 1 of 房
