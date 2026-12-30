//! 詰めた一行を置き場に書く。

use sake_image::{Format, last_mask};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::row_len;
use crate::grid::{Grid, Tail, last_byte};
use sake_core::end::Broken;

/// 詰めた一行 `line` を置き場の `at` に書く。`whole` でなければ、終わりのバイトの画素の無いビットは置き場のまま。
///
/// # Errors
///
/// 読めないか書けなければ access violation。
///
/// # 契約
/// - 後: 行を書いた @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicguestconv::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::pixels::tests::the_padding_bits_are_kept)
pub fn pasted(guest: &mut Guest<'_>, at: Va, line: &[u8], (format, width): (Format, u32), whole: bool) -> Result<(), Halt> {
    let kept = !last_mask(format, width);
    if whole || kept == 0 {
        return guest.write(at, line);
    }
    let lost = || Halt::Broken(Broken::State("行の長さ"));
    let row = row_len(format, width).map_err(|_| lost())?;
    let end = Va::new(Grid { at: at.get(), stride: 0 }.shifted(last_byte(row).ok_or_else(lost)?).at);
    let [old] = guest.read::<1>(end)?;
    let mut line = line.to_vec();
    if let Some(last) = line.last_mut() {
        *last = Tail { old, kept }.over(*last);
    }
    guest.write(at, &line)
}
