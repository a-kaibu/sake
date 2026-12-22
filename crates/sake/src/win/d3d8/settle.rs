//! D3DPRESENT_PARAMETERS (Direct3D 8 の 13 語) と振る舞いの旗の検査。状態を持たない。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden) の検査は二段: 形式 0・旗 2・窓での間隔と更新の速さは何も変えずに拒む。他の拒み方は裏の面の
//! 数を書き戻し、最後のエラーを ERROR_ACCESS_DENIED にする (成功しても同じ)。

use super::adapter::samples;
use crate::win::cases::D3d8Case;
use crate::win::d3d::Answer;

/// D3DPRESENT_PARAMETERS の語の数。
pub(super) const PRESENT: usize = 13;
/// D3DSWAPEFFECT_DISCARD。
pub(super) const DISCARD: u32 = 1;
/// D3DSWAPEFFECT_COPY_VSYNC。
const COPY_VSYNC: u32 = 4;
/// 裏の面の数の限り。
const MOST_BACKS: u32 = 3;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Frame {
    /// 幅。0 なら窓のクライアント領域。
    pub(super) width: u32,
    /// 高さ。0 なら窓のクライアント領域。
    pub(super) height: u32,
    /// 裏の面の形式。
    pub(super) format: u32,
    /// 裏の面の数。
    pub(super) count: u32,
    /// 標本の数。
    pub(super) samples: u32,
    /// 表への出し方 (D3DSWAPEFFECT)。
    pub(super) swap: u32,
    /// 描く窓。0 なら装置の窓。
    pub(super) window: u32,
    /// 自動の深度の面の形式。
    pub(super) depth: Option<u32>,
}

/// 検査の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// 何も変えずに拒む。
    Refused,
    /// 裏の面の数を書き戻して拒む。
    Corrected(u32),
    /// 受ける。
    Accepted(Frame),
}

/// 頼みの語 `words` を検査する。
///
/// # 契約
/// - 拒む: 全画面と、測っていない標本の数・旗・間隔・表への出し方なら理由
/// - 後: 実機の検査の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn([u32; PRESENT], Purpose) -> Result<Verdict, D3d8Case>)]
pub(super) fn settle(words: [u32; PRESENT], purpose: Purpose) -> Result<Verdict, D3d8Case> {
    let [width, height, format, asked, count_of_samples, swap, window, windowed, depth, depth_format, flags, refresh, interval] = words;
    if windowed == 0 {
        return Err(D3d8Case::FullScreen);
    }
    if purpose == Purpose::Chain && (flags > 1 || refresh != 0 || interval > 1) {
        return Err(D3d8Case::PresentFlip);
    }
    let odd = match purpose {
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
    let made = Frame { width, height, format, count, samples: count_of_samples, swap, window, depth: (depth != 0 && purpose != Purpose::Chain).then_some(depth_format) };
    let sampled = count_of_samples == 0 || (swap == DISCARD && samples(1, format, true, count_of_samples).ok_or(D3d8Case::SurfaceShape)? == Answer::Ok);
    let fits = (asked == count || (asked, count) == (0, 1)) && matches!(format, 21 | 22) && matches!(made.depth, None | Some(70 | 75 | 77 | 80));
    Ok(if sampled && fits { Verdict::Accepted(made) } else { Verdict::Corrected(count) })
}

/// 表への出し方 `swap` で頼んだ裏の面の数 `asked` を直した数。
///
/// # 契約
/// - 拒む: 無い出し方なら `None`
/// - 後: 0 は 1、写す出し方 (3 と 4) は 1 まで、他は 3 まで @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_back_counts)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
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
#[flux_rs::spec(fn(u32) -> Behavior)]
pub(super) const fn behavior(flags: u32) -> Behavior {
    match (flags & (SOFTWARE | HARDWARE | MIXED), flags & PUREDEVICE) {
        (SOFTWARE | MIXED, 0) | (HARDWARE, _) => Behavior::Accepted,
        (SOFTWARE | MIXED, _) => Behavior::Impure,
        _ => Behavior::Refused,
    }
}
