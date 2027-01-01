//! IDWriteGdiInterop: GDI の書体の名前と太さと傾き (LOGFONT) と、DirectWrite の書体の対応。
//!
//! 対応は CI の Windows Server の guest/dwgdiname.golden と日本語版 Windows の guest/dwgdiname.ja-golden の表 (build/dwgdi.rs) を、機械の
//! ANSI コードページで選んで引く。規則は docs/measured/dwrite.md の「GDI との行き来」。

use crate::collections::{Model, rows};
use crate::fonts::{Collections, FamilyRow, FontRow, JAPANESE, Look, WESTERN, font_of};
use crate::matching::{BOLD, OBLIQUE, Shape};
use sake_kernel32_core::ctype::lower;

pub mod calls;
pub mod hdc;
pub mod one;

/// 太さの模倣を足した書体の LOGFONT の太さが、元の書体の太さより重い分。
const EMBOLDENED: u32 = 151;

/// 測った太さの上限。これより重い頼みは上限と同じに選ぶ。
const HEAVIEST: i32 = 1001;

/// LOGFONT に入る名前の長さ (終わりの NUL を除く)。表の長い名前はここで切って比べる。
const LONGEST: usize = 31;

/// 名前の LOGFONT が選んだ書体の測った値。
#[derive(Clone, Copy, Debug)]
struct Found {
    /// 形。
    shape: Shape,
    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    simulations: u32,
    /// LOGFONT に戻した太さ。
    weight: u32,
    /// 活字の家族の名前。
    family: &'static str,
    /// 書体の名前。
    face: &'static str,
    /// 実体の字の数。
    glyphs: u32,
}

/// 頼む太さが `from` 以上で選ぶ書体。無ければ DWRITE_E_NOFONT。
#[derive(Clone, Copy, Debug)]
struct Step {
    from: u16,
    found: Option<Found>,
}

include!(concat!(env!("OUT_DIR"), "/dwgdi_table.rs"));

/// 一つの機械の GDI の表。
#[derive(Clone, Copy)]
struct Gdi {
    /// `converted` と同じ順の家族。
    families: &'static [FamilyRow],
    /// 家族と書体の順の、LOGFONT の (太さ, 傾き, GDI の家族の名前)。
    converted: &'static [&'static [(u32, u8, &'static str)]],
    /// GDI の名前ごとの、傾き無しと有りの変わり目。
    names: &'static [(&'static str, [&'static [Step]; 2])],
}

/// 機械 `machine` の GDI の表。
fn gdi(machine: &Collections) -> Gdi {
    if core::ptr::eq(machine, &raw const JAPANESE) {
        Gdi { families: JAPANESE.shapes, converted: CONVERTED_JAPANESE, names: NAMES_JAPANESE }
    } else {
        Gdi { families: WESTERN.shapes, converted: CONVERTED_WESTERN, names: NAMES_WESTERN }
    }
}

/// 書体の表の行の、変換の表の値。
fn converted(gdi: Gdi, row: &FontRow) -> Option<(u32, u8, &'static str)> {
    gdi.families.iter().zip(gdi.converted).find_map(|(family, listed)| {
        let at = family.fonts.iter().position(|font| font.instance == row.instance && font.simulations == row.simulations)?;
        listed.get(at).copied()
    })
}

/// 測った値 `found` の書体。同じ値の書体が複数あれば、太さの模倣の前に選んでいた `before` と同じ実体の書体。
fn resolved(gdi: Gdi, found: Found, before: Option<&'static FontRow>) -> Option<Look> {
    let mut looks = Vec::new();
    for family in gdi.families.iter().filter(|family| family.names.first().is_some_and(|(_, name)| *name == found.family)) {
        for &row in family.fonts {
            if row.glyphs & 0xFFFF != found.glyphs {
                continue;
            }
            if row.shape == found.shape && row.simulations == found.simulations && row.names.first().is_some_and(|(_, name)| *name == found.face) {
                return Some(Look { row, added: 0 });
            }
            if row.simulations != 0 {
                continue;
            }
            for added in [BOLD, OBLIQUE, BOLD | OBLIQUE] {
                let slanted = added & OBLIQUE != 0 && row.shape.style != 0;
                if added == found.simulations && !slanted && row.shape.simulated(added) == found.shape {
                    looks.push(Look { row, added });
                }
            }
        }
    }
    let weighed = |look: &Look| {
        let heavier = if look.added & BOLD == 0 { 0 } else { EMBOLDENED };
        converted(gdi, look.row).is_some_and(|(weight, _, _)| weight.checked_add(heavier) == Some(found.weight))
    };
    looks.retain(weighed);
    if looks.len() > 1 {
        looks.retain(|look| before.is_some_and(|before| before.instance == look.row.instance));
    }
    match looks.as_slice() {
        [look] => Some(*look),
        _ => None,
    }
}

/// GDI の名前 `name` (NUL の前まで) と太さと傾きの LOGFONT が選ぶ書体。無ければ `None`。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに (実機で測った小文字の表で) 名前を引き、頼まれた太さ以下の一番重い変わり目の書体。負の太さは 0 と同じ @test(tests::every_measured_step_is_one_font) @test(sake::guests dwgdi::the_default_host_matches_windows)
#[must_use]
pub fn chosen(machine: &Collections, name: &[u16], weight: i32, italic: bool) -> Option<Look> {
    let gdi = gdi(machine);
    let folded: Vec<u16> = name.iter().map(|&unit| lower(unit)).collect();
    let (_, steps) = gdi.names.iter().find(|(known, _)| known.encode_utf16().take(LONGEST).map(lower).eq(folded.iter().copied()))?;
    let steps = steps.get(usize::from(italic))?;
    let weight = weight.clamp(0, HEAVIEST);
    let mut before = None;
    let mut chosen = None;
    for step in steps.iter().take_while(|step| i32::from(step.from) <= weight) {
        chosen = match step.found {
            Some(found) => {
                let look = resolved(gdi, found, before)?;
                before = Some(look.row);
                Some(look)
            }
            None => None,
        };
    }
    chosen
}

/// 書体の LOGFONT の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Logfont {
    /// lfWeight。
    pub weight: u32,
    /// lfItalic。
    pub italic: u8,
    /// lfFaceName。
    pub face: &'static str,
}

/// 書体 `look` の LOGFONT。システムの集まりに無い書体なら `None`。
///
/// # 契約
/// - 後: 模倣を除く書体の測った値。足した太さの模倣は太さを 151 足し、足した斜体の模倣は傾きを 1 にする @test(tests::a_simulation_changes_the_logfont) @test(sake::guests dwgdi::the_default_host_matches_windows)
#[must_use]
pub fn logfont(machine: &Collections, look: Look) -> Option<Logfont> {
    let (weight, italic, face) = converted(gdi(machine), look.row)?;
    let heavier = if look.added & BOLD == 0 { 0 } else { EMBOLDENED };
    let italic = if look.added & OBLIQUE == 0 { italic } else { 1 };
    Some(Logfont { weight: weight.checked_add(heavier)?, italic, face })
}

/// 機械 `machine` の分け方 `split` の集まりの、書体 `look` の家族の行と、その行の書体。
///
/// # 契約
/// - 後: 模倣を除いた番号と模倣が同じ書体 @test(tests::a_chosen_font_is_in_the_system_collection)
#[must_use]
pub fn placed(machine: &'static Collections, (model, renewed): (Model, bool), look: Look) -> Option<(&'static FamilyRow, Look)> {
    font_of(rows(machine, model, renewed), look.key())
}

#[cfg(test)]
mod tests;
