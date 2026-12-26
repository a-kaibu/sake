//! D3DPRESENT_PARAMETERS (Direct3D 8 の 13 語) と振る舞いの旗の検査。状態を持たない。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden) の検査は二段: 形式 0・旗 2・窓での間隔と更新の速さは何も変えずに拒む。他の拒み方は裏の面の
//! 数を書き戻し、最後のエラーを ERROR_ACCESS_DENIED にする (成功しても同じ)。

use sake_num::{Absent, OrAbsent as _};
use super::adapter::{mode_sizes, samples};
use sake::run::Screen;
use sake_save::Save;
use crate::d3d8::cases::D3d8Case;
use sake_d3d9_core::common::Answer;

/// D3DPRESENT_PARAMETERS の語の数。
pub(super) const PRESENT: usize = 13;
/// D3DSWAPEFFECT_DISCARD。
pub(super) const DISCARD: u32 = 1;
/// D3DSWAPEFFECT_COPY_VSYNC。
const COPY_VSYNC: u32 = 4;
/// 裏の面の数の限り。
const MOST_BACKS: u32 = 3;
/// D3DPRESENTFLAG_LOCKABLE_BACKBUFFER。
const LOCKABLE: u32 = 1;
/// Reset で測った旗の限り。
const RESET_FLAGS: u32 = 4;
/// D3DCREATE_PUREDEVICE。
const PUREDEVICE: u32 = 0x10;
/// D3DCREATE_SOFTWARE_VERTEXPROCESSING。
pub(super) const SOFTWARE: u32 = 0x20;
/// D3DCREATE_HARDWARE_VERTEXPROCESSING。
const HARDWARE: u32 = 0x40;
/// D3DCREATE_MIXED_VERTEXPROCESSING。
const MIXED: u32 = 0x80;

/// 何を作るための検査か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Purpose {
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
    #[save(1)]
    pub(super) width: u32,
    /// 高さ。0 なら窓のクライアント領域。
    #[save(2)]
    pub(super) height: u32,
    /// 裏の面の形式。
    #[save(3)]
    pub(super) format: u32,
    /// 裏の面の数。
    #[save(4)]
    pub(super) count: u32,
    /// 標本の数。
    #[save(5)]
    pub(super) samples: u32,
    /// 表への出し方 (D3DSWAPEFFECT)。
    #[save(6)]
    pub(super) swap: u32,
    /// 描く窓。0 なら装置の窓。
    #[save(7)]
    pub(super) window: u32,
    /// 自動の深度の面の形式。
    #[save(8)]
    pub(super) depth: Option<u32>,
    /// 全画面か。
    #[save(9, absent = false)]
    pub(super) full: bool,
    /// 裏の面を Lock できるか (D3DPRESENTFLAG_LOCKABLE_BACKBUFFER)。
    #[save(10, absent = false)]
    pub(super) lockable: bool,
}

/// 検査の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// 何も変えずに拒む。
    Refused,
    /// 全画面の画面の大きさか形式か更新の速さが無いので、画面の設定を今のものに戻して拒む (WM_DISPLAYCHANGE が届く)。
    Unmoded,
    /// 裏の面の数を書き戻して拒む。
    Corrected(u32),
    /// 受ける。
    Accepted(Frame),
}

/// 頼みの語 `words` を検査する。
///
/// # 契約
/// - 拒む: 追加のスワップチェーンの全画面と、測っていない標本の数・旗・間隔・表への出し方なら理由
/// - 後: 実機の検査の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(super) fn settle(words: [u32; PRESENT], purpose: Purpose) -> Result<Verdict, D3d8Case> {
    let [width, height, format, asked, count_of_samples, swap, window, windowed, depth, depth_format, flags, refresh, interval] = words;
    let full = windowed == 0;
    if full && purpose == Purpose::Chain {
        return Err(D3d8Case::FullScreen);
    }
    if purpose == Purpose::Chain && (flags > 1 || refresh != 0 || interval > 1) {
        return Err(D3d8Case::PresentFlip);
    }
    let odd = match purpose {
        Purpose::Device | Purpose::Reset if full => flags > 1 || interval == UNKNOWN_INTERVAL,
        Purpose::Device => flags > 1 || refresh != 0 || interval != 0,
        Purpose::Reset if flags > RESET_FLAGS => return Err(D3d8Case::PresentFlip),
        Purpose::Reset | Purpose::Chain => false,
    };
    if format == 0 || odd {
        return Ok(Verdict::Refused);
    }
    let Some(count) = settled_count(asked, swap) else {
        return Ok(Verdict::Corrected(asked));
    };
    let format = replaced_format(words).absent(Absent::Declined, format);
    let moded = if full { moded((width, height), format, refresh, interval)? } else { true };
    if !moded {
        return Ok(Verdict::Unmoded);
    }
    let made = Frame { width, height, format, count, samples: count_of_samples, swap, window, depth: (depth != 0 && purpose != Purpose::Chain).then_some(depth_format), full, lockable: flags & LOCKABLE != 0 };
    let sampled = count_of_samples == 0 || (swap == DISCARD && samples(1, format, true, count_of_samples).ok_or(D3d8Case::SurfaceShape)? == Answer::Ok);
    let fits = (asked == count || (asked, count) == (0, 1)) && matches!(format, 21 | 22) && matches!(made.depth, None | Some(70 | 75 | 77 | 80));
    Ok(if sampled && fits { Verdict::Accepted(made) } else { Verdict::Corrected(count) })
}

/// 全画面の R5G6B5 の頼みは X8R8G8B8 に置き換える (Windows 実機は頼みの語へも書き戻す。画面の設定が無くて拒むときも)。
///
/// # 契約
/// - 後: 全画面で形式が 23 なら 22、他は `None` @test(sake::guests d3d8full::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (語を比べるだけ)
pub(super) const fn replaced_format(words: [u32; PRESENT]) -> Option<u32> {
    let [_, _, format, _, _, _, _, windowed, ..] = words;
    if windowed == 0 && format == R5G6B5 { Some(X8R8G8B8) } else { None }
}

/// D3DFMT_X8R8G8B8。
const X8R8G8B8: u32 = 22;
/// D3DFMT_R5G6B5。
const R5G6B5: u32 = 23;
/// D3DPRESENT_INTERVAL_IMMEDIATE。
const IMMEDIATE: u32 = 0x8000_0000;
/// 値の無い間隔 (Windows 実機は拒む)。
const UNKNOWN_INTERVAL: u32 = 5;

/// 全画面の頼みの画面の設定があるか。
///
/// # 契約
/// - 拒む: 画面の一覧にあるが sake の画面の大きさでないもの、測っていない間隔なら理由
/// - 後: 画面の一覧に大きさがあり、形式が画面の形式 (X8R8G8B8 とアルファ付き) で更新の速さが 0 か一覧のものなら真、大きさか形式か更新の速さが無ければ偽 @test(sake::guests d3d8full::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
fn moded(size: (u32, u32), format: u32, refresh: u32, interval: u32) -> Result<bool, D3d8Case> {
    if !mode_sizes().any(|mode| mode == size) || (refresh != 0 && refresh != MODE_REFRESH) || !matches!(format, 21 | 22) {
        return Ok(false);
    }
    let shown = Screen::sized(sake::win::geom::Size { width: size.0, height: size.1 }).is_some();
    if !shown || !matches!(interval, 0 | 1 | IMMEDIATE) {
        return Err(D3d8Case::SurfaceShape);
    }
    Ok(true)
}

/// 画面の一覧の更新の速さ。
const MODE_REFRESH: u32 = 0x40;

/// 表への出し方 `swap` で頼んだ裏の面の数 `asked` を直した数。
///
/// # 契約
/// - 拒む: 無い出し方なら `None`
/// - 後: 0 は 1、写す出し方 (3 と 4) は 1 まで、他は 3 まで @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_back_counts)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(super) const fn settled_count(asked: u32, swap: u32) -> Option<u32> {
    let most = match swap {
        1 | 2 => MOST_BACKS,
        3 | COPY_VSYNC => 1,
        _ => return None,
    };
    Some(if asked == 0 { 1 } else if asked > most { most } else { asked })
}

/// 振る舞いの旗の検査の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Behavior {
    /// 受ける。
    Accepted,
    /// 最後のエラーを変えずに拒む。
    Refused,
    /// 最後のエラーを 0 にして拒む。
    Impure,
}

/// 振る舞いの旗 `flags` の検査。
///
/// # 契約
/// - 後: 頂点の処理の旗 (0x20・0x40・0x80) が丁度一つで、D3DCREATE_PUREDEVICE はハードウェアの処理とだけなら受ける @test(sake::guests d3d8init::the_default_host_matches_windows) @kani(d3d8_behaviors)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(super) const fn behavior(flags: u32) -> Behavior {
    match (flags & (SOFTWARE | HARDWARE | MIXED), flags & PUREDEVICE) {
        (SOFTWARE | MIXED, 0) | (HARDWARE, _) => Behavior::Accepted,
        (SOFTWARE | MIXED, _) => Behavior::Impure,
        _ => Behavior::Refused,
    }
}
