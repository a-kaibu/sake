//! 表示モードの記述。

use sake_save::Save;
use sake_winapi::step::Halt;

use crate::device7::broken;
use crate::faces::DescForm;
use crate::listing::{self, Row};

#[cfg(kani)]
mod proofs;

/// 表示モードを決めていないときの GetDisplayMode の答え (幅・高さ・深さ。参照機の既定、ddcaps.golden)。
pub const DEFAULT_MODE: (u32, u32, u32) = (2560, 1440, 32);

/// 表示の周波数 (GetDisplayMode の答え)。
pub const NOW_RATE: u32 = 60;

/// 参照機のどのモードも持つリフレッシュレート (ddrate.golden の旗 1 の並び)。
pub const RATES: [u32; 3] = [60, 100, 75];

/// SetDisplayMode のレートの指定で決まる周波数。並べないレートなら `None`。
///
/// # 契約
/// - 後: 0 と 1 は既定の [`NOW_RATE`]、[`RATES`] はそのまま @test(sake::guests ddhertz::the_default_host_matches_windows)
#[must_use]
pub fn chosen_rate(asked: u32) -> Option<u32> {
    match asked {
        0 | 1 => Some(NOW_RATE),
        _ => RATES.contains(&asked).then_some(asked),
    }
}

/// 記述するモード。
#[derive(Clone, Copy, Debug, Save)]
pub struct Shown {
    /// 幅・高さ・深さ。
    pub mode: (u32, u32, u32),
    /// 書き換えの周波数 (0 は渡さない)。
    pub rate: u32,
}

/// モードの記述の 0 でない語の位置と値。実機の配置 (ddrate.golden)。
///
/// # 契約
/// - 後: 大きさ・旗 0x4100e・縦横・行のバイト数・周波数と、色のマスクのある画素の形式。位置は小さい順 @kani(ddraw_mode_words) @test(sake::guests ddrate::the_default_host_matches_windows)
const fn mode_words(Shown { mode: (width, height, bpp), rate }: Shown, form: DescForm) -> [(usize, u32); 12] {
    [
        (0, form.size()),
        (4, 0x4100e),
        (8, height),
        (12, width),
        (16, listing::row_bytes(Row { width, bpp })),
        (24, rate),
        (0x48, 0x20),
        (0x4c, 0x40),
        (0x54, bpp),
        (0x58, 0x00ff_0000),
        (0x5c, 0x0000_ff00),
        (0x60, 0x0000_00ff),
    ]
}

/// `shown` の、`form` の大きさの記述。
///
/// # Errors
///
/// 欄か大きさが構造に収まらなければ内部の誤り。
pub fn mode_desc(shown: Shown, form: DescForm) -> Result<Vec<u8>, Halt> {
    let mut whole = [0u8; 0x7c];
    for (at, word) in mode_words(shown, form) {
        whole.get_mut(at..at.saturating_add(4)).ok_or(broken("記述の欄の位置"))?.copy_from_slice(&word.to_le_bytes());
    }
    let size = usize::try_from(form.size()).map_err(|_| broken("記述の大きさ"))?;
    Ok(whole.get(..size).ok_or(broken("記述の大きさ"))?.to_vec())
}
