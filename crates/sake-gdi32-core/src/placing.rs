//! GetCharacterPlacementW: 左から右の ASCII の字の並びの置き方 (guest/charplace.golden)。

use sake_geom::Size;
use sake_num::{Clamped, host_len};
use sake_winapi::args::{DataLength, Extent, Flags, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted::{Fonted, fonted};
use crate::lettering::{Lettered, is_no_dc, read_units, refused};
use crate::shaping::drawn_kerns;
use crate::smooth::text_trace;
use crate::textspan::measured;

#[cfg(test)]
mod tests;

/// GCP_RESULTSW の大きさ (32 ビット)。
const RESULTS: u32 = 36;
/// GCP_MAXEXTENT。
const MAXEXTENT: u32 = 0x10_0000;
/// 結果を変えないと測った旗 (GCP_REORDER・GCP_USEKERNING・GCP_GLYPHSHAPE)。
const PLAIN: u32 = 0x2 | 0x8 | 0x10;
/// GCPCLASS_LATIN。
const LATIN: u8 = 1;

/// 各々の字の送り幅に詰めを足した、字の終わりまでの幅。溢れれば `None`。
///
/// # 契約
/// - 拒む: 32 ビットを超える幅は `None`
/// - 後: 字の数だけの終わりで、各々は詰めの累計だけ元の終わりと違う @test(crate::placing::tests::kerned_ends_add_up_the_kerns)
#[must_use]
pub fn kerned(ends: &[i32], kerns: &[i32]) -> Option<Vec<i32>> {
    let mut added = 0_i32;
    ends.iter()
        .zip(kerns)
        .map(|(&end, &kern)| {
            added = added.checked_add(kern)?;
            end.checked_add(added)
        })
        .collect()
}

/// GCP_RESULTSW の番地の欄。
struct Results {
    /// lpOutString。
    out: u32,
    /// lpOrder。
    order: u32,
    /// lpDx。
    steps: u32,
    /// lpCaretPos。
    caret: u32,
    /// lpClass。
    class: u32,
    /// lpGlyphs。
    glyphs: u32,
    /// nGlyphs。
    room: u32,
}

/// 番地 `at` の GCP_RESULTSW。測っていない大きさは断る。
fn results(lent: &mut Lettered<'_>, at: Va) -> Result<Results, Halt> {
    let bytes = lent.guest.read_vec(at, host_len(RESULTS))?;
    let unmeasured = || refused(Gdi32Case::Placement);
    let mut words = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word));
    let mut next = || words.next().ok_or_else(unmeasured);
    if next()? != RESULTS {
        return Err(unmeasured());
    }
    Ok(Results { out: next()?, order: next()?, steps: next()?, caret: next()?, class: next()?, glyphs: next()?, room: next()? })
}

/// 番地 `at` が NULL でなければ `bytes` を書く。
fn put(lent: &mut Lettered<'_>, at: u32, bytes: &[u8]) -> Result<(), Halt> {
    if at != 0 {
        lent.guest.write(Va::new(at), bytes)?;
    }
    Ok(())
}

/// 幅と高さを 16 ビットずつ詰めた戻り値。
fn packed(Size { width, height }: Size<i32>) -> Result<Answer, Halt> {
    let half = |value: i32| u16::try_from(value).map_err(|_| refused(Gdi32Case::TooWide));
    Ok(Answer::fail(WinError::SUCCESS, u32::from(half(width)?) | (u32::from(half(height)?) << 16)))
}

/// `dc` の機械の TrueType の書体の、字ごとのグリフの番号。ほかの書体と面に無い字は断る。
fn numbers(lent: &Lettered<'_>, dc: u32, units: &[u16]) -> Result<Vec<u16>, Halt> {
    let unmeasured = || refused(Gdi32Case::Placement);
    let Fonted::Machine(found, _) = fonted(lent.fonts, dc)? else { return Err(unmeasured()) };
    units.iter().map(|&unit| found.face.glyph_of(u32::from(unit)).ok_or_else(unmeasured)).collect()
}

/// `GetCharacterPlacementW(DC, 文字列, 字の数, 最大の幅, GCP_RESULTSW, 旗)`。
///
/// 結果を受けるときは DrawText と同じ字の組の詰めを掛け、NULL なら GetTextExtentPoint32W と同じく詰めない。
///
/// # Errors
///
/// 測っていない旗・字 (ASCII の印字できる字の外)・書体・字の間隔・入れ物、読み書きできない番地。
pub fn get_character_placement_w(mut lent: Lettered<'_>, (dc, text, count, extent, out, flags): (Hdc, Va, DataLength, Extent, Va, Flags)) -> Result<Answer, Halt> {
    let unmeasured = || refused(Gdi32Case::Placement);
    let bounded = match flags.0 {
        MAXEXTENT => true,
        other if other & !PLAIN == 0 => false,
        _ => return Err(unmeasured()),
    };
    if count.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let units = read_units(&mut lent.guest, text, count.0)?;
    let spaced = lent.fonts.state(Hgdi(dc.0)).is_some_and(|state| state.attributes.extra() != 0);
    if is_no_dc(lent.fonts, dc.0) || spaced || units.iter().any(|unit| !(0x20..0x7F).contains(unit)) {
        return Err(unmeasured());
    }
    let named = numbers(&lent, dc.0, &units)?;
    lent.fonts.text_used(Hgdi(dc.0), text_trace(&units));
    let plain = measured(lent.fonts, dc.0, &units)?;
    if out.get() == 0 {
        if bounded {
            return Err(unmeasured());
        }
        return packed(Size { width: plain.ends.last().copied().ok_or_else(unmeasured)?, height: plain.height });
    }
    let results = results(&mut lent, out)?;
    if results.room < count.0 {
        return Err(unmeasured());
    }
    let mut ends = kerned(&plain.ends, &drawn_kerns(lent.fonts, dc.0, &units)?).ok_or_else(unmeasured)?;
    let mut fit = units.len();
    if bounded {
        fit = ends.iter().take_while(|&&end| end <= extent.0).count();
        let shown = units.get(..fit).filter(|shown| !shown.is_empty()).ok_or_else(unmeasured)?;
        ends = kerned(plain.ends.get(..fit).ok_or_else(unmeasured)?, &drawn_kerns(lent.fonts, dc.0, shown)?).ok_or_else(unmeasured)?;
        // 詰め直して幅を超える並びは測っていない。
        if ends.last().is_none_or(|&end| end > extent.0) {
            return Err(unmeasured());
        }
    }
    let shown = units.get(..fit).ok_or_else(unmeasured)?;
    let mut last = 0;
    let (mut steps, mut carets) = (Vec::new(), Vec::new());
    for &end in &ends {
        steps.extend(end.checked_sub(last).ok_or_else(unmeasured)?.to_le_bytes());
        carets.extend(i32::to_le_bytes(last));
        last = end;
    }
    carets.resize(units.len().checked_mul(4).ok_or_else(unmeasured)?, 0);
    let glyphs: Vec<u8> = named.iter().take(fit).flat_map(|glyph| glyph.to_le_bytes()).collect();
    let text: Vec<u8> = shown.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let order: Vec<u8> = (0..u32::clamped(fit)).flat_map(u32::to_le_bytes).collect();
    put(&mut lent, results.out, &text)?;
    put(&mut lent, results.order, &order)?;
    put(&mut lent, results.steps, &steps)?;
    put(&mut lent, results.caret, &carets)?;
    put(&mut lent, results.class, &vec![LATIN; fit])?;
    put(&mut lent, results.glyphs, &glyphs)?;
    let tail = [count.0.to_le_bytes(), u32::clamped(fit).to_le_bytes()].concat();
    let at = out.get().checked_add(28).ok_or_else(unmeasured)?;
    put(&mut lent, at, &tail)?;
    packed(Size { width: last, height: plain.height })
}
