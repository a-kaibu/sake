//! 装置とスワップチェーンの、測った答えの表と今の時刻から読む方法。

use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::adapter::Tables;
use super::calling::{Calling, device, refused, write_words};
use super::cases::D3d9Case;
use super::inquiry::chain;
use crate::common::beam::{Refresh, raster_status};
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// 答えの表と今の時刻も要る方法の借りる状態。
pub struct Watching<'a> {
    /// オブジェクトの表とゲストのメモリ。
    pub calling: Calling<'a>,
    /// 測った答えの表。
    pub tables: &'a Tables,
    /// 今の時刻 (ナノ秒)。
    pub now: u64,
}

/// IDirect3DDevice9::GetDeviceCaps。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: `out` に振る舞いの旗ごとの D3DCAPS9 @test(tests::the_tables_and_the_clock_are_read)
pub fn get_device_caps(state: Watching<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Watching { calling: Calling { objects, mut guest }, tables, .. } = state;
    let [_, _, _, behavior] = device(objects, this.0)?.creation;
    let caps = tables.device_caps(behavior).ok_or_else(|| refused(D3d9Case::DeviceBehavior))?;
    write_words(&mut guest, out, &caps)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::GetDisplayMode。
///
/// # 契約
/// - 拒む: 装置でない、0 番でないスワップチェーン、書けない出力先なら止まる
/// - 後: `out` に今の表示モード @test(tests::the_tables_and_the_clock_are_read)
pub fn get_display_mode(state: Watching<'_>, (this, swap, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Watching { calling: Calling { objects, mut guest }, tables, .. } = state;
    device(objects, this.0)?;
    if swap.0 != 0 {
        return Err(refused(D3d9Case::BackBufferIndex));
    }
    write_words(&mut guest, out, &tables.display_mode)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DSwapChain9::GetDisplayMode。
///
/// # 契約
/// - 拒む: スワップチェーンでないか、書けない出力先なら止まる
/// - 後: `out` に今の表示モード @test(tests::the_tables_and_the_clock_are_read)
pub fn get_chain_display_mode(state: Watching<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Watching { calling: Calling { objects, mut guest }, tables, .. } = state;
    chain(objects, this.0)?;
    write_words(&mut guest, out, &tables.display_mode)?;
    Ok(Answer::new(D3D_OK))
}

/// 今の時刻の走査線の位置を `out` に書く。
fn put_beam(mut calling: Calling<'_>, tables: &Tables, now: u64, out: Va) -> Result<Answer, Halt> {
    let words = raster_status(now, Refresh(tables.display_mode[2])).ok_or(Halt::Broken(sake_core::end::Broken::State("画面の更新の速さ")))?;
    write_words(&mut calling.guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::GetRasterStatus。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: `swap` が 0 なら今の走査線の位置、他は何も書かず INVALIDCALL。最後のエラーは変わらない @test(tests::the_tables_and_the_clock_are_read)
pub fn get_raster_status(state: Watching<'_>, (this, swap, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Watching { calling, tables, now } = state;
    device(calling.objects, this.0)?;
    if swap.0 == 0 { put_beam(calling, tables, now, out) } else { Ok(Answer::new(INVALIDCALL)) }
}

/// IDirect3DSwapChain9::GetRasterStatus。
///
/// # 契約
/// - 拒む: スワップチェーンでないか、書けない出力先なら止まる
/// - 後: 今の走査線の位置 @test(tests::the_tables_and_the_clock_are_read)
pub fn get_chain_raster_status(state: Watching<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Watching { calling, tables, now } = state;
    chain(calling.objects, this.0)?;
    put_beam(calling, tables, now, out)
}
