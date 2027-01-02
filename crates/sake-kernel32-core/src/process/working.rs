//! ワーキングセットの大きさの決まり (guest/procinfo.golden の set)。

use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// ページの大きさ。
const PAGE: u32 = 0x1000;
/// 置ける一番小さい大きさ (20 ページ)。
const FLOOR: u32 = 20 * PAGE;

/// ワーキングセットの大きさ (バイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Limits {
    /// 最小。
    pub least: u32,
    /// 最大。
    pub most: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self { least: 0x32000, most: 0x0015_9000 }
    }
}

/// `SetProcessWorkingSetSize` の大きさが起こすこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 何も変えずに成功する (両方 -1: ページを追い出すだけ)。
    Keep,
    /// この大きさにする。
    To(Limits),
    /// 誤った大きさ。
    Invalid,
}

sake_core::cases! {
    /// プロセスを調べる関数の、扱わない使い方。
    WorkingCase {
        ExitedProcess = "終わった子のプロセス",
        ExitedThread = "終わったスレッドのプロセス",
        BadHandleAndSize = "使えないハンドルと誤った引数の組",
        CrossingBelowFloor = "下の限りより小さくて最小が最大を超えるワーキングセット",
        DeviceOfOtherDrive = "C: の外の道筋のデバイスの形",
        NameTooLong = "長すぎる道筋",
    }
}

/// 大きさ `asked` を置くと起こること。
///
/// 両方 -1 はそのまま。どちらかが 0 なら誤り。他はそれぞれをページに切り下げて 20 ページ以上にし (最大の -1 はそのまま)、
/// 最小が最大を超えれば誤り。
///
/// # 契約
/// - 拒む: 切り下げた最小が切り下げた最大を超えるのに、20 ページ以上にすると超えない大きさは測っていない
/// - 後: 上の通りで、置く大きさは最小が最大以下 @test(measured_sizes) @kani(working_sizes)
///
/// # Errors
/// 上の拒むもの。
pub const fn resized(Limits { least, most }: Limits) -> Result<Change, WorkingCase> {
    if least == u32::MAX && most == u32::MAX {
        return Ok(Change::Keep);
    }
    if least == 0 || most == 0 {
        return Ok(Change::Invalid);
    }
    let (low, high) = (paged(least), if most == u32::MAX { most } else { paged(most) });
    let limits = Limits { least: floored(low), most: floored(high) };
    if limits.least > limits.most {
        Ok(Change::Invalid)
    } else if low > high {
        Err(WorkingCase::CrossingBelowFloor)
    } else {
        Ok(Change::To(limits))
    }
}

const fn paged(bytes: u32) -> u32 {
    bytes & !(PAGE - 1)
}

const fn floored(bytes: u32) -> u32 {
    if bytes < FLOOR { FLOOR } else { bytes }
}
