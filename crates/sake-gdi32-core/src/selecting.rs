//! SelectObject の先に決まることと、DIB の大きさと色表の範囲の判断。

use sake_geom::Size;
use sake_winapi::error::WinError;

pub mod calls;
#[cfg(kani)]
mod proofs;

/// 色表の書き換える範囲の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entries {
    /// 始まりの番号。
    pub start: usize,
    /// 数。
    pub count: usize,
    /// 色表の長さ。
    pub len: usize,
}

/// 幅 `width`、高さ `height` (負なら上の行から) の DIB に画素が無いか (Windows 実機 guest/dibdevice.golden の section.*)。
///
/// # 契約
/// - 後: 幅が 0 以下か、高さが 0 なら真 @test(sake::guests dibdevice::the_default_host_matches_windows) @kani(gdi_dib_without_pixels)
#[must_use]
pub const fn no_pixels(Size { width, height }: Size<i32>) -> bool {
    width <= 0 || height == 0
}

/// SelectObject の、DC とオブジェクトの中身を見る前に決まること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// 最後のエラーを書いて NULL を返す。
    Fail(WinError),
    /// 消したオブジェクト: 消した DC でも、最後のエラーを変えずに NULL を返す。
    Gone,
    /// 生きている DC なら、何も選ばず最後のエラーも変えずに NULL を返す。
    Nothing,
    /// オブジェクトを DC に選ぶ。
    Select,
}

/// SelectObject の引数と、その DC とオブジェクトのこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selecting {
    /// DC のハンドル。
    pub dc: u32,
    /// DC は DeleteDC で消したものか。
    pub dead: bool,
    /// 選ぶオブジェクトのハンドル。
    pub object: u32,
    /// オブジェクトはフォントか。
    pub font: bool,
    /// オブジェクトは消したものか。
    pub gone: bool,
}

/// DC `dc` (`dead` は DeleteDC で消したもの) へオブジェクト `object` (`font` はフォント、`gone` は消したもの) を選ぶときに、先に決まること。
///
/// # 契約
/// - 後: フォントを NULL の DC に選べば ERROR_INVALID_HANDLE (guest/fontselect.golden の null.dc)、NULL でない DC に消したオブジェクトなら `Gone` (guest/gdirandom.golden)、消した DC は ERROR_INVALID_PARAMETER (dead.dc)、NULL のオブジェクトは `Nothing` (guest/dibdevice.golden の select.null)、他は `Select` @kani(gdi_select_choice) @test(sake::guests fontselect::the_default_host_matches_windows) @test(sake::guests dibdevice::the_default_host_matches_windows)
#[must_use]
pub const fn choice(Selecting { dc, dead, object, font, gone }: Selecting) -> Choice {
    if dc == 0 && font {
        Choice::Fail(WinError::INVALID_HANDLE)
    } else if dc != 0 && gone {
        Choice::Gone
    } else if dead {
        Choice::Fail(WinError::INVALID_PARAMETER)
    } else if object == 0 {
        Choice::Nothing
    } else {
        Choice::Select
    }
}

/// `len` 個の色表の、`start` から `count` 個の範囲。
///
/// # 契約
/// - 拒む: 色表の外に掛かれば `None`
/// - 後: `start` と `start + count` @kani(gdi_color_entries)
#[must_use]
pub fn entries_of(Entries { start, count, len }: Entries) -> Option<(usize, usize)> {
    start.checked_add(count).filter(|end| *end <= len).map(|end| (start, end))
}
