//! 地域の名前の部分の並びの規則: 形式の受ける名前と、Windows の NLS が形として受ける名前。
//!
//! Windows 実機の約二万の名前で確かめた (guest/dwlocale.golden)。

use crate::tags::{Part, lower};

pub mod names;
#[cfg(kani)]
mod proofs;

/// NLS の名前の長さの上限 (LOCALE_NAME_MAX_LENGTH から終わりの 0 を除いた数)。
pub const LONGEST: usize = 84;

/// `-`。
pub const HYPHEN: u16 = 0x2D;
/// `_`。
pub const UNDERSCORE: u16 = 0x5F;

/// NLS が覚える名前の単位: 小文字にし、`_` は `-` と同じにする。
///
/// # 契約
/// - 後: `_` は `-`、他は [`lower`] @kani(dwrite_locale_units)
#[must_use]
pub const fn folded(unit: u16) -> u16 {
    if unit == UNDERSCORE { HYPHEN } else { lower(unit) }
}

/// NLS の名前の、読み終えた所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// まだ何も読んでいない。
    Start,
    /// 言語 (英字 2 か 3 文字)。
    Language,
    /// 文字の種類 (英字 4 文字)。
    Script,
    /// 一文字の部分の後: 続きが要る。
    Single,
    /// 国か、続きの部分の後。
    Tail,
}

impl Stage {
    /// 区切り `joint` (最初の部分は `None`) の後の部分 `part` を読んだ所。
    ///
    /// # 契約
    /// - 拒む: そこに置けない部分か区切りなら `None`
    /// - 後: 最初は一文字か言語。言語の後は `-` に続く文字の種類・国・一文字、文字の種類の後は `-` に続く国・一文字、一文字と国の後はどちらの区切りでも 1 から 8 文字 @kani(dwrite_locale_stages) @test(sake::guests dwlocale::the_default_host_matches_windows)
    #[must_use]
    pub const fn after(self, joint: Option<u16>, part: Part) -> Option<Stage> {
        let hyphen = matches!(joint, Some(HYPHEN));
        match self {
            Stage::Start if part.only_letters(1) => Some(Stage::Single),
            Stage::Start if part.only_letters(2) || part.only_letters(3) => Some(Stage::Language),
            Stage::Language if hyphen && part.only_letters(4) => Some(Stage::Script),
            Stage::Language | Stage::Script if hyphen && part.region() => Some(Stage::Tail),
            Stage::Language | Stage::Script if hyphen && part.only_letters(1) => Some(Stage::Single),
            Stage::Single | Stage::Tail if part.plain() => Some(Stage::Tail),
            Stage::Start | Stage::Language | Stage::Script | Stage::Single | Stage::Tail => None,
        }
    }
}

/// 形の合う名前か (NLS が初めて見る名前)。空の名前は不変の地域。
///
/// # 契約
/// - 後: 空か、84 単位までで [`Stage::after`] を辿って一文字の部分の直後でない所で終わるなら真 @kani(dwrite_locale_shapes) @test(sake::guests dwlocale::the_default_host_matches_windows)
#[must_use]
pub fn shaped(name: &[u16]) -> bool {
    if name.is_empty() {
        return true;
    }
    if name.len() > LONGEST {
        return false;
    }
    let mut stage = Stage::Start;
    let mut joint = None;
    let mut part = Part::default();
    for &unit in name {
        if unit != HYPHEN && unit != UNDERSCORE {
            part = part.with(unit);
            continue;
        }
        let Some(next) = stage.after(joint, part) else { return false };
        stage = next;
        joint = Some(unit);
        part = Part::default();
    }
    match stage.after(joint, part) {
        Some(Stage::Language | Stage::Script | Stage::Tail) => true,
        Some(Stage::Start | Stage::Single) | None => false,
    }
}

/// 形式の受ける名前か。
///
/// # 契約
/// - 後: 空か、`-` か `_` で区切った 1 から 8 文字の英数字の部分の並びで、最初の部分が英字だけなら真 (長さの上限は無い) @kani(dwrite_locale_tags) @test(sake::guests dwlocale::the_default_host_matches_windows)
#[must_use]
pub fn tagged(name: &[u16]) -> bool {
    if name.is_empty() {
        return true;
    }
    let mut first = true;
    let mut part = Part::default();
    for &unit in name {
        if unit != HYPHEN && unit != UNDERSCORE {
            part = part.with(unit);
            continue;
        }
        if !part.plain() || (first && part.digits != 0) {
            return false;
        }
        first = false;
        part = Part::default();
    }
    part.plain() && !(first && part.digits != 0)
}
