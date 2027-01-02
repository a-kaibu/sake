//! D3DPRESENT_PARAMETERS (Direct3D 8 の 13 語) の検査。状態を持たない。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden) の検査は二段: 形式 0・旗 2・窓での間隔と更新の速さは何も変えずに拒む。他の拒み方は裏の面の
//! 数を書き戻し、最後のエラーを ERROR_ACCESS_DENIED にする (成功しても同じ)。

#[cfg(test)]
pub(crate) mod tests;

use sake_host::screen::Screen;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::adapter::Tables;
use crate::common::queries::{DeviceType, SampleQuery};
use super::cases::D3d8Case;
use crate::common::Answer;

/// D3DPRESENT_PARAMETERS の語の数。
pub const PRESENT: usize = 13;
/// D3DSWAPEFFECT_DISCARD。
pub const DISCARD: u32 = 1;
/// D3DSWAPEFFECT_COPY_VSYNC。
const COPY_VSYNC: u32 = 4;
/// 裏の面の数の限り。
const MOST_BACKS: u32 = 3;
/// D3DPRESENTFLAG_LOCKABLE_BACKBUFFER。
const LOCKABLE: u32 = 1;
/// Reset で測った旗の限り。
const RESET_FLAGS: u32 = 4;
/// D3DFMT_X8R8G8B8。
const X8R8G8B8: u32 = 22;
/// D3DFMT_R5G6B5。
const R5G6B5: u32 = 23;
/// D3DPRESENT_INTERVAL_IMMEDIATE。
const IMMEDIATE: u32 = 0x8000_0000;
/// 画面の一覧の更新の速さ。
pub(super) const MODE_REFRESH: u32 = 0x40;

/// 何を作るための検査か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// 新しい装置 (CreateDevice)。
    Device,
    /// 作り直し (Reset)。旗と更新の速さと間隔を見ない。
    Reset,
    /// 追加のスワップチェーン。間隔と自動の深度の面を見ない。
    Chain,
}

/// 受けた頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Frame {
    /// 幅。0 なら窓のクライアント領域。
    pub width: u32,
    /// 高さ。0 なら窓のクライアント領域。
    pub height: u32,
    /// 裏の面の形式。
    pub format: u32,
    /// 裏の面の数。
    pub count: u32,
    /// 標本の数。
    pub samples: u32,
    /// 表への出し方 (D3DSWAPEFFECT)。
    pub swap: u32,
    /// 描く窓。0 なら装置の窓。
    pub window: u32,
    /// 自動の深度の面の形式。
    pub depth: Option<u32>,
    /// 全画面か。
    pub full: bool,
    /// 裏の面を Lock できるか (D3DPRESENTFLAG_LOCKABLE_BACKBUFFER)。
    pub lockable: bool,
}

/// 検査の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 何も変えずに拒む。
    Refused,
    /// 全画面の画面の大きさか形式か更新の速さが無いので、画面の設定を今のものに戻して拒む (WM_DISPLAYCHANGE が届く)。
    Unmoded,
    /// 裏の面の数を書き戻して拒む。
    Corrected(u32),
    /// 受ける。
    Accepted(Frame),
}

/// 頼みの語 `words` を、アダプターの表 `tables` で検査する。
///
/// # 契約
/// - 拒む: 追加のスワップチェーンの全画面と、測っていない標本の数・旗・間隔・表への出し方なら理由
/// - 後: 実機の検査の答え @test(tests::an_accepted_request_is_one_the_runtime_can_make) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn settle(tables: &Tables, words: [u32; PRESENT], purpose: Purpose) -> Result<Verdict, D3d8Case> {
    let [width, height, format, asked, count_of_samples, swap, window, windowed, depth, depth_format, flags, refresh, interval] = words;
    let full = windowed == 0;
    if full && purpose == Purpose::Chain {
        return Err(D3d8Case::FullScreen);
    }
    if purpose == Purpose::Chain && (flags > 1 || refresh != 0 || interval > 1) {
        return Err(D3d8Case::PresentFlip);
    }
    let odd = match purpose {
        Purpose::Device if full => flags > 1 || !matches!(interval, 0 | 1 | 2 | 4 | 8 | IMMEDIATE),
        Purpose::Reset if full => flags > 1,
        Purpose::Device => flags > 1 || refresh != 0 || interval != 0,
        Purpose::Reset if flags > RESET_FLAGS => return Err(D3d8Case::PresentFlip),
        Purpose::Reset | Purpose::Chain => false,
    };
    if format == 0 || odd {
        return Ok(Verdict::Refused);
    }
    let Some(count) = settled_count(Backs { asked, swap }) else {
        return Ok(Verdict::Corrected(asked));
    };
    let format = replaced_format(words).absent(Absent::Declined, format);
    let moded = if full { moded(tables, (width, height), format, refresh)? } else { true };
    if !moded {
        return Ok(Verdict::Unmoded);
    }
    let made = Frame { width, height, format, count, samples: count_of_samples, swap, window, depth: (depth != 0 && purpose != Purpose::Chain).then_some(depth_format), full, lockable: flags & LOCKABLE != 0 };
    let sampled = count_of_samples == 0 || (swap == DISCARD && tables.samples(SampleQuery { device: DeviceType(1), format, windowed: true, count: count_of_samples }).ok_or(D3d8Case::SurfaceShape)? == Answer::Ok);
    let fits = (asked == count || (asked, count) == (0, 1)) && matches!(format, 21 | 22) && matches!(made.depth, None | Some(70 | 75 | 77 | 80));
    Ok(if sampled && fits { Verdict::Accepted(made) } else { Verdict::Corrected(count) })
}

/// 全画面の頼みの語 `words` の更新の速さ。0 は画面の一覧の速さ。
///
/// # 契約
/// - 後: 0 なら 64、他は頼みの値 @test(tests::a_zero_refresh_is_the_listed_one)
#[must_use]
pub const fn mode_refresh(words: [u32; PRESENT]) -> u32 {
    let [.., refresh, _] = words;
    if refresh == 0 { MODE_REFRESH } else { refresh }
}

/// 全画面の R5G6B5 の頼みは X8R8G8B8 に置き換える (Windows 実機は頼みの語へも書き戻す。画面の設定が無くて拒むときも)。
///
/// # 契約
/// - 後: 全画面で形式が 23 なら 22、他は `None` @test(tests::only_a_full_screen_565_request_is_replaced) @test(sake::guests d3d8full::the_default_host_matches_windows)
#[must_use]
pub const fn replaced_format(words: [u32; PRESENT]) -> Option<u32> {
    let [_, _, format, _, _, _, _, windowed, ..] = words;
    if windowed == 0 && format == R5G6B5 { Some(X8R8G8B8) } else { None }
}

/// 全画面の頼みの画面の設定があるか。
///
/// # 契約
/// - 拒む: 画面の一覧にあるが sake の画面の大きさでないものなら理由
/// - 後: 画面の一覧に大きさがあり、形式が画面の形式 (X8R8G8B8 とアルファ付き) で更新の速さが 0 か一覧の速さ以上なら真、大きさか形式が無いか速さが足りなければ偽 @test(sake::guests d3d8full::the_default_host_matches_windows)
fn moded(tables: &Tables, size: (u32, u32), format: u32, refresh: u32) -> Result<bool, D3d8Case> {
    if !tables.mode_sizes().any(|mode| mode == size) || (refresh != 0 && refresh < MODE_REFRESH) || !matches!(format, 21 | 22) {
        return Ok(false);
    }
    let shown = Screen::sized(sake_raster::geom::Size { width: size.0, height: size.1 }).is_some();
    if !shown {
        return Err(D3d8Case::SurfaceShape);
    }
    Ok(true)
}

/// 頼んだ裏の面。
#[derive(Clone, Copy, Debug)]
pub struct Backs {
    /// 数。
    pub asked: u32,
    /// 表への出し方 (D3DSWAPEFFECT)。
    pub swap: u32,
}

/// 裏の面の頼み `backs` を直した数。
///
/// # 契約
/// - 拒む: 無い出し方なら `None`
/// - 後: 0 は 1、写す出し方 (3 と 4) は 1 まで、他は 3 まで @test(tests::the_back_count_stays_within_the_swap_effect) @test(sake::guests d3d8init::the_default_host_matches_windows) @kani(d3d8_back_counts)
#[must_use]
pub const fn settled_count(backs: Backs) -> Option<u32> {
    let Backs { asked, swap } = backs;
    let most = match swap {
        1 | 2 => MOST_BACKS,
        3 | COPY_VSYNC => 1,
        _ => return None,
    };
    Some(if asked == 0 { 1 } else if asked > most { most } else { asked })
}
