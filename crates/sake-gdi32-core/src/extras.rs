//! GetDCOrgEx、スレッドの束ねる数 (GdiSetBatchLimit・GdiGetBatchLimit)、ビットマップの覚え書きの大きさ
//! (SetBitmapDimensionEx・GetBitmapDimensionEx)。
//!
//! 全て Windows 実機 (guest/dcattr.golden と guest/gdifault.golden) で測った。束ねる数は初めは 20。1 から 20 はその数、
//! 0 は 20 にして前の数を返す。20 より大きければ変えずに 0。

use kome::ThreadId;
use sake_core::end::Broken;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Extent, Hbitmap, Hdc, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::dc::calls::point_bytes;
use crate::state::Surface;
use crate::windowed::Pane;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// TRUE と FALSE。
const TRUE: u32 = 1;
const FALSE: u32 = 0;
/// 束ねる数の初めの値と上限。
const BATCH: u32 = 20;

/// DC の原点と、束ねる数と、ビットマップの覚え書きの大きさ。
pub trait Kept {
    /// DC の描く先。DC でなければ `None`。
    fn surface(&self, dc: Hgdi) -> Option<Surface>;

    /// ウィンドウの部分の左上の画面の座標。
    fn origin(&self, pane: Pane) -> Option<(i32, i32)>;

    /// スレッドの束ねる数。置いていなければ `None`。
    fn batch(&self, thread: ThreadId) -> Option<u32>;

    /// スレッドの束ねる数を置く。
    fn set_batch(&mut self, thread: ThreadId, limit: u32);

    /// ハンドルがビットマップ (標準のものも) か。
    fn is_bitmap(&self, bitmap: Hgdi) -> bool;

    /// ビットマップの覚えた大きさ。
    fn dimension(&self, bitmap: Hgdi) -> Option<[i32; 2]>;

    /// ビットマップの大きさを覚える。
    fn set_dimension(&mut self, bitmap: Hgdi, size: [i32; 2]);
}

/// 関数の借りる状態。
pub struct Extras<'a> {
    /// 覚えている値の表。
    pub kept: &'a mut dyn Kept,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼び出し元のスレッド。
    pub thread: ThreadId,
}

/// 描く先 `surface` の原点を聞くウィンドウ。
///
/// # 契約
/// - 拒む: 画面とビットマップなら `None`
/// - 後: ウィンドウの DC ならそのウィンドウの部分 (画面とビットマップの原点は (0, 0) で、聞くウィンドウは無い) @kani(gdi_surface_origin) @test(sake::guests dcattr::the_default_host_matches_windows)
const fn asked_window(surface: Surface) -> Option<Pane> {
    match surface {
        Surface::Bitmap(_) | Surface::Screen => None,
        Surface::Window(hwnd) => Some(Pane::Client(hwnd)),
        Surface::Frame(hwnd) => Some(Pane::Whole(hwnd)),
    }
}

/// 束ねる数 `current` のスレッドへの GdiSetBatchLimit(`limit`): 次の数と返す値。
///
/// # 契約
/// - 後: 0 は 20 に、1 から 20 はその数にして前の数を返す。20 より大きければ変えずに 0。次の数は必ず 1 から 20 @kani(gdi_batch_step) @test(sake::guests dcattr::the_default_host_matches_windows)
#[must_use]
const fn batch_step(current: u32, limit: u32) -> (u32, u32) {
    match limit {
        0 => (BATCH, current),
        1..=BATCH => (limit, current),
        _ => (current, 0),
    }
}

/// 覚えた大きさ `kept` の答え。
///
/// # 契約
/// - 後: 覚えた大きさ。覚えていなければ (0, 0) @kani(gdi_bitmap_dimension) @test(sake::guests dcattr::the_default_host_matches_windows)
fn told_dimension(kept: Option<&[i32; 2]>) -> [i32; 2] {
    kept.copied().absent(Absent::Unset, [0, 0])
}

/// 二つの符号つきの語を書く。
fn write_pair(guest: &mut Guest<'_>, at: Va, [x, y]: [i32; 2]) -> Result<(), Halt> {
    refuse_fault(guest.write(at, &point_bytes(Point { x, y })), Gdi32Case::UnwritableOut)
}

/// `GetDCOrgEx`: 面の左上の画面の座標 (メモリ DC と画面は (0, 0)、ウィンドウはクライアントの左上) を書いて TRUE。
/// DC でないハンドルか NULL の出力先は何も書かずに FALSE。
///
/// # Errors
///
/// 書けない出力先と、DC のウィンドウが無い壊れた状態。
pub fn get_dc_org_ex(extras: Extras<'_>, (dc, out): (Hdc, Va)) -> Result<Answer, Halt> {
    let Extras { kept, mut guest, .. } = extras;
    let Some(surface) = kept.surface(Hgdi(dc.0)) else { return Ok(Answer::new(FALSE)) };
    if out.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    let origin = match asked_window(surface) {
        None => (0, 0),
        Some(pane) => kept.origin(pane).ok_or(Halt::Broken(Broken::State("DC のウィンドウが無い")))?,
    };
    write_pair(&mut guest, out, [origin.0, origin.1])?;
    Ok(Answer::new(TRUE))
}

/// `GdiSetBatchLimit`: 呼び出し元のスレッドの束ねる数を [`batch_step`] のとおりにして返す。
///
/// # Errors
///
/// 無い。
pub fn gdi_set_batch_limit(extras: Extras<'_>, (limit,): (Number,)) -> Result<Answer, Halt> {
    let Extras { kept, thread, .. } = extras;
    let (next, answer) = batch_step(kept.batch(thread).absent(Absent::Unset, BATCH), limit.0);
    kept.set_batch(thread, next);
    Ok(Answer::new(answer))
}

/// `GdiGetBatchLimit`: 呼び出し元のスレッドの束ねる数。
///
/// # Errors
///
/// 無い。
pub fn gdi_get_batch_limit(extras: Extras<'_>, (): ()) -> Result<Answer, Halt> {
    let Extras { kept, thread, .. } = extras;
    Ok(Answer::new(kept.batch(thread).absent(Absent::Unset, BATCH)))
}

/// `SetBitmapDimensionEx`: ビットマップなら大きさを覚え、`old` が NULL でなければ前の大きさを書いて TRUE。`old` へ
/// 書けなければ大きさは覚えて FALSE。ビットマップでなければ何も書かずに FALSE。
///
/// # Errors
///
/// 書く途中の、触れられないこと以外の失敗。
pub fn set_bitmap_dimension_ex(extras: Extras<'_>, (bitmap, width, height, old): (Hbitmap, Extent, Extent, Va)) -> Result<Answer, Halt> {
    let Extras { kept, mut guest, .. } = extras;
    let bitmap = Hgdi(bitmap.0);
    if !kept.is_bitmap(bitmap) {
        return Ok(Answer::new(FALSE));
    }
    let [x, y] = told_dimension(kept.dimension(bitmap).as_ref());
    // 大きさを覚えてから前の大きさを書く。
    kept.set_dimension(bitmap, [width.0, height.0]);
    if old.get() == 0 {
        return Ok(Answer::new(TRUE));
    }
    match guest.write(old, &point_bytes(Point { x, y })) {
        Ok(()) => Ok(Answer::new(TRUE)),
        Err(Halt::Fault(_)) => Ok(Answer::new(FALSE)),
        Err(other) => Err(other),
    }
}

/// `GetBitmapDimensionEx`: ビットマップなら覚えた大きさを書いて TRUE。ビットマップでないか出力先が NULL なら FALSE。
///
/// # Errors
///
/// NULL でない書けない出力先。
pub fn get_bitmap_dimension_ex(extras: Extras<'_>, (bitmap, out): (Hbitmap, Va)) -> Result<Answer, Halt> {
    let Extras { kept, mut guest, .. } = extras;
    let bitmap = Hgdi(bitmap.0);
    if !kept.is_bitmap(bitmap) || out.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    write_pair(&mut guest, out, told_dimension(kept.dimension(bitmap).as_ref()))?;
    Ok(Answer::new(TRUE))
}
