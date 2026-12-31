//! meta 領域の関数: `SetMetaRgn`・`GetMetaRgn`・`GetRandomRgn` (CI の Windows の guest/metargn.golden)。
//!
//! 描く所は meta 領域と clip の両方の中 ([`crate::state::DcState::selected`])。`SetMetaRgn` は重なりを新しい meta にして clip を
//! 外す。`GetClipRgn` などの clip の関数は meta を見ない。

use sake_winapi::args::{Hdc, Hrgn, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Clipping, current, current_mut, refused};
use crate::canvas::surface_bounds;
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::regions::{SIMPLEREGION, complexity};
use crate::surface::{Held, Region};

/// `GetMetaRgn` と `GetRandomRgn` の、使えない DC か領域の答え。
const FAILED: u32 = 0xffff_ffff;

/// `GetRandomRgn` の番号: clip、meta、その重なり、システムの領域。
const CLIPRGN: u32 = 1;
/// meta 領域。
const METARGN: u32 = 2;
/// clip と meta の重なり。
const APIRGN: u32 = 3;
/// システムの領域。
const SYSRGN: u32 = 4;

/// `SetMetaRgn`: clip を meta 領域に重ねて外し、新しい meta の複雑さを返す。どちらも無ければ何も変えず `SIMPLEREGION`。
/// DC でないハンドルは ERROR_INVALID_HANDLE で 0。
///
/// # Errors
///
/// 画面の DC。
pub fn set_meta_rgn(lent: Clipping<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    let Some(held) = lent.table.dc(Hgdi(dc.0)) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)) };
    let Some(selected) = held.selected() else { return Ok(Answer::new(SIMPLEREGION)) };
    // 戻り値は新しい meta そのものの複雑さで、面の外の所も数える。
    let code = complexity(&selected);
    let state = current_mut(lent.table, Hgdi(dc.0))?;
    state.meta = Some(selected.into());
    state.clip = None;
    Ok(Answer::new(code))
}

/// DC `dc` の `region` に `found` を写して 1、`found` が無ければ 0 で変えない。
fn copy_into(lent: Clipping<'_>, region: Hgdi, found: Option<Held>) -> Result<Answer, Halt> {
    let Some(found) = found else { return Ok(Answer::new(0)) };
    *lent.table.region_mut(region).ok_or_else(|| refused(Gdi32Case::NotRegion))? = found;
    Ok(Answer::new(1))
}

/// `GetMetaRgn`: meta 領域を `region` に写して 1、無ければ 0。DC でないハンドルと領域でないハンドルは -1。
///
/// # Errors
///
/// 無い。
pub fn get_meta_rgn(lent: Clipping<'_>, (dc, region): (Hdc, Hrgn)) -> Result<Answer, Halt> {
    let region = Hgdi(region.0);
    let Some(found) = lent.table.dc(Hgdi(dc.0)).map(|held| held.meta.clone()) else { return Ok(Answer::new(FAILED)) };
    if lent.table.region(region).is_none() {
        return Ok(Answer::new(FAILED));
    }
    copy_into(lent, region, found)
}

/// `GetRandomRgn`: 番号の領域を `region` に写して 1、無ければ 0。1 は clip、2 は meta、3 は重なり、4 はメモリ DC の面の全体。
/// 他の番号は 0。DC でないハンドルと領域でないハンドルは -1。
///
/// # Errors
///
/// ウィンドウの DC のシステムの領域 (測っていない)。
pub fn get_random_rgn(lent: Clipping<'_>, (dc, region, which): (Hdc, Hrgn, Number)) -> Result<Answer, Halt> {
    let region = Hgdi(region.0);
    if lent.table.dc(Hgdi(dc.0)).is_none() || lent.table.region(region).is_none() {
        return Ok(Answer::new(FAILED));
    }
    let held = current(lent.table, dc)?;
    let found = match which.0 {
        CLIPRGN => held.clip.clone(),
        METARGN => held.meta.clone(),
        APIRGN => held.selected().map(Held::from),
        SYSRGN => {
            if held.bitmap().is_none() {
                return Err(refused(Gdi32Case::SystemRegionOfWindow));
            }
            Some(Region::rect(surface_bounds(lent.table, held)?).into())
        }
        _ => None,
    };
    copy_into(lent, region, found)
}
