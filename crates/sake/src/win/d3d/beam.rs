//! 表示の走査線の位置 (Direct3D 8 と 9 の GetRasterStatus)。

use crate::end::End;
use crate::win::state;

/// 一枚の表示の走査線の数。実機で一枚のうち見えない間の割合と、見える間の最後の走査線から。
const LINES: u64 = 834;
/// 走査線の番号の見える数。表示の高さ 768 より多い (実機は 798 番まで答えた)。
const SHOWN: u64 = 799;

/// 時刻 `nanos` の、毎秒 `rate` 枚の表示の (垂直の帰線の間か, 走査線)。
///
/// # 契約
/// - 拒む: 更新の速さが 0 なら `None`
/// - 後: 一枚の初めの [`SHOWN`] / [`LINES`] は偽と 0 から増える走査線、残りは真と 0 @test(sake::guests d3d9state::the_default_host_matches_windows) @kani(d3d9_raster_wraps)
///
/// 篩型で絞らない: 時刻はどの値でも (一枚の長さで割った余りを見る)
#[flux_rs::spec(fn(u64, u32) -> Option<(bool, u32)>)]
fn beam(nanos: u64, rate: u32) -> Option<(bool, u32)> {
    // 一枚の長さ (ナノ秒) と、その中の位置。
    let frame = 1_000_000_000u64.checked_div(u64::from(rate))?;
    let at = nanos.checked_rem(frame)?;
    let line = at.checked_mul(LINES)?.checked_div(frame)?;
    if line < SHOWN { Some((false, u32::try_from(line).ok()?)) } else { Some((true, 0)) }
}

/// 時刻 `nanos` の、表示の形 (D3DDISPLAYMODE の語) の D3DRASTER_STATUS の語。
///
/// # 契約
/// - 拒む: [`beam`] の拒む速さなら `End`
/// - 後: 垂直の帰線の間か (InVBlank) と走査線 (ScanLine) @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d8draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (一枚の長さで割った余りを見る)
#[flux_rs::spec(fn(u64, [u32; _]) -> Result<[u32; _], End>)]
pub(in crate::win) fn raster_status(nanos: u64, [_, _, rate, _]: [u32; 4]) -> Result<[u32; 2], End> {
    let (blank, line) = beam(nanos, rate).ok_or(state("画面の更新の速さ"))?;
    Ok([u32::from(blank), line])
}

#[cfg(kani)]
mod proofs;
