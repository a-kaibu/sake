//! BeginPaint (Windows 実機 guest/clipchild.golden・childshow.golden・gui.golden)。
//!
//! 更新の領域を取り出して空にし、子の下を除いた所へ描く DC を作る。消去を求められていて描く所が残れば WM_ERASEBKGND を送ってから
//! PAINTSTRUCT を書く。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_gdi32_core::surface::Region;
use sake_geom::Rect;
use sake_num::{Absent, Clamped, OrAbsent};
use sake_winapi::args::Hwnd;
use sake_winapi::portable::PaintStructAt;
use sake_winapi::step::{Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::paints::Paints;
use crate::windows::Windows;

/// PAINTSTRUCT の、sake が書く部分の長さ (hdc・fErase・rcPaint・fRestore・fIncUpdate)。
pub const HEAD: usize = 32;

/// BeginPaint の状態。
pub struct Beginning<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 描き直しの状態。
    pub paints: &'a mut Paints,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 子の下を除いた後の、描く所の知らせ。
#[derive(Debug, PartialEq, Eq)]
pub struct Beginnings {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// PAINTSTRUCT の番地。
    pub out: PaintStructAt,
    /// 描く所 (クライアントの座標)。
    pub update: Region,
    /// 見せてから枠を描いていない子の WM_NCPAINT の領域を作るか。
    pub frame: NcPaint,
    /// WM_ERASEBKGND を送るか。
    pub erase: Erasing,
}

/// 枠を描くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NcPaint {
    /// 枠は描いてある。
    Painted,
    /// これから描く。
    Unpainted,
}

/// 消去を送るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erasing {
    /// 送らない。
    Skip,
    /// 送る。
    Send,
}

impl Ask for Beginnings {
    type Reply = ();
}

impl Beginning<'_> {
    /// 更新の領域を取り出して、子の下を除いた描く所を返す。描く所が残らなければ消去は済んだことにする。
    fn take(&mut self, hwnd: Hwnd, out: PaintStructAt) -> Result<Beginnings, Halt> {
        let window = self.windows.get(&hwnd).ok_or(Halt::Refused(Case::from(User32Case::MissingWindow)))?;
        if window.thread != self.thread {
            return Err(Halt::Refused(Case::from(User32Case::OtherThreadsWindow)));
        }
        let lost = Halt::Broken(Broken::State("ウィンドウが無い"));
        let paint = self.paints.get_mut(hwnd).ok_or(lost)?;
        // 更新の領域は BeginPaint で空になり、DC はその領域だけへ描く (Windows 実機: 離れた二つの矩形の間は描かれない)。
        let update = paint.update.take();
        let erase = paint.erase;
        let frame = if paint.border.painted() { NcPaint::Unpainted } else { NcPaint::Painted };
        let update = self.windows.uncovered(hwnd, update);
        // 子の下に隠れて描く所の残らないウィンドウは、消去を済んだことにする (Windows 実機 guest/clipchild.golden の inside.erase)。
        let covered = erase && update.is_empty();
        if covered {
            let paint = self.paints.get_mut(hwnd).ok_or(Halt::Broken(Broken::State("ウィンドウが無い")))?;
            paint.erase = false;
            paint.unerased = false;
        }
        let erase = if erase && !covered { Erasing::Send } else { Erasing::Skip };
        Ok(Beginnings { hwnd, out, update, frame, erase })
    }
}

/// `BeginPaint(hWnd, lpPaint)`。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでなければ `End`
/// - 後: 更新の領域を空にして、子の下を除いた描く所を DLL へ頼む @test(the_update_is_taken_once_and_children_are_left_out) @test(sake::guests childshow::the_default_host_matches_windows) @test(sake::guests clipchild::the_default_host_matches_windows)
pub struct BeginPaint;

impl Operation for BeginPaint {
    type Args = (Hwnd, PaintStructAt);
    type State<'a> = Beginning<'a>;
    type Ask = Beginnings;
    type Next = ();

    fn start(mut view: Beginning<'_>, (hwnd, out): Self::Args) -> Result<Step<Beginnings, ()>, Halt> {
        Ok(Step::Ask(view.take(hwnd, out)?, ()))
    }

    fn resume(_: Beginning<'_>, (): (), (): ()) -> Result<Step<Beginnings, ()>, Halt> {
        Err(Halt::Broken(Broken::State("BeginPaint は頼みから戻らない")))
    }
}

/// `update` を囲む矩形 (rcPaint)。空なら 0。
///
/// # 契約
/// - 後: 矩形は領域の全てを囲む、端の接する最小のもの (i32 に収める) @test(the_paint_rectangle_bounds_every_part)
#[must_use]
pub fn paint_rect(update: &Region) -> Rect<i32> {
    update
        .bounds()
        .map(|area| {
            let side = |value: i64| i32::clamped(value);
            Rect { left: side(area.left), top: side(area.top), right: side(area.right), bottom: side(area.bottom) }
        })
        .absent_default(Absent::Empty)
}

/// 消去の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erased {
    /// 消した (fErase は 0)。
    Done,
    /// 消さなかった (fErase は 1)。
    Left,
}

/// 32 ビットの PAINTSTRUCT の先頭。rgbReserved の前まで。
///
/// # 契約
/// - 後: hdc・fErase・rcPaint の順で、残りは 0 @test(the_paint_struct_head_lays_out_its_fields)
#[must_use]
pub fn head(dc: u32, erased: Erased, rect: Rect<i32>) -> [u8; HEAD] {
    let mut out = [0; HEAD];
    let words = [dc, u32::from(erased == Erased::Left)];
    for (slot, byte) in out.iter_mut().zip(words.into_iter().flat_map(u32::to_le_bytes).chain(rect.bytes())) {
        *slot = byte;
    }
    out
}
