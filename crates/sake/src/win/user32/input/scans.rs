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

/// F24 の走査コード。
const F24: u8 = 0x76;

/// 走査コードの、DirectInput のキーの番号 (DIK_*)。
///
/// # 契約
/// - 後: 下の 7 ビットに、拡張キーなら 0x80 を足したもの。DirectInput の知らない走査コードは 0 @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinputscan::the_default_host_matches_windows) @kani(user_scan_numbers)
///
/// 篩型で絞らない: 走査コードはどの値でも (写すだけ)
#[flux_rs::spec(fn(Scan) -> u8)]
#[must_use]
pub const fn dik(scan: Scan) -> u8 {
    match (scan.code, scan.extended) {
        (F24, false) => 0,
        (code, false) => code,
        (code, true) => code | 0x80,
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
    /// - 後: 出来事の数は一つ増え、その番号のキーの最後の出来事はこれ。他のキーは変えない @kani(user_scan_events)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 走査コードはどの値でも (表に載せるだけ)
    #[flux_rs::spec(fn(&mut Self, Scan, bool))]
    pub fn press(&mut self, scan: Scan, down: bool) {
        self.events = self.events.wrapping_add(1);
        if let Some(key) = self.keys.get_mut(usize::from(dik(scan))) {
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
