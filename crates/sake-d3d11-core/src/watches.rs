//! 画面の状態の知らせの登録 (IDXGIFactory2::RegisterStereoStatusWindow など)。
//!
//! 登録の番号は知らせの種類ごとに、1 からの空いた一番小さい数。同じ届け先は二度登録できない (guest/dxginotify.golden)。

use sake_save::Save;
use sake_ordered::BTreeMap;

/// 知らせの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Watch {
    /// 立体表示の状態。
    Stereo,
    /// 画面が隠れた状態。
    Occlusion,
    /// アダプタの内容の保護が壊れた時 (IDXGIAdapter3)。
    Protection,
    /// アダプタの使ってよいメモリの量が変わった時 (IDXGIAdapter3)。
    Budget,
}

/// 知らせの届け先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Target {
    /// 窓へメッセージを積む。
    Window(u32),
    /// イベントを立てる。
    Event(u32),
}

/// 一つの工場かアダプタの、番号ごとの届け先。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Watches {
    /// 立体表示の知らせ。
    stereo: BTreeMap<u32, Target>,
    /// 隠れの知らせ。
    occlusion: BTreeMap<u32, Target>,
    /// 保護の知らせ。
    protection: BTreeMap<u32, Target>,
    /// メモリの量の知らせ。
    budget: BTreeMap<u32, Target>,
}

impl Watches {
    const fn of(&mut self, watch: Watch) -> &mut BTreeMap<u32, Target> {
        match watch {
            Watch::Stereo => &mut self.stereo,
            Watch::Occlusion => &mut self.occlusion,
            Watch::Protection => &mut self.protection,
            Watch::Budget => &mut self.budget,
        }
    }

    /// `target` を登録して番号を返す。
    ///
    /// # 契約
    /// - 拒む: 同じ届け先が登録済みなら `None`
    /// - 後: 1 からの使っていない一番小さい番号で覚えた @test(sake::guests dxginotify::the_default_host_matches_windows)
    #[must_use = "無ければ登録されていない"]
    pub fn add(&mut self, watch: Watch, target: Target) -> Option<u32> {
        let registered = self.of(watch);
        if registered.values().any(|held| *held == target) {
            return None;
        }
        let cookie = (1..=u32::MAX).find(|cookie| !registered.contains_key(cookie))?;
        registered.insert(cookie, target);
        Some(cookie)
    }

    /// 番号 `cookie` の登録を消す (無い番号は何もしない)。
    ///
    /// # 契約
    /// - 後: 番号の登録が無い @test(sake::guests dxginotify::the_default_host_matches_windows)
    pub fn remove(&mut self, watch: Watch, cookie: u32) {
        self.of(watch).remove(&cookie);
    }
}

#[cfg(test)]
mod tests;
