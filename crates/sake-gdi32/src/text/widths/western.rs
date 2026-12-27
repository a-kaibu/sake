//! 欧文の書体 (Verdana・Segoe UI) の、命令を実行して測る字の三つの幅 (Windows 実機 guest/abcwest.golden)。

use sake_font::sysface::hinted::Run;

use super::super::smooth::Smooth;
use super::super::system::{Sized, SystemError, glyph_of};

/// 字の輪郭の左端と右端 (1/64 画素)。点の無いグリフはどちらも `None`。
type Extent = (Option<i64>, Option<i64>);

/// 測った書体・大きさ・字なら、命令を実行した輪郭の左端と右端。測っていなければ `None`。
///
/// 測ったのは、合成でない通常の太さの Verdana と Segoe UI の、em が 8 から 24 と 32 画素の ASCII の字で、描き方は白黒と ClearType。
/// ClearType で命令を合わせない大きさ ([`sake_font::sysface::Face::draws_plain_outlines`]) はここでは測らない。
///
/// # 契約
/// - 拒む: 命令を実行できなければ `Undrawable`
/// - 後: 測った字なら輪郭の左端と右端 @test(sake::guests abcwest::the_default_host_matches_windows)
pub(super) fn extent(found: &Sized<'_>, glyph: u16, smooth: Smooth) -> Result<Option<Extent>, SystemError> {
    let Some(ppem) = found.size.square().filter(|ppem| !found.bold && matches!(ppem, 8..=24 | 32)) else { return Ok(None) };
    let is = |name: &str| found.face.english.iter().copied().eq(name.encode_utf16());
    let unmatched: &[u8] = match (smooth, ppem) {
        (Smooth::Bilevel, _) => b"",
        (Smooth::Gray, _) => return Ok(None),
        (Smooth::Clear, _) if found.face.draws_plain_outlines(ppem) => return Ok(None),
        (Smooth::Clear, _) if is("Verdana") => unmatched_verdana(ppem),
        (Smooth::Clear, _) => unmatched_segoe(ppem),
    };
    if !is("Verdana") && !is("Segoe UI") {
        return Ok(None);
    }
    let shown = |byte: &u8| glyph_of(found.face, u32::from(*byte)) == Some(glyph);
    if !(0x20..=0x7E_u8).any(|byte| !unmatched.contains(&byte) && shown(&byte)) {
        return Ok(None);
    }
    if found.file.contours(found.face, glyph).is_some_and(|contours| contours.is_empty()) {
        return Ok(Some((None, None)));
    }
    let run = if smooth == Smooth::Clear { Run::ClearType } else { Run::Bilevel };
    let contours = found.file.fitted(found.face, glyph, found.size, run).ok_or(SystemError::Undrawable)?;
    let columns = || contours.iter().flatten().map(|point| point.x);
    Ok(Some((columns().min(), columns().max())))
}

/// Verdana の ClearType で、命令を実行した輪郭の列が Windows と合わない字。
const fn unmatched_verdana(ppem: u32) -> &'static [u8] {
    match ppem {
        9 | 23 | 24 => b"}",
        _ => b"",
    }
}

/// Segoe UI の ClearType で、命令を実行した輪郭の列が Windows と合わない字。
const fn unmatched_segoe(ppem: u32) -> &'static [u8] {
    match ppem {
        20 => b"BDO",
        21 => b"HPos",
        22 => b"068DP",
        23 => b"8JOPUeios",
        24 => b"Pdgmqs",
        32 => b"$",
        _ => b"",
    }
}
