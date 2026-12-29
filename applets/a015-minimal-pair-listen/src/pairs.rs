#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tone,
    First,
    Rest,
}

pub struct Pair {
    pub kind: Kind,
    pub words: [&'static str; 2],
    pub tip: &'static str,
    pub not_by: &'static str,
}

const fn pair(kind: Kind, a: &'static str, b: &'static str, tip: &'static str) -> Pair {
    Pair { kind, words: [a, b], tip, not_by: "" }
}
const fn tones(a: &'static str, b: &'static str, not_by: &'static str) -> Pair {
    Pair { kind: Kind::Tone, words: [a, b], tip: "", not_by }
}

const TAIWAN: &str = "The tongue is behind the teeth for s and curls back for sh. In Taiwan many people say both alike.";
const STOP_S: &str = "z holds the air back for a moment. s lets it flow.";
const STOP_SH: &str = "zh holds the air back for a moment. sh lets it flow.";
const STOP_X: &str = "j holds the air back for a moment. x lets it flow.";

pub const PAIRS: [Pair; 40] = [
    tones("湯", "糖", ""),
    tones("書", "樹", ""),
    tones("魚", "雨", ""),
    tones("買", "賣", "星野"),
    tones("燈", "等", ""),
    tones("碗", "玩", ""),
    tones("喝", "河", ""),
    tones("新", "信", ""),
    tones("菜", "才", ""),
    tones("十", "是", "星野"),
    tones("想", "像", ""),
    tones("煮", "住", ""),
    tones("有", "又", "白龍"),
    tones("教", "腳", "星野"),
    tones("眼睛", "眼鏡", ""),
    tones("水餃", "睡覺", "星野"),
    pair(Kind::First, "四", "是", TAIWAN),
    pair(Kind::First, "字", "四", STOP_S),
    pair(Kind::First, "菜", "在", "c comes with a puff of air. z comes without."),
    pair(Kind::First, "找", "少", STOP_SH),
    pair(Kind::First, "住", "樹", STOP_SH),
    pair(Kind::First, "近", "信", STOP_X),
    pair(Kind::First, "腳", "小", STOP_X),
    pair(Kind::First, "貴", "會", "g holds the air back for a moment. h is a rough breath."),
    pair(Kind::First, "等", "冷", "d holds the air back for a moment. l lets the voice pass."),
    Pair {
        kind: Kind::Rest,
        words: ["飯", "放"],
        tip: "an ends with the tongue at the teeth. ang ends at the back of the mouth.",
        not_by: "星野 白龍",
    },
    pair(Kind::Rest, "下雨", "下午", "yu has round lips and the tongue in front. wu has the tongue at the back."),
    pair(Kind::Rest, "雨", "有", "yu stays the same to the end. you moves from ee to oh."),
    pair(Kind::Rest, "浴室", "夜市", "yu has round lips. ye has flat lips and opens."),
    pair(Kind::Rest, "午餐", "晚餐", "wu keeps the lips round. wan opens and ends in n."),
    pair(Kind::Rest, "床", "長", "chuang starts with round lips. chang opens at once."),
    pair(Kind::Rest, "麵", "慢", "mian sounds like mi-en. man has a wide a."),
    pair(Kind::Rest, "書", "說", "shu keeps the lips round. shuo opens at the end."),
    pair(Kind::Rest, "是", "樹", "shi has flat lips. shu has round lips."),
    pair(Kind::Rest, "紙", "煮", "zhi has flat lips. zhu has round lips."),
    pair(Kind::Rest, "寫", "洗", "xie opens at the end. xi stays the same."),
    pair(Kind::Rest, "借", "舊", "jie ends open. jiu ends with round lips."),
    pair(Kind::Rest, "騎", "錢", "qi stays the same. qian opens and ends in n."),
    pair(Kind::Rest, "丟", "多", "diu starts with ee. duo starts with round lips."),
    pair(Kind::Rest, "褲子", "筷子", "ku keeps the lips round. kuai opens and ends in ee."),
];

pub fn about_tones(a: u8, b: u8) -> &'static str {
    match (a.min(b), a.max(b)) {
        (1, 2) => "Tone 1 stays high. Tone 2 climbs.",
        (1, 3) => "Tone 1 stays high. Tone 3 stays low.",
        (1, 4) => "Tone 1 stays high. Tone 4 falls.",
        (2, 3) => "Tone 2 climbs. Tone 3 stays low first.",
        (2, 4) => "Tone 2 climbs. Tone 4 falls.",
        (3, 4) => "Tone 3 stays low. Tone 4 falls from the top.",
        _ => "",
    }
}
