//! 太さと斜体で選ぶ面と、太字を合成するか。Windows (guest/facepick.golden) で、太さ 0 から 1000 の全てを測った。

use sake_font::sysface::{Face, FontFile};

use super::SystemFace;

/// FW_BOLD 以上の太さの面は、太字の面。
const HEAVY: u16 = 700;

/// 太さと斜体の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// lfWeight。
    pub weight: u32,
    /// lfItalic が 0 でないか。
    pub italic: bool,
}

/// 書体の家族の、面の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Segoe UI と Verdana: 普通と太字の面がある。
    Latin,
    /// Yu Gothic: 普通と太字の面がある (境目が [`Family::Latin`] と違う)。
    Gothic,
    /// 普通と太字の面があり、境目を測っていない家族 (Yu Gothic UI・Meiryo)。
    Paired,
    /// Times New Roman: 普通と太字の面があり、境目も太字の画素も測っていない。
    Times,
    /// 面の太さが一つの家族。
    Single,
}

/// 家族で選ぶ面の太さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// 普通の太さの面。
    Regular,
    /// 太字の面。
    Bold,
}

impl Family {
    /// 英語の名前 1 が `english` の家族。
    ///
    /// # 契約
    /// - 後: 名前の一致する家族、他は [`Family::Single`] @test(the_measured_families_are_found_by_name)
    #[must_use]
    pub fn of(english: &[u16]) -> Self {
        let named = |name: &str| english.iter().copied().eq(name.encode_utf16());
        if named("Segoe UI") || named("Verdana") {
            Self::Latin
        } else if named("Yu Gothic") {
            Self::Gothic
        } else if named("Yu Gothic UI") || named("Meiryo") || named("Meiryo UI") {
            Self::Paired
        } else if named("Times New Roman") {
            Self::Times
        } else {
            Self::Single
        }
    }

    /// 太さと斜体 `style` で選ぶ面の太さ。
    ///
    /// # 契約
    /// - 拒む: [`Family::Paired`] と [`Family::Times`] の 501 から 699 は測っていないので `None`
    /// - 後: Latin の直立は 612 から太字、斜体は 550 と 609 から太字。Gothic は 550 と 609 から太字 (間は普通の面) @test(the_heavier_the_weight_the_bolder_the_face)
    #[must_use]
    pub const fn cut(self, Style { weight, italic }: Style) -> Option<Cut> {
        match (self, italic, weight) {
            (Self::Latin, false, 612..) | (Self::Latin, true, 550 | 609..) | (Self::Gothic, _, 550 | 609..) | (Self::Paired | Self::Times, _, 700..) => Some(Cut::Bold),
            (Self::Single | Self::Latin | Self::Gothic, _, _) | (Self::Paired | Self::Times, _, 0..=500) => Some(Cut::Regular),
            (Self::Paired | Self::Times, _, _) => None,
        }
    }
}

/// 太さ `face_weight` の面で、頼んだ太さ `asked` の字の太字を合成するか。
///
/// # 契約
/// - 後: 700 未満の面を 150 より重く頼めば真 @kani(gdi_system_bold) @test(sake::guests facepick::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows)
#[must_use]
pub fn emboldens(face_weight: u16, asked: u32) -> bool {
    face_weight < HEAVY && asked > u32::from(face_weight).saturating_add(150)
}

/// 名前で見つけた面 `found` の家族から、太さと斜体 `style` の面。
///
/// # 契約
/// - 後: 英語の名前 1 の同じ面のうち、斜体の一致するもの (無ければ直立) の、[`Family::cut`] の太さのもの。無ければ `found` @test(the_style_picks_among_the_faces_of_one_family)
#[must_use]
pub fn restyled(files: &[FontFile], found: SystemFace, style: Style) -> SystemFace {
    let Some(name) = files.get(found.file).and_then(|file| file.faces.get(found.face)).map(|face| &face.english).filter(|name| !name.is_empty()) else {
        return found;
    };
    let heavy = Family::of(name).cut(style) == Some(Cut::Bold);
    let mut best: Option<((bool, bool, bool), SystemFace)> = None;
    for (file, font) in files.iter().enumerate() {
        for (face, candidate) in font.faces.iter().enumerate() {
            let rank = (italic(candidate) != style.italic, italic(candidate), (candidate.weight >= HEAVY) != heavy);
            if candidate.english == *name && best.is_none_or(|(held, _)| rank < held) {
                best = Some((rank, SystemFace { file, face, ..found }));
            }
        }
    }
    match best {
        Some((_, at)) => at,
        None => found,
    }
}

/// 斜体の面 (OS/2 の fsSelection の ITALIC) か。
///
/// # 契約
/// - 後: fsSelection の最下位のビット @test(the_style_picks_among_the_faces_of_one_family)
#[must_use]
pub const fn italic(face: &Face) -> bool {
    face.outline.selection & 1 != 0
}

/// 面 `face` が、太さと斜体 `style` の字の寸法に使える面か。
///
/// # 契約
/// - 後: 太さの一つでない家族は [`Family::cut`] の太さの面だけ (Windows の選ぶ面のファイルが無ければ偽) @test(the_style_picks_among_the_faces_of_one_family)
#[must_use]
pub fn suits(face: &Face, style: Style) -> bool {
    let family = Family::of(&face.english);
    family.cut(style).is_some_and(|cut| family == Family::Single || (face.weight >= HEAVY) == (cut == Cut::Bold))
}

/// 面 `face` の字の画素を Windows と比べていないか。
///
/// # 契約
/// - 後: 斜体の面と、Segoe UI・Verdana・Times New Roman の太字の面なら真 @test(the_style_picks_among_the_faces_of_one_family)
#[must_use]
pub fn unpainted(face: &Face) -> bool {
    italic(face) || (matches!(Family::of(&face.english), Family::Latin | Family::Times) && face.weight >= HEAVY)
}

#[cfg(test)]
mod tests;
