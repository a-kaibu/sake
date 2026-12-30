//! SelectObject と DIB の範囲の判断の証明。

use sake_geom::Size;
use sake_winapi::error::WinError;

use super::*;

/// SelectObject は、エラーを書くのはフォントを NULL の DC に選ぶときと消した DC だけで、NULL のオブジェクトを選ぶことはない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_select_choice() {
    let (dc, dead, object, font, gone): (u32, bool, u32, bool, bool) = kani::any();
    match choice(Selecting { dc, dead, object, font, gone }) {
        Choice::Fail(WinError::INVALID_HANDLE) => assert!(dc == 0 && font),
        Choice::Fail(error) => assert!(dead && (!gone || dc == 0) && error == WinError::INVALID_PARAMETER),
        Choice::Gone => assert!(gone && dc != 0),
        Choice::Nothing => assert!(object == 0 && !dead),
        Choice::Select => assert!(object != 0 && !dead && (!gone || dc == 0) && !(dc == 0 && font)),
    }
}

/// 画素の無い DIB は、幅が正でないか高さが 0 のもので、他は幅も行の数も 1 以上。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dib_without_pixels() {
    let (width, height): (i32, i32) = (kani::any(), kani::any());
    let pixels = i64::from(width).max(0) * i64::from(height).abs();
    assert_eq!(no_pixels(Size { width, height }), pixels == 0);
}

/// 任意の始まりと数と色表の長さで、色表の中に収まる範囲だけを答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_color_entries() {
    let (start, count, len): (usize, usize, usize) = (kani::any(), kani::any(), kani::any());
    match entries_of(Entries { start, count, len }) {
        Some((first, end)) => assert!(first == start && end - first == count && end <= len),
        None => assert!(start > len || count > len - start),
    }
}
