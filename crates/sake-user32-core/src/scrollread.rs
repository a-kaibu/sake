//! スクロールバーの範囲と位置を尋ねる関数 (user32 の `GetScrollInfo`・`GetScrollPos`・`GetScrollRange`)。
//!
//! 標準の棒は [`crate::scroll`] の覚え、SB_CTL は ScrollBar コントロールの持つ範囲を読む。Windows 実機の照合は
//! guest/scrollbar.golden・scrollbars.golden・scrollctl.golden・wizpop.golden。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::args::{Hwnd, ScrollBar};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::scroll::{Memory, Range, SIF_ALL, SIF_PAGE, SIF_POS, SIF_RANGE, SIF_TRACKPOS, SIZE, Scrolls, Side};
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// SB_CTL。
const SB_CTL: u32 = 2;
/// nTrackPos を持たない形の SCROLLINFO の大きさ。
const SIZE_WITHOUT_TRACK: u32 = 24;
/// SIF_DISABLENOSCROLL。GetScrollInfo では、尋ねる欄を足さない。
const SIF_DISABLENOSCROLL: u32 = 0x8;
/// 実機で確かめた fMask の旗。
const SIF_MEASURED: u32 = SIF_ALL | SIF_DISABLENOSCROLL;

/// `mask` が尋ねる欄の、SCROLLINFO の先頭からの位置と値。つまみの位置は位置と同じ。
pub(crate) fn asked(range: Range, mask: u32) -> impl Iterator<Item = (u32, u32)> {
    let Range { min, max, page, pos } = range;
    let pos = pos.cast_unsigned();
    [
        (SIF_RANGE, 8, min.cast_unsigned()),
        (SIF_RANGE, 12, max.cast_unsigned()),
        (SIF_PAGE, 16, page),
        (SIF_POS, 20, pos),
        (SIF_TRACKPOS, 24, pos),
    ]
    .into_iter()
    .filter(move |&(flag, ..)| mask & flag != 0)
    .map(|(_, at, value)| (at, value))
}

/// ScrollBar コントロールの持つ範囲。
pub trait Controls {
    /// `hwnd` が ScrollBar コントロールなら、その範囲。
    fn range(&self, hwnd: Hwnd) -> Option<Range>;
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 標準の棒の覚え。
    pub scrolls: &'a Scrolls,
    /// ScrollBar コントロール。
    pub controls: &'a dyn Controls,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// SB_CTL の相手の範囲。
fn named(controls: &dyn Controls, hwnd: Hwnd) -> Result<Range, Halt> {
    controls.range(hwnd).ok_or_else(|| Halt::Refused(Case::from(User32Case::ScrollOtherBar)))
}

/// `GetScrollPos`。
///
/// # Errors
///
/// ScrollBar でないウィンドウへの SB_CTL と、表に無くても本当のウィンドウである番号。
///
/// # 契約
/// - 後: 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE、無いバーは 0 と ERROR_INVALID_PARAMETER、覚えが無いか捨てた後なら 0 と ERROR_NO_SCROLLBARS。有れば位置を返し、最後のエラーは変えない @test(a_held_position_is_answered) @test(sake::guests wizpop::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows)
pub fn get_scroll_pos(view: View<'_>, (hwnd, bar): (Hwnd, ScrollBar)) -> Result<Answer, Halt> {
    if bar.0 == SB_CTL {
        return Ok(Answer::new(named(view.controls, hwnd)?.pos.cast_unsigned()));
    }
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, 0);
    }
    let Some(side) = Side::of(bar.0) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)) };
    match view.scrolls.of(hwnd).memory {
        Memory::Held(ranges) => Ok(Answer::new(ranges.get(side).pos.cast_unsigned())),
        Memory::Erased | Memory::Absent => Ok(Answer::fail(WinError::NO_SCROLLBARS, 0)),
    }
}

/// `GetScrollRange`。
///
/// # Errors
///
/// 書けない受け取り先は access violation。覚えを捨てた後と、ScrollBar でないウィンドウへの SB_CTL は断る。
///
/// # 契約
/// - 後: 無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE、無いバーは FALSE と ERROR_INVALID_PARAMETER で、何も書かない。覚えが無ければ 0 と 0 を書いて TRUE と ERROR_NO_SCROLLBARS。有れば最小と最大を書いて TRUE @test(a_missing_memory_writes_zeros) @test(sake::guests scrollbar::the_default_host_matches_windows) @test(sake::guests scrollctl::the_default_host_matches_windows)
pub fn get_scroll_range(mut view: View<'_>, (hwnd, bar, min, max): (Hwnd, ScrollBar, Va, Va)) -> Result<Answer, Halt> {
    if bar.0 == SB_CTL {
        let range = named(view.controls, hwnd)?;
        for (to, value) in [(min, range.min), (max, range.max)] {
            view.guest.write(to, &value.to_le_bytes())?;
        }
        return Ok(Answer::new(if range.max >= range.min { TRUE } else { FALSE }));
    }
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, FALSE);
    }
    let memory = view.scrolls.of(hwnd).memory;
    let Some(side) = Side::of(bar.0) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    let (range, held) = match memory {
        Memory::Absent => ((0, 0), false),
        Memory::Erased => return Err(Halt::Refused(Case::from(User32Case::ScrollAfterErase))),
        Memory::Held(ranges) => {
            let range = ranges.get(side);
            ((range.min, range.max), true)
        }
    };
    for (to, value) in [(min, range.0), (max, range.1)] {
        view.guest.write(to, &value.to_le_bytes())?;
    }
    Ok(if held { Answer::new(TRUE) } else { Answer::fail(WinError::NO_SCROLLBARS, TRUE) })
}

/// `GetScrollInfo`。
///
/// # Errors
///
/// 触れられない SCROLLINFO は access violation。SB_CTL と、大きさが 24 でも 28 でもないか、mask が SIF_ALL | SIF_DISABLENOSCROLL の外の旗を持つ SCROLLINFO は断る。
///
/// # 契約
/// - 後: 無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE、無いバーは FALSE と ERROR_INVALID_PARAMETER。覚えが無ければ何も書かずに FALSE と ERROR_NO_SCROLLBARS。有って mask に SIF_ALL の旗が一つも無ければ、何も書かずに FALSE。他は mask が尋ねる欄だけを書いて TRUE (つまみの位置は位置と同じで、大きさ 24 にも書く)。FALSE と TRUE では最後のエラーを変えない @test(a_held_info_is_written) @test(only_the_asked_fields_are_written) @test(sake::guests scrollask::the_default_host_matches_windows) @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests wizform::the_default_host_matches_windows)
pub fn get_scroll_info(mut view: View<'_>, (hwnd, bar, info): (Hwnd, ScrollBar, Va)) -> Result<Answer, Halt> {
    if bar.0 == SB_CTL {
        return Err(Halt::Refused(Case::from(User32Case::ScrollOtherBar)));
    }
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, FALSE);
    }
    let scroll = view.scrolls.of(hwnd);
    let Some(side) = Side::of(bar.0) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    let [size, mask] = view.guest.words::<2>(info)?;
    if !matches!(size, SIZE | SIZE_WITHOUT_TRACK) || mask & !SIF_MEASURED != 0 {
        return Err(Halt::Refused(Case::from(User32Case::ScrollOtherCall)));
    }
    let Some(ranges) = scroll.memory.shown() else { return Ok(Answer::fail(WinError::NO_SCROLLBARS, FALSE)) };
    if mask & SIF_ALL == 0 {
        return Ok(Answer::new(FALSE));
    }
    for (at, value) in asked(ranges.get(side), mask) {
        view.guest.write(info.wrapping_add(at), &value.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}
