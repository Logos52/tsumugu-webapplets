# Sources of the stroke, radical and writing data

The recordings are described in the section "Sound" of `README.md`.

All files were downloaded on 2026-12-17, the last one of the table on 2026-12-26. `cargo xtask strokes` downloads them into
`target/sources`, which is not part of the repository, and stops when a checksum differs.

| File | URL | SHA-256 |
|---|---|---|
| AnimCJK `graphicsZhHant.txt` | https://raw.githubusercontent.com/parsimonhi/animCJK/5bcfadee2ecdea8f87bea22fef6985017b116191/graphicsZhHant.txt | `0ef2ff93d3b9724b6bb12d2d8c805bf075e911bd0c11e69b774339808e02c7c8` |
| AnimCJK `ARPHICPL.TXT` | https://raw.githubusercontent.com/parsimonhi/animCJK/5bcfadee2ecdea8f87bea22fef6985017b116191/licenses/APL/english/ARPHICPL.TXT | `3a5e90c0957524a89e48203febcd4492ca4393678abaa7e5b4d70f3ff32b386d` |
| AnimCJK `COPYING.txt` | https://raw.githubusercontent.com/parsimonhi/animCJK/5bcfadee2ecdea8f87bea22fef6985017b116191/licenses/COPYING.txt | `19baa5148c9709776a95d78bf451a909086d7eb424b548c044c70fc1bf8330f2` |
| CNS11643 `Properties.zip`, release 2026-10-28 | https://data.cns11643.gov.tw/opendata/Properties.zip | `dd5275cbb7a75a4f3211623f47c2e5f90c0bc9f312d0513711a8cc00bdfc62bb` |
| CNS11643 `MapingTables.zip`, release 2026-10-28 | https://data.cns11643.gov.tw/opendata/MapingTables.zip | `605cadc2074cb5399bf03a268ab1f66a52384f08acb27021178c13d041cb87d2` |
| Unihan database, Unicode 18.0.0 | https://www.unicode.org/Public/18.0.0/ucd/Unihan.zip | `4c93ea9c1f636451729a840978f1667a53886af37ba854fdcce109721c63d43e` |
| Unicode licence | https://www.unicode.org/license.txt | `e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96` |
| AnimCJK `dictionaryZhHant.txt` | https://raw.githubusercontent.com/parsimonhi/animCJK/5bcfadee2ecdea8f87bea22fef6985017b116191/dictionaryZhHant.txt | `8dcd443af2718a718bc27239d466f2e1da6a590952eceec3b8b662c2855e7b9d` |
| Make Me a Hanzi `dictionary.txt` | https://raw.githubusercontent.com/skishore/makemeahanzi/bddc96d41bef78427ed0e034e9f7e31d71fd1b92/dictionary.txt | `744bb05d5b0742e9ee35c37791f94d56a173349b3367569e7ca11e510364d203` |
| Make Me a Hanzi `graphics.txt` | https://raw.githubusercontent.com/skishore/makemeahanzi/bddc96d41bef78427ed0e034e9f7e31d71fd1b92/graphics.txt | `a28c478b5178e98f67f510b2d52fde08a69dc664654ef43498253b9b764d46ee` |
| taiwan-strokes 1.0.0 | https://registry.npmjs.org/taiwan-strokes/-/taiwan-strokes-1.0.0.tgz | `2affab32a4f585c40e0b4496e173e2585d0786720ce479b110d7212c4a2da9d7` |

## What is used for what

- **jieba** `dict.txt.big` (MIT License, see `jieba/NOTICE`), downloaded on 2027-01-01 by hand, SHA-256
  `b16011275c42955ccd81fc1adecc93a59dbb7926af69d93fc95d4943d40f6aad`: the words of the grammar check, in `packs/checker.json`.
- **AnimCJK** (Arphic Public License, see `arphic/NOTICE`): the stroke outlines and centre lines.
- **AnimCJK and Make Me a Hanzi, the two dictionary files** (GNU Lesser General Public License, see `lgpl/NOTICE`):
  which strokes of a character belong to which component, in `packs/strokes/parts.json`. They were downloaded on
  2026-12-29 by hand, not by `cargo xtask strokes`.
- **CNS11643** (Open Government Data License, version 1.0, see `cns11643/NOTICE`): stroke types, stroke
  counts, radicals and zhuyin.
- **Unihan** (Unicode License V3, see `unicode/LICENSE`): `kRSUnicode`, to cross-check radicals and remaining
  strokes, and `kGradeLevel`, to choose common characters.
- **Make Me a Hanzi** (Arphic Public License, see `arphic/NOTICE`): the stroke outlines and centre lines of the
  characters that AnimCJK does not have, and the mainland stroke order, to compare with.
- **Ministry of Education**, https://stroke-order.learningweb.moe.edu.tw/: the published rules and the
  pages of 47 single characters were read to settle doubtful orders. Nothing from the site is copied here.
- **taiwan-strokes**: the stroke order website of the Ministry of Education as a package, under
  CC BY-NC-ND 3.0 Taiwan. It is read only, to find the number and the order of the strokes. Its outlines
  and centre lines are not copied here and must not be.
