//! 中核の字形 `fixed` (-Misc-Fixed-Medium-R-SemiCondensed--13-120-75-75-C-60-ISO8859-1) の寸法と性質。パブリックドメインの
//! 字形で、値は Xvfb の `QueryFont` の返事を写したもの (tests/xvfb.rs が同じ返事になることを確かめる)。

use sake_num::{Absent, OrAbsent as _};

/// サーバーの持つ字形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    /// 6x13 の `fixed`。
    Fixed,
    /// カーソルの形を字にした `cursor`。
    Cursor,
}

impl Face {
    /// 字の番号の数。
    pub(crate) const fn glyphs(self) -> u16 {
        match self {
            Face::Fixed => 256,
            Face::Cursor => 154,
        }
    }
}

/// 字形の名前。`OpenFont` と `ListFonts` はこの並びから探す。
pub(crate) const NAMES: [(&str, Face); 4] = [
    ("-misc-fixed-medium-r-semicondensed--13-120-75-75-c-60-iso8859-1", Face::Fixed),
    ("6x13", Face::Fixed),
    ("cursor", Face::Cursor),
    ("fixed", Face::Fixed),
];

/// 名前の型 `pattern` が `name` に合うか。`*` は何文字でも、`?` は一文字で、大文字と小文字を区別しない。
pub(crate) fn matches(pattern: &[u8], name: &[u8]) -> bool {
    let (mut at, mut read) = (0_usize, 0_usize);
    // 最後に見た `*` の次の位置と、その `*` が飲み込んだ名前の終わり。
    let mut star: Option<(usize, usize)> = None;
    while let Some(&letter) = name.get(read) {
        match pattern.get(at) {
            Some(b'*') => {
                at = at.saturating_add(1);
                star = Some((at, read));
            }
            Some(&wanted) if wanted == b'?' || wanted.eq_ignore_ascii_case(&letter) => {
                at = at.saturating_add(1);
                read = read.saturating_add(1);
            }
            Some(_) | None => {
                let Some((after, eaten)) = star else { return false };
                let eaten = eaten.saturating_add(1);
                star = Some((after, eaten));
                at = after;
                read = eaten;
            }
        }
    }
    pattern.get(at..).is_none_or(|rest| rest.iter().all(|&byte| byte == b'*'))
}

/// 一字の幅。どの字も同じ。
pub(crate) const ADVANCE: i16 = 6;
/// 基準の線より上の高さ。
pub(crate) const ASCENT: i16 = 11;
/// 基準の線より下の高さ。
pub(crate) const DESCENT: i16 = 2;

/// 文字の並びを描くときに占める寸法。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Extents {
    pub(crate) ascent: i32,
    pub(crate) descent: i32,
    pub(crate) width: i32,
    pub(crate) left: i32,
    pub(crate) right: i32,
}

/// 字の無い番号の代わりの字。
const DEFAULT_CHARACTER: u16 = 0;

/// `text` の各字の寸法 (`QueryGlyphExtents`)。字の無い番号は代わりの字になる。
pub(crate) fn extents(text: &[u16]) -> Extents {
    let glyph = |code: u16| {
        let found = |code: u16| CHARACTERS.get(usize::from(code)).copied().filter(|glyph| *glyph != [0; 5]);
        found(code).or_else(|| found(DEFAULT_CHARACTER)).absent(Absent::NotFound, [0; 5])
    };
    let mut total: Option<Extents> = None;
    for &code in text {
        let [left, right, ascent, descent, width] = glyph(code).map(i32::from);
        total = Some(match total {
            None => Extents { ascent, descent, width, left, right },
            Some(sum) => Extents {
                ascent: sum.ascent.max(ascent),
                descent: sum.descent.max(descent),
                width: sum.width.saturating_add(width),
                left: sum.left.min(sum.width.saturating_add(left)),
                right: sum.right.max(sum.width.saturating_add(right)),
            },
        });
    }
    total.absent(Absent::Omitted, Extents::default())
}

/// 性質の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Number(u32),
    Name(&'static str),
}

/// 性質の名前と値。
pub(crate) const PROPERTIES: [(&str, Value); 22] = [
    ("FONTNAME_REGISTRY", Value::Name("")),
    ("FOUNDRY", Value::Name("Misc")),
    ("FAMILY_NAME", Value::Name("Fixed")),
    ("WEIGHT_NAME", Value::Name("Medium")),
    ("SLANT", Value::Name("R")),
    ("SETWIDTH_NAME", Value::Name("SemiCondensed")),
    ("ADD_STYLE_NAME", Value::Name("")),
    ("PIXEL_SIZE", Value::Number(13)),
    ("POINT_SIZE", Value::Number(120)),
    ("RESOLUTION_X", Value::Number(75)),
    ("RESOLUTION_Y", Value::Number(75)),
    ("SPACING", Value::Name("C")),
    ("AVERAGE_WIDTH", Value::Number(60)),
    ("CHARSET_REGISTRY", Value::Name("ISO8859")),
    ("CHARSET_ENCODING", Value::Name("1")),
    ("COPYRIGHT", Value::Name("Public domain font.  Share and enjoy.")),
    ("CAP_HEIGHT", Value::Number(9)),
    ("X_HEIGHT", Value::Number(6)),
    ("FONT", Value::Name("-Misc-Fixed-Medium-R-SemiCondensed--13-120-75-75-C-60-ISO8859-1")),
    ("WEIGHT", Value::Number(10)),
    ("RESOLUTION", Value::Number(103)),
    ("QUAD_WIDTH", Value::Number(6)),
];

/// 字の番号 (0 から 255) ごとの、(左の張り出し, 右の端, 上の高さ, 下の高さ, 幅)。字の無い番号は全部 0。
pub(crate) const CHARACTERS: [[i8; 5]; 256] = [
    [0, 5, 9, 0, 6], [0, 5, 7, -2, 6], [0, 6, 11, 2, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [1, 5, 9, -5, 6],
    [0, 5, 8, -1, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 3, 11, -4, 6], [0, 3, 5, 2, 6], [2, 6, 5, 2, 6], [2, 6, 11, -4, 6], [0, 6, 11, 2, 6],
    [0, 6, 11, -10, 6], [0, 6, 8, -7, 6], [0, 6, 5, -4, 6], [0, 6, 2, -1, 6], [0, 6, -1, 2, 6], [2, 6, 11, 2, 6], [0, 3, 11, 2, 6], [0, 6, 11, -4, 6],
    [0, 6, 5, 2, 6], [2, 3, 11, 2, 6], [0, 5, 8, -1, 6], [0, 5, 8, -1, 6], [0, 5, 6, 0, 6], [0, 5, 6, -1, 6], [0, 5, 9, 0, 6], [2, 4, 5, -4, 6],
    [0, 0, 0, 0, 6], [2, 3, 9, 0, 6], [1, 4, 9, -6, 6], [0, 5, 8, -1, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 8, 0, 6], [2, 3, 9, -6, 6],
    [1, 4, 10, 1, 6], [1, 4, 10, 1, 6], [0, 5, 9, -4, 6], [0, 5, 7, -2, 6], [1, 4, 2, 1, 6], [0, 5, 5, -4, 6], [1, 4, 2, 1, 6], [0, 5, 9, 0, 6],
    [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6],
    [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [1, 4, 7, 1, 6], [1, 4, 7, 1, 6], [0, 5, 9, 0, 6], [0, 5, 6, -2, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6],
    [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6],
    [0, 5, 9, 0, 6], [1, 4, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6],
    [0, 5, 9, 0, 6], [0, 5, 9, 1, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6],
    [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [1, 4, 10, 1, 6], [0, 5, 9, 0, 6], [1, 4, 10, 1, 6], [0, 5, 9, -6, 6], [0, 5, 0, 1, 6],
    [2, 4, 10, -8, 6], [0, 5, 6, 0, 6], [0, 5, 9, 0, 6], [0, 5, 6, 0, 6], [0, 5, 9, 0, 6], [0, 5, 6, 0, 6], [0, 5, 9, 0, 6], [0, 5, 6, 2, 6],
    [0, 5, 9, 0, 6], [1, 4, 8, 0, 6], [0, 4, 8, 2, 6], [0, 5, 9, 0, 6], [1, 4, 9, 0, 6], [0, 5, 6, 0, 6], [0, 5, 6, 0, 6], [0, 5, 6, 0, 6],
    [0, 5, 6, 2, 6], [0, 5, 6, 2, 6], [0, 5, 6, 0, 6], [0, 5, 6, 0, 6], [0, 5, 8, 0, 6], [0, 5, 6, 0, 6], [0, 5, 6, 0, 6], [0, 5, 6, 0, 6],
    [0, 5, 6, 0, 6], [0, 5, 6, 2, 6], [0, 5, 6, 0, 6], [0, 5, 10, 1, 6], [2, 3, 9, 0, 6], [0, 5, 10, 1, 6], [0, 5, 9, -6, 6], [0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0],
    [0, 0, 0, 0, 6], [2, 3, 9, 0, 6], [0, 5, 9, -1, 6], [0, 5, 9, 0, 6], [0, 5, 7, -1, 6], [0, 5, 9, 0, 6], [2, 3, 9, 0, 6], [1, 5, 10, 0, 6],
    [1, 4, 10, -8, 6], [0, 5, 10, -1, 6], [0, 5, 9, -2, 6], [0, 5, 7, -1, 6], [0, 5, 5, -2, 6], [1, 4, 5, -4, 6], [0, 5, 10, -1, 6], [0, 5, 9, -8, 6],
    [1, 5, 9, -5, 6], [0, 5, 8, -1, 6], [0, 3, 10, -5, 6], [0, 3, 10, -5, 6], [2, 4, 10, -8, 6], [0, 5, 6, 2, 6], [0, 5, 9, 0, 6], [2, 4, 5, -4, 6],
    [2, 4, 0, 2, 6], [0, 3, 10, -5, 6], [0, 5, 9, -2, 6], [0, 5, 7, -1, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 9, 0, 6],
    [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 2, 6],
    [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [1, 4, 10, 0, 6], [1, 4, 10, 0, 6], [1, 5, 10, 0, 6], [1, 4, 10, 0, 6],
    [0, 5, 9, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 6, -1, 6],
    [0, 5, 10, 1, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 10, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6],
    [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 10, 0, 6], [0, 5, 6, 0, 6], [0, 5, 6, 2, 6],
    [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [1, 4, 9, 0, 6], [1, 4, 9, 0, 6], [1, 5, 9, 0, 6], [1, 4, 9, 0, 6],
    [0, 5, 10, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 8, -1, 6],
    [0, 5, 7, 1, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 0, 6], [0, 5, 9, 2, 6], [0, 5, 8, 2, 6], [0, 5, 9, 2, 6],
];

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{extents, matches};

    /// 型の意味の通りに、一字ずつ辿る。
    fn by_definition(pattern: &[u8], name: &[u8]) -> bool {
        match pattern.split_first() {
            None => name.is_empty(),
            Some((b'*', rest)) => (0..=name.len()).any(|from| name.get(from..).is_some_and(|tail| by_definition(rest, tail))),
            Some((&wanted, rest)) => name.split_first().is_some_and(|(&letter, tail)| (wanted == b'?' || wanted.eq_ignore_ascii_case(&letter)) && by_definition(rest, tail)),
        }
    }

    proptest! {
        #[test]
        fn extents_of_joined_text_add_up(first in proptest::collection::vec(0_u16..300, 1..6), second in proptest::collection::vec(0_u16..300, 1..6)) {
            let (a, b) = (extents(&first), extents(&second));
            let joined = extents(&[first, second].concat());
            prop_assert_eq!(joined.width, a.width.saturating_add(b.width));
            prop_assert_eq!(joined.ascent, a.ascent.max(b.ascent));
            prop_assert_eq!(joined.descent, a.descent.max(b.descent));
            prop_assert_eq!(joined.left, a.left.min(a.width.saturating_add(b.left)));
            prop_assert_eq!(joined.right, a.right.max(a.width.saturating_add(b.right)));
        }

        #[test]
        fn a_pattern_matches_as_defined(pattern in "[aAb*?-]{0,8}", name in "[aAb-]{0,8}") {
            prop_assert_eq!(matches(pattern.as_bytes(), name.as_bytes()), by_definition(pattern.as_bytes(), name.as_bytes()));
        }
    }
}
