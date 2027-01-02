//! 埋め込みのビットマップを使わない字の、輪郭の左端と右端。
//!
//! 欧文の書体 (Verdana・Segoe UI・em が 12 画素の Times New Roman) は命令を実行して測る (Windows 実機 guest/abcwest.golden・guest/timesmetrics.golden)。

use sake_font::bytecode::Ppem;
use sake_font::cleartype;
use sake_font::sysface::hinted::Run;

use crate::smooth::Smooth;
use crate::typeface::system::{Sized, SystemError, styles};

/// 字の輪郭の左端と右端 (1/64 画素)。点の無いグリフはどちらも `None`。
type Extent = (Option<i64>, Option<i64>);

/// 字の輪郭の左端と右端 (1/64 画素)。`size` は輪郭を置く大きさ (合成の太字は縮めた大きさ)。
///
/// # 契約
/// - 拒む: 画素を比べていない面 ([`styles::unpainted`]) と測っていない大きさの ClearType は `Unmeasured`、輪郭を読めないか命令を実行できなければ `Undrawable`
/// - 後: 輪郭の左端と右端 @test(sake::guests abcwest::the_default_host_matches_windows) @test(sake::guests textwide::the_default_host_matches_windows)
pub(super) fn extent(found: &Sized<'_>, glyph: u16, smooth: Smooth, size: Ppem) -> Result<Extent, SystemError> {
    if styles::unpainted(found.face) {
        return Err(SystemError::Unmeasured);
    }
    if let Some(extent) = western(found, glyph, smooth)? {
        return Ok(extent);
    }
    if smooth == Smooth::Clear {
        if !found.size.square().is_some_and(|ppem| found.face.draws_plain_outlines(ppem)) {
            return Err(SystemError::Unmeasured);
        }
        let contours = found.file.contours(found.face, glyph).ok_or(SystemError::Undrawable)?;
        let columns = || contours.iter().flatten().map(|point| cleartype::placed(point.x, size.wide, found.face.upm));
        return Ok((columns().min(), columns().max()));
    }
    let fitted = found.file.hinted(found.face, glyph, size).ok_or(SystemError::Undrawable)?;
    let columns = || fitted.contours.iter().flatten().map(|point| point.x);
    Ok((columns().min(), columns().max()))
}

/// 測った書体・大きさ・字なら、命令を実行した輪郭の左端と右端。測っていなければ `None`。
///
/// 測ったのは、合成でない通常の太さの Verdana と Segoe UI の、em が 8 から 24 と 32 画素の ASCII の字で、描き方は白黒と ClearType。
/// Times New Roman は em が 12 画素の ClearType だけを測った。
/// ClearType で命令を合わせない大きさ ([`sake_font::sysface::Face::draws_plain_outlines`]) はここでは測らない。
///
/// # 契約
/// - 拒む: 命令を実行できなければ `Undrawable`
/// - 後: 測った字なら輪郭の左端と右端 @test(sake::guests abcwest::the_default_host_matches_windows) @test(sake::guests timesmetrics::the_default_host_matches_windows)
fn western(found: &Sized<'_>, glyph: u16, smooth: Smooth) -> Result<Option<Extent>, SystemError> {
    let Some(ppem) = found.size.square().filter(|ppem| !found.bold && matches!(ppem, 8..=24 | 32)) else { return Ok(None) };
    let is = |name: &str| found.face.english.iter().copied().eq(name.encode_utf16());
    let unmatched: &[u8] = match (smooth, ppem) {
        (Smooth::Bilevel, _) if is("Times New Roman") => return Ok(None),
        (Smooth::Bilevel, _) => b"",
        (Smooth::Gray, _) => return Ok(None),
        (Smooth::Clear, _) if found.face.draws_plain_outlines(ppem) => return Ok(None),
        (Smooth::Clear, _) if is("Verdana") => unmatched_verdana(ppem),
        (Smooth::Clear, 12) if is("Times New Roman") => b"N|",
        (Smooth::Clear, _) => unmatched_segoe(ppem),
    };
    if !is("Verdana") && !is("Segoe UI") && !(is("Times New Roman") && ppem == 12) {
        return Ok(None);
    }
    let shown = |byte: &u8| found.face.glyph_of(u32::from(*byte)) == Some(glyph);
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
