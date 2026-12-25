//! 走査コードごとのキーの最後の出来事: DirectInput の装置が読む、ウィンドウにもフォーカスにも依らないキーの状態。
//!
//! 出来事に通し番号を付けて覚えるので、装置は取得したときの番号を持つだけで、取得してから届いた出来事だけの状態を作れる
//! (Windows 実機 guest/dinputfg.golden: 取得の前から押しているキーは、状態に出ない)。

use crate::host::Scan;

/// 一つのキーの最後の出来事。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Last {
    /// 押したか。
    down: bool,
    /// 出来事の通し番号 (1 から。0 はまだ無い)。
    at: u64,
}

/// 番号 (DIK_*) ごとの最後の出来事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scans {
    keys: [Last; 256],
    events: u64,
}

impl Default for Scans {
    fn default() -> Scans {
        Scans { keys: [Last::default(); 256], events: 0 }
    }
}

/// 左と右の Shift の走査コードと、右の Shift を離す符号 (押す符号に 0x80 を足したもの)。
const LEFT_SHIFT: u8 = 0x2A;
const RIGHT_SHIFT: u8 = 0x36;
const RIGHT_SHIFT_BREAK: u8 = RIGHT_SHIFT | 0x80;

/// 走査コードの、DirectInput のキーの番号 (DIK_*)。
///
/// # 契約
/// - 拒む: 拡張キーの印のある左の Shift (キーボードが矢印のキーに添える偽の Shift) は `None`
/// - 後: 印があってもなくても 0x36 と 0xB6 は右の Shift (0x36)。他は、拡張キーなら 0x80 を足したもの @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinputscan::the_default_host_matches_windows) @kani(user_scan_numbers)
///
/// 篩型で絞らない: 走査コードはどの値でも (写すだけ)
#[flux_rs::spec(fn(Scan) -> Option<u8>)]
#[must_use]
pub const fn dik(scan: Scan) -> Option<u8> {
    match (scan.code, scan.extended) {
        (LEFT_SHIFT, true) => None,
        (RIGHT_SHIFT | RIGHT_SHIFT_BREAK, _) => Some(RIGHT_SHIFT),
        (code, false) => Some(code),
        (code, true) => Some(code | 0x80),
    }
}

impl Scans {
    /// 今までの出来事の数。
    ///
    /// # 契約
    /// - 後: 今までの [`Scans::press`] の数 @kani(user_scan_events)
    ///
    /// 篩型で絞らない: 数はどの値でも (読むだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    #[must_use]
    pub const fn events(&self) -> u64 {
        self.events
    }

    /// キーの出来事を一つ覚える。
    ///
    /// # 契約
    /// - 後: 出来事の数は一つ増え、番号があればそのキーの最後の出来事はこれ。他のキーは変えない @kani(user_scan_events)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 走査コードはどの値でも (表に載せるだけ)
    #[flux_rs::spec(fn(&mut Self, Scan, bool))]
    pub fn press(&mut self, scan: Scan, down: bool) {
        self.events = self.events.wrapping_add(1);
        if let Some(key) = dik(scan).and_then(|number| self.keys.get_mut(usize::from(number))) {
            *key = Last { down, at: self.events };
        }
    }

    /// `since` 個目の後の出来事だけを見た、番号ごとの状態。
    ///
    /// # 契約
    /// - 後: 最後の出来事が `since` 個目の後で押したものなら 0x80、他は 0 @test(sake::guests dinputfg::the_default_host_matches_windows) @kani(user_scan_events)
    ///
    /// 篩型で絞らない: 数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u64) -> [u8; 256])]
    #[must_use]
    pub fn since(&self, since: u64) -> [u8; 256] {
        self.keys.map(|key| if key.down && key.at > since { 0x80 } else { 0 })
    }
}
