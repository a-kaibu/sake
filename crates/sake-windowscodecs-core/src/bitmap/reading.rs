//! 自分のブロックのビットマップの行の読み。

use sake_core::end::Broken;
use sake_image::{Format, Rect};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::Held;
use crate::grid::{Grid, column, end_column, lines};
use crate::source::pixels::row_len;
use crate::source::rows::Rows;

/// ブロック `held` の矩形 `rect` の画素を、詰めた行にして読む。
///
/// # Errors
///
/// 読めなければ access violation。行の幅が番目に収まらなければ止まる。
///
/// # 契約
/// - 前: `rect` はブロックの絵に収まる空でない矩形 @caller
/// - 後: 詰めた行の画素 @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake_windowscodecs_core::bitmap::tests::held_rows_are_packed)
pub fn held_rows(guest: &mut Guest<'_>, held: Held, format: Format, rect: Rect) -> Result<Rows, Halt> {
    let row = row_len(format, rect.size.width).map_err(|_| Halt::Broken(Broken::State("ビットマップの行の幅")))?;
    // 始まりの画素を含むバイトから、終わりの画素を含むバイトまでを読む。一画素が一バイトより小さければ、バイトの中の位置が残る。
    let first = column(format, rect.x);
    let across = u32::try_from(first.byte).map_err(|_| Halt::Broken(Broken::State("ビットマップの列")))?;
    let long = row_len(format, end_column(Rect { x: first.inner, ..rect })).map_err(|_| Halt::Broken(Broken::State("ビットマップの行の幅")))?;
    let mut bytes = Vec::new();
    let from = Grid { at: held.at, stride: held.stride }.shifted(across);
    for y in lines(rect) {
        let line = guest.read_vec(Va::new(from.row(y)), long)?;
        let mut cut = vec![0; row];
        sake_image::copy_row(format, &line, sake_image::Columns { x: first.inner, width: rect.size.width }, &mut cut).ok_or(Halt::Broken(Broken::State("ビットマップの行")))?;
        bytes.append(&mut cut);
    }
    Ok(Rows { bytes, whole: first.aligned })
}
