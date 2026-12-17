//! A small speech synthesiser for Mandarin syllables.
//!
//! These are computer voices. They are not a model of natural speech, and they are not a
//! pronunciation model for a learner to copy in detail. They exist so that a listening drill
//! about tones or sound contrasts can run when there is no recording.
//!
//! # How a syllable is made
//!
//! A train of glottal pulses, with small changes in period (jitter) and strength (shimmer),
//! goes through a chain of formant resonators. Breath noise goes through the same chain.
//! Friction and stop bursts are noise shaped by their own band-pass filters and added
//! afterwards. Nasals use one extra pole-zero pair for the nose and one for the closed side
//! branch of the mouth. Formants move between targets in time. The pitch follows
//! [`crate::contour::word`] over the part of each syllable after its initial.
//!
//! # Formant targets and their source
//!
//! The first three formants of a, i, u, ü, o, e, ê, the vowel of 資 and the vowel of 知 are the
//! mean values of 126 male speakers in table 3 of "Statistical Survey of Monophthong Formants
//! in Mandarin for Students Being Trained as Broadcasters", 20th Pacific Asia Conference on
//! Language, Information and Computation, 2006 (<https://aclanthology.org/Y06-1037>). The
//! speakers are from mainland China. [`vowel_formants`] gives all of them except ê.
//!
//! All other values are set by hand for this synthesiser and are not measurements: the targets
//! inside diphthongs and before nasals, formants four and up, bandwidths, consonant transitions,
//! friction bands and durations. Each voice multiplies the formants by its `formant_scale`.
//!
//! The retroflex series (zh ch sh r) is kept apart from z c s, as in the standard
//! pronunciation. Many speakers in Taiwan merge the two.

use crate::contour;
use crate::dsp::{Biquad, Pole, Rng, Zero, fade, rms, safe_rate, set_peak};
use serde::Serialize;

/// Settings of one computer voice.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Voice {
    pub id: &'static str,
    /// Name shown to the learner.
    pub label: &'static str,
    /// Pitch at level 3 of the five-level scale.
    pub base_hz: f32,
    /// Semitones from level 1 to level 5.
    pub range_semitones: f32,
    /// Factor on the formants. Larger values sound like a smaller speaker.
    pub formant_scale: f32,
    /// Share of breath noise, 0 to 1. A breathy voice also has weaker high harmonics.
    pub breath: f32,
    /// 1 is normal. Larger is faster.
    pub speed: f32,
}

/// The six computer voices.
pub fn voices() -> [Voice; 6] {
    let v = |id, label, base_hz, range_semitones, formant_scale, breath, speed| Voice {
        id,
        label,
        base_hz,
        range_semitones,
        formant_scale,
        breath,
        speed,
    };
    [
        v("deep", "Deep", 98.0, 10.0, 0.92, 0.05, 0.92),
        v("middle", "Middle", 138.0, 11.0, 1.0, 0.06, 1.0),
        v("high", "High", 212.0, 11.0, 1.14, 0.08, 1.0),
        v("bright", "Bright", 248.0, 13.0, 1.22, 0.0, 1.08),
        v("soft", "Soft", 182.0, 9.0, 1.08, 0.45, 0.88),
        v("quick", "Quick", 160.0, 12.0, 1.04, 0.05, 1.35),
    ]
}

/// The voice with this id.
pub fn voice(id: &str) -> Option<Voice> {
    voices().into_iter().find(|v| v.id == id)
}

/// Every syllable of Standard Mandarin, without tone, in pinyin. `ü` is written after n and l
/// only, as usual in pinyin.
pub const SYLLABLES: &str = "a ai an ang ao ba bai ban bang bao bei ben beng bi bian biao bie bin bing bo bu \
ca cai can cang cao ce cen ceng cha chai chan chang chao che chen cheng chi chong chou chu chua chuai chuan chuang chui chun chuo \
ci cong cou cu cuan cui cun cuo da dai dan dang dao de dei den deng di dia dian diao die ding diu dong dou du duan dui dun duo \
e ê ei en eng er fa fan fang fei fen feng fo fou fu ga gai gan gang gao ge gei gen geng gong gou gu gua guai guan guang gui gun guo \
ha hai han hang hao he hei hen heng hong hou hu hua huai huan huang hui hun huo ji jia jian jiang jiao jie jin jing jiong jiu ju juan jue jun \
ka kai kan kang kao ke kei ken keng kong kou ku kua kuai kuan kuang kui kun kuo la lai lan lang lao le lei leng li lia lian liang liao lie lin ling liu lo long lou lu luan lun luo lü lüan lüe \
ma mai man mang mao me mei men meng mi mian miao mie min ming miu mo mou mu na nai nan nang nao ne nei nen neng ni nian niang niao nie nin ning niu nong nou nu nuan nui nun nuo nü nüe \
o ou pa pai pan pang pao pei pen peng pi pia pian piao pie pin ping po pou pu qi qia qian qiang qiao qie qin qing qiong qiu qu quan que qun \
ran rang rao re ren reng ri rong rou ru rua ruan rui run ruo sa sai san sang sao se sei sen seng sha shai shan shang shao she shei shen sheng shi shou shu shua shuai shuan shuang shui shun shuo \
si song sou su suan sui sun suo ta tai tan tang tao te tei teng ti tian tiao tie ting tong tou tu tuan tui tun tuo \
wa wai wan wang wei wen weng wo wu xi xia xian xiang xiao xie xin xing xiong xiu xu xuan xue xun ya yai yan yang yao ye yi yin ying yo yong you yu yuan yue yun \
za zai zan zang zao ze zei zen zeng zha zhai zhan zhang zhao zhe zhei zhen zheng zhi zhong zhou zhu zhua zhuai zhuan zhuang zhui zhun zhuo \
zi zong zou zu zuan zui zun zuo m n ng hm hng";

// ---------------------------------------------------------------- reading pinyin

/// Splits a syllable into its initial and its full final: `"jiu"` is `("j", "iou")`, `"yu"` is
/// `("", "ü")`, `"shi"` is `("sh", "-r")` and `"si"` is `("s", "-z")`.
fn split(text: &str) -> Option<(&'static str, &'static str)> {
    let s: String = text
        .trim()
        .to_lowercase()
        .replace("u:", "ü")
        // The same letter written as u and a separate diaeresis, as some keyboards and files do.
        .replace("u\u{308}", "ü")
        .replace('v', "ü");
    match s.as_str() {
        "m" => return Some(("", "m")),
        "n" => return Some(("", "n")),
        "ng" => return Some(("", "ng")),
        "hm" => return Some(("h", "m")),
        "hng" => return Some(("h", "ng")),
        _ => {}
    }
    const INITIALS: [&str; 21] =
        ["zh", "ch", "sh", "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "r", "z", "c", "s"];
    let initial = INITIALS.into_iter().find(|i| s.starts_with(i)).unwrap_or("");
    let rest = &s[initial.len()..];
    let mut fin = match rest {
        "yi" | "wu" if initial.is_empty() => if rest == "yi" { "i" } else { "u" }.to_string(),
        _ if initial.is_empty() && rest.starts_with("yu") => rest.replacen("yu", "ü", 1),
        "you" | "yong" | "yin" | "ying" if initial.is_empty() => match rest {
            "you" => "iou",
            "yong" => "iong",
            "yin" => "in",
            _ => "ing",
        }
        .to_string(),
        _ if initial.is_empty() && rest.starts_with('y') => rest.replacen('y', "i", 1),
        "wei" | "wen" | "weng" if initial.is_empty() => rest.replacen('w', "u", 1),
        _ if initial.is_empty() && rest.starts_with('w') => rest.replacen('w', "u", 1),
        "iu" => "iou".into(),
        "ui" => "uei".into(),
        "un" if !matches!(initial, "j" | "q" | "x") => "uen".into(),
        "ue" => "üe".into(),
        _ => rest.to_string(),
    };
    if matches!(initial, "j" | "q" | "x") && fin.starts_with('u') {
        fin = fin.replacen('u', "ü", 1);
    }
    if fin == "i" {
        match initial {
            "z" | "c" | "s" => fin = "-z".into(),
            "zh" | "ch" | "sh" | "r" => fin = "-r".into(),
            _ => {}
        }
    }
    if fin == "o" && matches!(initial, "b" | "p" | "m" | "f") {
        fin = "uo".into();
    }
    const FINALS: [&str; 39] = [
        "a", "o", "e", "ê", "ai", "ei", "ao", "ou", "an", "en", "ang", "eng", "ong", "er", "i", "ia", "ie", "iao", "iou", "ian", "in",
        "iang", "ing", "iong", "io", "iai", "u", "ua", "uo", "uai", "uei", "uan", "uen", "uang", "ueng", "ü", "üe", "üan", "ün",
    ];
    let fin = FINALS.into_iter().chain(["-z", "-r"]).find(|f| *f == fin)?;
    Some((initial, fin))
}

/// True when [`say`] can speak this toneless pinyin syllable. `v` and `u:` are read as `ü`.
pub fn known(syllable: &str) -> bool {
    split(syllable).is_some()
}

// ---------------------------------------------------------------- targets

type Formants = [f32; 3];

const I: Formants = [279.0, 2240.0, 3168.0];
const U: Formants = [342.0, 701.0, 2800.0];
const Y: Formants = [280.0, 1992.0, 2331.0];
const O: Formants = [532.0, 817.0, 2949.0];
const E: Formants = [501.0, 1163.0, 2736.0];
const A: Formants = [795.0, 1168.0, 2945.0];
const Z: Formants = [355.0, 1410.0, 2702.0];
const R: Formants = [351.0, 1719.0, 2316.0];

/// The published first three formants (hertz, male speakers) of a simple final, before the
/// voice's `formant_scale`: a, o, e, i, u, ü, and `"-z"` and `"-r"` for the vowels of 資 and 知.
pub fn vowel_formants(fin: &str) -> Option<[f32; 3]> {
    Some(match fin {
        "a" => A,
        "o" => O,
        "e" => E,
        "i" => I,
        "u" => U,
        "ü" => Y,
        "-z" => Z,
        "-r" => R,
        _ => return None,
    })
}

// Targets inside longer finals, set by hand.
const A_FRONT: Formants = [760.0, 1380.0, 2700.0];
const A_BACK: Formants = [760.0, 1080.0, 2750.0];
const E_FRONT: Formants = [500.0, 1900.0, 2650.0];
const E_IAN: Formants = [590.0, 1800.0, 2650.0];
const E_MID: Formants = [510.0, 1420.0, 2650.0];
const E_BACK: Formants = [540.0, 1120.0, 2700.0];
const O_HIGH: Formants = [430.0, 780.0, 2700.0];
const END_I: Formants = [370.0, 2050.0, 2800.0];
const END_U: Formants = [420.0, 780.0, 2700.0];

#[derive(Clone, Copy, PartialEq)]
enum Nasal {
    M,
    N,
    Ng,
}

impl Nasal {
    /// Formants during the closure, then frequency of the mouth's zero and of its paired pole.
    fn murmur(self) -> (Formants, f32, f32) {
        match self {
            Nasal::M => ([290.0, 1150.0, 2250.0], 800.0, 1000.0),
            Nasal::N => ([290.0, 1650.0, 2600.0], 1450.0, 1900.0),
            Nasal::Ng => ([300.0, 950.0, 2350.0], 3000.0, 2700.0),
        }
    }
}

/// A final: targets as (share of the vowel part, formants), then the nasal that ends it.
fn rhyme(fin: &str) -> (Vec<(f32, Formants)>, Option<Nasal>) {
    use Nasal::{M, N, Ng};
    let (v, n): (&[(f32, Formants)], Option<Nasal>) = match fin {
        "a" => (&[(0.0, A)], None),
        "o" => (&[(0.0, O)], None),
        "e" => (&[(0.0, E)], None),
        "ê" => (&[(0.0, [705.0, 1789.0, 2656.0])], None),
        "ai" => (&[(0.0, A_FRONT), (0.3, A_FRONT), (0.85, END_I)], None),
        "ei" => (&[(0.0, E_FRONT), (0.25, E_FRONT), (0.85, END_I)], None),
        "ao" => (&[(0.0, A_BACK), (0.3, A_BACK), (0.9, END_U)], None),
        "ou" => (&[(0.0, [530.0, 900.0, 2750.0]), (0.3, [530.0, 900.0, 2750.0]), (0.9, END_U)], None),
        "an" => (&[(0.0, A_FRONT), (0.6, A_FRONT)], Some(N)),
        "en" => (&[(0.0, E_MID)], Some(N)),
        "ang" => (&[(0.0, A_BACK)], Some(Ng)),
        "eng" => (&[(0.0, E_BACK)], Some(Ng)),
        "ong" => (&[(0.0, O_HIGH)], Some(Ng)),
        "er" => (&[(0.0, [600.0, 1250.0, 2500.0]), (0.25, [600.0, 1250.0, 2400.0]), (0.8, [480.0, 1400.0, 1750.0])], None),
        "i" => (&[(0.0, I)], None),
        "ia" => (&[(0.0, I), (0.4, A), (1.0, A)], None),
        "ie" => (&[(0.0, I), (0.35, E_FRONT), (1.0, E_FRONT)], None),
        "iao" => (&[(0.0, I), (0.4, A_BACK), (0.55, A_BACK), (0.95, END_U)], None),
        "iou" => (&[(0.0, I), (0.45, [490.0, 950.0, 2700.0]), (0.95, END_U)], None),
        "ian" => (&[(0.0, I), (0.45, E_IAN), (0.8, E_IAN)], Some(N)),
        "in" => (&[(0.0, I)], Some(N)),
        "iang" => (&[(0.0, I), (0.45, A_BACK)], Some(Ng)),
        // A short central vowel comes between i and ng.
        "ing" => (&[(0.0, I), (0.35, I), (0.85, [420.0, 1500.0, 2650.0])], Some(Ng)),
        "iong" => (&[(0.0, Y), (0.45, O_HIGH)], Some(Ng)),
        "io" => (&[(0.0, I), (0.4, O), (1.0, O)], None),
        "iai" => (&[(0.0, I), (0.35, A_FRONT), (0.5, A_FRONT), (0.95, END_I)], None),
        "u" => (&[(0.0, U)], None),
        "ua" => (&[(0.0, U), (0.35, A), (1.0, A)], None),
        "uo" => (&[(0.0, U), (0.35, O), (1.0, O)], None),
        "uai" => (&[(0.0, U), (0.35, A_FRONT), (0.5, A_FRONT), (0.95, END_I)], None),
        "uei" => (&[(0.0, U), (0.4, E_FRONT), (0.9, END_I)], None),
        "uan" => (&[(0.0, U), (0.4, A_FRONT), (0.8, A_FRONT)], Some(N)),
        "uen" => (&[(0.0, U), (0.5, E_MID)], Some(N)),
        "uang" => (&[(0.0, U), (0.4, A_BACK)], Some(Ng)),
        "ueng" => (&[(0.0, U), (0.45, E_BACK)], Some(Ng)),
        "ü" => (&[(0.0, Y)], None),
        "üe" => (&[(0.0, Y), (0.35, E_FRONT), (1.0, E_FRONT)], None),
        "üan" => (&[(0.0, Y), (0.45, [640.0, 1650.0, 2600.0]), (0.8, [640.0, 1650.0, 2600.0])], Some(N)),
        "ün" => (&[(0.0, Y)], Some(N)),
        "-z" => (&[(0.0, Z)], None),
        "-r" => (&[(0.0, R)], None),
        "m" => (&[(0.0, M.murmur().0)], Some(M)),
        "n" => (&[(0.0, N.murmur().0)], Some(N)),
        _ => (&[(0.0, Ng.murmur().0)], Some(Ng)),
    };
    (v.to_vec(), n)
}

/// How an initial is made.
#[derive(Clone, Copy, PartialEq)]
enum Manner {
    /// Closure, then a burst.
    Stop,
    /// Closure, then friction.
    Affricate,
    Fricative,
    /// Voiced from start to end: m, n, l, r.
    Sonorant(Option<Nasal>),
    /// No initial: a short dip in loudness separates the syllable from the one before.
    None,
}

/// Noise bands as (centre, q, gain). Each band is filtered twice for steeper sides.
type Bands = &'static [(f32, f32, f32)];

const BAND_S: Bands = &[(7200.0, 2.0, 1.0)];
const BAND_SH: Bands = &[(3300.0, 2.2, 1.0), (5400.0, 2.5, 0.3)];
const BAND_X: Bands = &[(5200.0, 2.4, 1.0), (7200.0, 2.5, 0.25)];
const BAND_F: Bands = &[(6000.0, 0.5, 1.0), (1400.0, 0.7, 0.3)];
const BAND_B: Bands = &[(900.0, 0.6, 1.0)];
const BAND_D: Bands = &[(4200.0, 0.9, 1.0)];
const BAND_G_FRONT: Bands = &[(2400.0, 2.0, 1.0)];
const BAND_G_BACK: Bands = &[(1300.0, 2.0, 1.0)];

struct Initial {
    manner: Manner,
    /// Where the formants seem to come from.
    locus: Formants,
    /// Share of the way from the locus to the vowel that is already covered when voicing starts.
    reach: f32,
    /// Length of the friction, the burst or the voiced hold, in seconds.
    hold: f32,
    /// Length of the breath noise before voicing starts, in seconds.
    breath: f32,
    bands: Bands,
    /// Level of the noise beside the vowel.
    loud: f32,
}

fn initial(name: &str, first: Formants) -> Initial {
    let i = |manner, locus, reach, hold, breath, bands, loud| Initial { manner, locus, reach, hold, breath, bands, loud };
    let front = first[1] > 1500.0;
    let lips: Formants = [250.0, 800.0, 2300.0];
    let ridge: Formants = [270.0, 1750.0, 2750.0];
    let teeth: Formants = [300.0, 1450.0, 2700.0];
    let curl: Formants = [320.0, 1700.0, 2200.0];
    let palate: Formants = [270.0, 2250.0, 3000.0];
    // The back of the tongue closes near the vowel's own second formant.
    let velum: Formants = [280.0, (first[1] * 1.15).clamp(850.0, 2300.0), (first[2] * 0.9).max(2000.0)];
    let k_band = if front { BAND_G_FRONT } else { BAND_G_BACK };
    match name {
        "b" => i(Manner::Stop, lips, 0.5, 0.008, 0.004, BAND_B, 0.25),
        "p" => i(Manner::Stop, lips, 0.6, 0.010, 0.070, BAND_B, 0.35),
        "m" => i(Manner::Sonorant(Some(Nasal::M)), lips, 0.5, 0.075, 0.0, &[], 0.0),
        "f" => i(Manner::Fricative, lips, 0.5, 0.105, 0.0, BAND_F, 0.10),
        "d" => i(Manner::Stop, ridge, 0.45, 0.008, 0.006, BAND_D, 0.28),
        "t" => i(Manner::Stop, ridge, 0.55, 0.012, 0.070, BAND_D, 0.40),
        "n" => i(Manner::Sonorant(Some(Nasal::N)), ridge, 0.45, 0.075, 0.0, &[], 0.0),
        "l" => i(Manner::Sonorant(None), [340.0, 1300.0, 2800.0], 0.3, 0.065, 0.0, &[], 0.0),
        "g" => i(Manner::Stop, velum, 0.45, 0.014, 0.010, k_band, 0.28),
        "k" => i(Manner::Stop, velum, 0.55, 0.018, 0.075, k_band, 0.38),
        "h" => i(Manner::Fricative, velum, 0.7, 0.095, 0.095, k_band, 0.10),
        "j" => i(Manner::Affricate, palate, 0.4, 0.045, 0.0, BAND_X, 0.28),
        "q" => i(Manner::Affricate, palate, 0.5, 0.075, 0.045, BAND_X, 0.32),
        "x" => i(Manner::Fricative, palate, 0.4, 0.125, 0.0, BAND_X, 0.28),
        "zh" => i(Manner::Affricate, curl, 0.4, 0.040, 0.0, BAND_SH, 0.28),
        "ch" => i(Manner::Affricate, curl, 0.5, 0.075, 0.045, BAND_SH, 0.32),
        "sh" => i(Manner::Fricative, curl, 0.4, 0.125, 0.0, BAND_SH, 0.30),
        "r" => i(Manner::Sonorant(None), [330.0, 1500.0, 1950.0], 0.25, 0.070, 0.0, BAND_SH, 0.035),
        "z" => i(Manner::Affricate, teeth, 0.4, 0.045, 0.0, BAND_S, 0.26),
        "c" => i(Manner::Affricate, teeth, 0.5, 0.080, 0.045, BAND_S, 0.30),
        "s" => i(Manner::Fricative, teeth, 0.4, 0.125, 0.0, BAND_S, 0.28),
        _ => i(Manner::None, first, 1.0, 0.03, 0.0, &[], 0.0),
    }
}

// ---------------------------------------------------------------- time plan

/// A value that moves in straight lines between points in time.
#[derive(Default)]
struct Track {
    pts: Vec<(f32, f32)>,
    at: usize,
}

impl Track {
    /// Adds a point. Time never goes back: an earlier time is moved up to the last one.
    fn to(&mut self, t: f32, v: f32) {
        let t = self.pts.last().map_or(t, |p| t.max(p.0));
        self.pts.push((t, v));
    }
    /// Value at `t`. Calls must come in time order.
    fn get(&mut self, t: f32) -> f32 {
        while self.at + 1 < self.pts.len() && self.pts[self.at + 1].0 <= t {
            self.at += 1;
        }
        match (self.pts.get(self.at), self.pts.get(self.at + 1)) {
            (Some(a), Some(b)) if t > a.0 => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0).max(1e-6),
            (Some(a), _) => a.1,
            _ => 0.0,
        }
    }
}

/// A stretch of shaped noise outside the formant chain.
struct Hiss {
    start: f32,
    end: f32,
    rise: f32,
    fall: f32,
    bands: Bands,
    loud: f32,
}

#[derive(Default)]
struct Plan {
    /// Semitones from the voice's base pitch.
    pitch: Track,
    f: [Track; 3],
    /// 1 while the nose is open and the mouth is closed, 0 while the nose is shut.
    nose: Track,
    zero: Track,
    pole: Track,
    voice: Track,
    breath: Track,
    hiss: Vec<Hiss>,
    end: f32,
}

impl Plan {
    fn formants(&mut self, t: f32, f: Formants) {
        for (tr, v) in self.f.iter_mut().zip(f) {
            tr.to(t, v);
        }
    }
}

fn blend(a: Formants, b: Formants, x: f32) -> Formants {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * x)
}

/// Formants at a share `x` of the vowel part.
fn along(v: &[(f32, Formants)], x: f32) -> Formants {
    for w in v.windows(2) {
        if x < w[1].0 {
            return blend(w[0].1, w[1].1, ((x - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0));
        }
    }
    v.last().map_or(E, |p| p.1)
}

/// Frequency where the mouth's zero and pole wait, cancelling each other, while the nose is shut.
const REST: f32 = 1600.0;

fn plan(sy: &[(&'static str, &'static str, u8)], v: &Voice) -> Plan {
    let mut p = Plan::default();
    let speed = v.speed;
    let tones: Vec<u8> = sy.iter().map(|s| s.2).collect();
    let model = contour::word(&tones);
    let count = sy.len();
    let mut t = 0.012;
    for (i, (ini, fin, tone)) in sy.iter().enumerate() {
        let (targets, coda) = rhyme(fin);
        let first = targets[0].1;
        let c = initial(ini, first);
        let last = i + 1 == count;
        let neutral = model[i].neutral;

        let full = if last { 0.33 } else { 0.22 };
        let len = match tone {
            _ if neutral => 0.13,
            3 if last => full * 1.3,
            4 => full * 0.88,
            _ => full,
        };
        // Nasal endings need a little more time for the murmur.
        let len = if coda.is_some() && !neutral { len + 0.03 } else { len } / speed;
        // Consonants shorten less than vowels in fast speech.
        let squeeze = speed.sqrt();
        let hold = if neutral { c.hold * 0.75 } else { c.hold } / squeeze;
        let puff = if neutral { c.breath * 0.7 } else { c.breath } / squeeze;

        let onset = blend(c.locus, first, c.reach);
        let t0 = t;
        // `go` is the moment the voice of the vowel starts.
        let go = match c.manner {
            Manner::Stop | Manner::Affricate => {
                let shut = if i == 0 { 0.0 } else { 0.05 / squeeze };
                let open = t0 + shut;
                if c.manner == Manner::Stop {
                    p.hiss.push(Hiss { start: open, end: open + hold, rise: 0.001, fall: hold * 0.8, bands: c.bands, loud: c.loud });
                } else {
                    p.hiss.push(Hiss { start: open, end: open + hold, rise: 0.004, fall: hold * 0.35, bands: c.bands, loud: c.loud });
                }
                p.voice.to(t0, 0.0);
                p.breath.to(open + hold * 0.5, 0.0);
                p.formants(open, blend(c.locus, first, c.reach * 0.6));
                let go = open + hold + puff;
                if puff > 0.02 {
                    p.breath.to(open + hold, 1.0);
                    p.breath.to(go - 0.01, 0.8);
                    p.breath.to(go + 0.015, 0.0);
                }
                p.voice.to(go, 0.0);
                p.voice.to(go + 0.012, 1.0);
                go
            }
            Manner::Fricative => {
                let go = t0 + hold;
                p.hiss.push(Hiss { start: t0, end: go + 0.008, rise: hold * 0.4, fall: 0.025, bands: c.bands, loud: c.loud });
                p.formants(t0, blend(c.locus, first, c.reach * 0.6));
                p.voice.to(t0, 0.0);
                p.voice.to(go - 0.005, 0.0);
                p.voice.to(go + 0.015, 1.0);
                if puff > 0.0 {
                    p.breath.to(t0, 0.0);
                    p.breath.to(t0 + 0.03, 0.8);
                    p.breath.to(go - 0.01, 0.9);
                    p.breath.to(go + 0.015, 0.0);
                }
                go
            }
            Manner::Sonorant(nose) => {
                let go = t0 + hold;
                let (f, level) = match nose {
                    Some(n) => {
                        let (f, z, q) = n.murmur();
                        p.nose.to(t0, if i == 0 { 1.0 } else { 0.0 });
                        p.nose.to(t0 + 0.015, 1.0);
                        p.nose.to(go - 0.005, 1.0);
                        p.nose.to(go + 0.015, 0.25);
                        p.nose.to(go + 0.06, 0.0);
                        for (tr, v) in [(&mut p.zero, z), (&mut p.pole, q)] {
                            tr.to(t0, if i == 0 { v } else { REST });
                            tr.to(t0 + 0.015, v);
                            tr.to(go - 0.005, v);
                            tr.to(go + 0.015, REST);
                        }
                        (f, 0.55)
                    }
                    None => (c.locus, 0.5),
                };
                if !c.bands.is_empty() {
                    p.hiss.push(Hiss { start: t0, end: go, rise: 0.02, fall: 0.03, bands: c.bands, loud: c.loud });
                }
                p.formants(t0 + if i == 0 { 0.0 } else { 0.015 }, f);
                p.formants(go - 0.01, f);
                p.voice.to(t0, if i == 0 { 0.0 } else { level });
                p.voice.to(t0 + 0.02, level);
                p.voice.to(go - 0.005, level);
                p.voice.to(go + 0.012, 1.0);
                go
            }
            Manner::None => {
                if i == 0 {
                    p.voice.to(t0, 0.0);
                    p.voice.to(t0 + 0.025, 1.0);
                    t0
                } else {
                    let go = t0 + hold;
                    p.voice.to(t0 + hold * 0.5, 0.25);
                    p.voice.to(go + 0.01, 1.0);
                    go
                }
            }
        };
        let end = go + len;

        // Formants: from the consonant into the vowel, then through the targets.
        let syllabic = matches!(*fin, "m" | "n" | "ng");
        let vowel_end = match coda {
            Some(_) if syllabic => go,
            Some(_) => go + len * 0.62,
            None => end,
        };
        let open = vowel_end - go;
        let settle = (0.045 / squeeze).min(open * 0.4);
        if i == 0 && c.manner == Manner::None {
            p.formants(go, first);
        } else {
            p.formants(go, onset);
            if open > 0.0 {
                p.formants(go + settle, along(&targets, settle / open));
            }
        }
        for (x, f) in &targets {
            if x * open > settle {
                p.formants(go + x * open, *f);
            }
        }
        let tail = targets[targets.len() - 1].1;
        if let Some(n) = coda {
            let (f, z, q) = n.murmur();
            // The mouth closes over 50 ms while the nose opens.
            let close = if syllabic { go + 0.02 } else { vowel_end + (0.05 / squeeze).min(len * 0.2) };
            let before = if syllabic { go } else { go + open * 0.55 };
            p.nose.to(before, 0.0);
            p.nose.to(vowel_end, if syllabic { 0.0 } else { 0.35 });
            p.nose.to(close, 1.0);
            p.nose.to(end, 1.0);
            p.nose.to(end + 0.02, 0.0);
            for (tr, v) in [(&mut p.zero, z), (&mut p.pole, q)] {
                tr.to(before.max(vowel_end - 0.02), REST);
                tr.to(close, v);
                tr.to(end, v);
                tr.to(end + 0.02, REST);
            }
            p.formants(vowel_end - 0.01, blend(tail, f, 0.15));
            p.formants(close, f);
            p.formants(end, f);
            p.voice.to(vowel_end, 0.95);
            p.voice.to(close, 0.6);
        } else {
            p.formants(end - 0.01, tail);
        }

        // Pitch: the tone lies on the part after the initial.
        let s = &model[i];
        for [x, y] in &s.pts {
            let x = (x - s.start) / (s.end - s.start);
            // The last bit of the syllable is fading out, so the shape is complete just before it.
            p.pitch.to(go + x * (len - 0.02), (y - 3.0) / 4.0 * v.range_semitones);
        }

        // Loudness at the end of the syllable.
        let level = if neutral { 0.7 } else { 0.9 };
        let level = if coda.is_some() { level * 0.65 } else { level };
        let next = sy.get(i + 1).map(|n| initial(n.0, E).manner);
        match next {
            None => {
                p.voice.to(end - (0.07 / squeeze).min(len * 0.4), level);
                p.voice.to(end, 0.0);
            }
            Some(Manner::Sonorant(_) | Manner::None) => p.voice.to(end, level),
            Some(_) => {
                p.voice.to(end - 0.02, level);
                p.voice.to(end, 0.0);
            }
        }
        t = end;
    }
    p.end = t + 0.012;
    p
}

// ---------------------------------------------------------------- sound

/// Formants above the third and fixed higher poles, as (hertz, bandwidth). The fixed poles
/// stand for the many higher resonances of a real mouth; without them the sound is dull.
const UPPER: [(f32, f32); 5] = [(3650.0, 220.0), (4500.0, 280.0), (5600.0, 450.0), (6700.0, 600.0), (7900.0, 800.0)];
const NOSE_HZ: f32 = 270.0;

/// The chain of resonators that the voice and the breath go through.
#[derive(Default)]
struct Chain {
    f: [Pole; 3],
    upper: [Pole; 5],
    used: usize,
    nose_pole: Pole,
    nose_zero: Zero,
    mouth_pole: Pole,
    mouth_zero: Zero,
}

impl Chain {
    fn run(&mut self, x: f32) -> f32 {
        let mut y = self.nose_pole.run(self.nose_zero.run(x));
        y = self.mouth_pole.run(self.mouth_zero.run(y));
        for p in self.f.iter_mut().chain(&mut self.upper[..self.used]) {
            y = p.run(y);
        }
        y
    }
}

/// Glottal pulse source. The output is the change in air flow, which already includes the
/// effect of sound leaving the mouth.
struct Glottis {
    /// Position in the current period, 0 to 1.
    phase: f32,
    step: f32,
    strength: f32,
    /// Share of the period in which the vocal folds are open.
    open: f32,
    tilt: f32,
    last: f32,
}

impl Glottis {
    fn run(&mut self, hz: f32, rate: f32, rng: &mut Rng) -> f32 {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            // About 0.5 percent jitter and 4 percent shimmer, as in a healthy voice.
            self.step = hz * (1.0 + 0.005 * rng.gauss()) / rate;
            self.strength = 1.0 + 0.04 * rng.gauss();
        }
        let x = self.phase / self.open;
        let g = if x < 1.0 { self.strength * (2.0 * x - 3.0 * x * x) } else { 0.0 };
        self.last += self.tilt * (g - self.last);
        self.last
    }
    fn is_open(&self) -> bool {
        self.phase < self.open
    }
}

/// Band-limited noise with an RMS level of 1.
fn shaped_noise(n: usize, bands: Bands, scale: f32, rate: f32, rng: &mut Rng) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    for (hz, q, gain) in bands {
        let hz = (hz * scale).min(rate * 0.42);
        let mut f = [Biquad::band(hz, *q, rate); 2];
        // The filters need a moment to settle before their output is used.
        for i in 0..n + 200 {
            let x = rng.uni();
            let y = f.iter_mut().fold(x, |x, f| f.run(x));
            if i >= 200 {
                out[i - 200] += gain * y;
            }
        }
    }
    let r = rms(&out).max(1e-9);
    out.iter_mut().for_each(|x| *x /= r);
    out
}

/// Samples between two updates of the filters, in seconds.
const TICK: f32 = 0.001;

/// Speaks a word. Each syllable is toneless pinyin with a tone: 1 to 4, or 5 for neutral.
/// Tones are the tones as spoken, after sandhi. The result is mono at `rate`, with a peak of
/// 0.8 and silent ends. The same input always gives the same samples.
///
/// A syllable that [`known`] refuses is left out, and if none is left the result is empty.
/// Use a rate of 22050 Hz or more: the friction of s lies above 6000 Hz. A rate outside 8000 to
/// 192000 Hz is moved to the nearest limit.
pub fn say(syllables: &[(&str, u8)], v: &Voice, rate: f32) -> Vec<f32> {
    let rate = safe_rate(rate);
    let sy: Vec<(&'static str, &'static str, u8)> = syllables.iter().filter_map(|(s, t)| split(s).map(|(i, f)| (i, f, *t))).collect();
    if sy.is_empty() {
        return Vec::new();
    }
    let seed = syllables
        .iter()
        .flat_map(|(s, t)| s.bytes().chain([*t]))
        .chain(v.id.bytes())
        .fold(2_166_136_261u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619));
    let mut rng = Rng::new(seed);
    // A voice can also be built by the caller, so its numbers are limited to what can be spoken.
    let limit = |x: f32, lo: f32, hi: f32, other: f32| {
        if x.is_finite() { x.clamp(lo, hi) } else { other }
    };
    let v = &Voice {
        base_hz: limit(v.base_hz, 60.0, 500.0, 138.0),
        range_semitones: limit(v.range_semitones, 0.0, 24.0, 11.0),
        formant_scale: limit(v.formant_scale, 0.6, 1.6, 1.0),
        breath: limit(v.breath, 0.0, 1.0, 0.0),
        speed: limit(v.speed, 0.4, 2.5, 1.0),
        ..*v
    };
    let mut p = plan(&sy, v);
    let (breath, scale) = (v.breath, v.formant_scale);
    let n = (p.end * rate) as usize;
    let tick = ((TICK * rate) as usize).max(1);

    let mut chain = Chain::default();
    for (pole, (hz, bw)) in chain.upper.iter_mut().zip(UPPER) {
        if hz * scale < rate * 0.45 {
            pole.set(hz * scale, bw, rate);
            chain.used += 1;
        }
    }
    chain.nose_pole.set(NOSE_HZ, 100.0, rate);
    // A breathy voice has rounder pulses, which have weaker high harmonics.
    let corner = 5200.0 - 3800.0 * breath.sqrt();
    let mut glottis = Glottis {
        phase: 0.0,
        step: v.base_hz / rate,
        strength: 1.0,
        open: 0.55 + 0.25 * breath,
        tilt: 1.0 - (-std::f32::consts::TAU * corner / rate).exp(),
        last: 0.0,
    };

    let mut out = Vec::with_capacity(n);
    let (mut hz, mut voice, mut puff) = (v.base_hz, 0.0f32, 0.0f32);
    for i in 0..n {
        if i % tick == 0 {
            let t = i as f32 / rate;
            hz = (v.base_hz * (p.pitch.get(t) / 12.0).exp2()).clamp(40.0, 800.0);
            (voice, puff) = (p.voice.get(t).max(0.0), p.breath.get(t).max(0.0));
            let nose = p.nose.get(t).clamp(0.0, 1.0);
            // The open glottis and the open nose both absorb sound and widen the resonances.
            let widen = 1.0 + 1.2 * nose + 2.0 * puff;
            for (k, (pole, bw)) in chain.f.iter_mut().zip([65.0, 90.0, 140.0]).enumerate() {
                let f = (p.f[k].get(t) * scale).clamp(150.0, rate * 0.45);
                pole.set(f, bw * widen, rate);
            }
            chain.nose_zero.set(NOSE_HZ + 190.0 * nose, 100.0, rate);
            let (z, q) = if p.zero.pts.is_empty() { (REST, REST) } else { (p.zero.get(t), p.pole.get(t)) };
            chain.mouth_zero.set(z * scale, 150.0, rate);
            chain.mouth_pole.set(q * scale, 150.0, rate);
        }
        let pulse = glottis.run(hz, rate, &mut rng);
        let air = rng.uni();
        // In voiced sound the breath noise comes mostly while the vocal folds are apart.
        let leak = voice * breath * if glottis.is_open() { 0.30 } else { 0.10 };
        out.push(chain.run(voice * pulse + air * (leak + 0.22 * puff)));
    }

    // The noise levels are set beside the level of the vowels, whatever the formants made of it.
    let frame = (0.02 * rate) as usize;
    let vowel = out.chunks(frame.max(1)).map(rms).fold(0.0f32, f32::max).max(1e-6);
    // Friction depends on the small space in front of the tongue, which varies less than the whole mouth.
    let front = scale.sqrt();
    for h in &p.hiss {
        let (a, b) = ((h.start * rate) as usize, ((h.end * rate) as usize).min(n));
        if a >= b {
            continue;
        }
        let noise = shaped_noise(b - a, h.bands, front, rate, &mut rng);
        let len = h.end - h.start;
        for (k, x) in noise.iter().enumerate() {
            let t = k as f32 / rate;
            let env = (t / h.rise.max(1e-4)).min((len - t) / h.fall.max(1e-4)).clamp(0.0, 1.0);
            out[a + k] += x * env * h.loud * vowel * 1.6;
        }
    }

    let mut hp = Biquad::high(45.0, rate);
    out.iter_mut().for_each(|x| *x = hp.run(*x));
    fade(&mut out, (0.006 * rate) as usize);
    set_peak(&mut out, 0.8);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_spelling_rules() {
        for (s, want) in [
            ("jiu", ("j", "iou")),
            ("xu", ("x", "ü")),
            ("quan", ("q", "üan")),
            ("jun", ("j", "ün")),
            ("xue", ("x", "üe")),
            ("lüe", ("l", "üe")),
            ("lve", ("l", "üe")),
            ("nu:", ("n", "ü")),
            ("nu\u{308}", ("n", "ü")),
            ("dia", ("d", "ia")),
            ("lüan", ("l", "üan")),
            ("nu", ("n", "u")),
            ("yu", ("", "ü")),
            ("yuan", ("", "üan")),
            ("yun", ("", "ün")),
            ("yue", ("", "üe")),
            ("you", ("", "iou")),
            ("yong", ("", "iong")),
            ("ye", ("", "ie")),
            ("yan", ("", "ian")),
            ("wei", ("", "uei")),
            ("wen", ("", "uen")),
            ("weng", ("", "ueng")),
            ("wu", ("", "u")),
            ("dun", ("d", "uen")),
            ("gui", ("g", "uei")),
            ("shi", ("sh", "-r")),
            ("ri", ("r", "-r")),
            ("ci", ("c", "-z")),
            ("bo", ("b", "uo")),
            ("er", ("", "er")),
            ("ng", ("", "ng")),
            ("Zhong", ("zh", "ong")),
        ] {
            assert_eq!(split(s), Some(want), "{s}");
        }
        for s in ["", "xyz", "mā", "blah", "vv", "字", "iu1"] {
            assert!(!known(s), "{s}");
        }
    }

    #[test]
    fn the_list_is_complete_and_readable() {
        let all: Vec<&str> = SYLLABLES.split_whitespace().collect();
        assert!(all.len() > 405, "{}", all.len());
        let mut seen = std::collections::BTreeSet::new();
        for s in &all {
            assert!(known(s), "{s}");
            assert!(seen.insert(s), "{s} is listed twice");
        }
        // Every initial and every final occurs.
        let parts: Vec<_> = all.iter().filter_map(|s| split(s)).collect();
        assert_eq!(parts.iter().map(|p| p.0).collect::<std::collections::BTreeSet<_>>().len(), 22);
        assert_eq!(parts.iter().map(|p| p.1).collect::<std::collections::BTreeSet<_>>().len(), 44);
    }

    #[test]
    fn tracks_move_in_straight_lines() {
        let mut t = Track::default();
        t.to(1.0, 10.0);
        t.to(2.0, 20.0);
        t.to(1.5, 30.0);
        assert_eq!(t.get(0.0), 10.0);
        assert_eq!(t.get(1.5), 15.0);
        assert_eq!(t.get(3.0), 30.0);
    }
}
