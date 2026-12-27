//! 中核のキーボード。割り当ては Xvfb (evdev の us 配列) の GetKeyboardMapping と GetModifierMapping が答える値。

mod table;

pub(crate) use self::table::symbols;
use flux_rs::attrs::spec;

/// 一番小さいキーの番号。
pub(crate) const FIRST: u8 = 8;
/// 一つのキーの持つ記号の数。
pub(crate) const PER_KEY: u8 = 7;
/// 左の Shift のキー。
pub(crate) const SHIFT: u8 = 50;
/// 一つの修飾の持つキーの数。
pub(crate) const PER_MODIFIER: u8 = 4;

/// 8 種類の修飾のキー ([`PER_MODIFIER`] 個ずつ、無い所は 0)。
pub(crate) const MODIFIERS: [u8; 32] = [
    50, 62, 0, 0, 66, 0, 0, 0, 37, 105, 0, 0, 64, 108, 204, 205, 77, 0, 0, 0, 203, 0, 0, 0, 133, 134, 206, 207, 92, 0, 0, 0,
];

/// 空白から `~` までの文字を打つキーと、Shift を押すか。
const PRINTABLE: [(u8, bool); 95] = [
    (65, false),
    (10, true),
    (48, true),
    (12, true),
    (13, true),
    (14, true),
    (16, true),
    (48, false),
    (187, false),
    (188, false),
    (17, true),
    (21, true),
    (59, false),
    (20, false),
    (60, false),
    (61, false),
    (19, false),
    (10, false),
    (11, false),
    (12, false),
    (13, false),
    (14, false),
    (15, false),
    (16, false),
    (17, false),
    (18, false),
    (47, true),
    (47, false),
    (94, false),
    (21, false),
    (60, true),
    (61, true),
    (11, true),
    (38, true),
    (56, true),
    (54, true),
    (40, true),
    (26, true),
    (41, true),
    (42, true),
    (43, true),
    (31, true),
    (44, true),
    (45, true),
    (46, true),
    (58, true),
    (57, true),
    (32, true),
    (33, true),
    (24, true),
    (27, true),
    (39, true),
    (28, true),
    (30, true),
    (55, true),
    (25, true),
    (53, true),
    (29, true),
    (52, true),
    (34, false),
    (51, false),
    (35, false),
    (15, true),
    (20, true),
    (49, false),
    (38, false),
    (56, false),
    (54, false),
    (40, false),
    (26, false),
    (41, false),
    (42, false),
    (43, false),
    (31, false),
    (44, false),
    (45, false),
    (46, false),
    (58, false),
    (57, false),
    (32, false),
    (33, false),
    (24, false),
    (27, false),
    (39, false),
    (28, false),
    (30, false),
    (55, false),
    (25, false),
    (53, false),
    (29, false),
    (52, false),
    (34, true),
    (51, true),
    (35, true),
    (49, true),
];

/// 一つの文字を打つ打鍵。打てる文字の打鍵しか作れない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    code: u8,
    shifted: bool,
}

impl Stroke {
    /// ASCII の印字できる文字 (空白を含む) を打つ打鍵。他の文字は `None`。
    #[must_use]
    #[spec(fn(u8) -> Option<Stroke>)]
    pub fn typing(letter: u8) -> Option<Stroke> {
        let at = usize::from(letter.checked_sub(b' ')?);
        PRINTABLE.get(at).map(|&(code, shifted)| Stroke { code, shifted })
    }

    /// 押すキーの番号。
    #[must_use]
    pub const fn code(self) -> u8 {
        self.code
    }

    /// Shift を押しながら打つか。
    #[must_use]
    pub const fn shifted(self) -> bool {
        self.shifted
    }
}
