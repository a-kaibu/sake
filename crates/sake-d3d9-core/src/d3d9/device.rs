//! IDirect3DDevice9 の状態。

use sake_ordered::BTreeMap;
use sake_save::Save;

use super::state::State;

/// D3DCREATE_HARDWARE_VERTEXPROCESSING。
const HARDWARE_VERTICES: u32 = 0x40;

/// IDirect3DDevice9 の状態。
#[derive(Debug, Save)]
pub struct Device {
    /// 作った IDirect3D9 のオブジェクト。
    pub factory: u32,
    /// D3DDEVICE_CREATION_PARAMETERS (アダプター、装置の種類、窓、振る舞いの旗)。
    pub creation: [u32; 4],
    /// 0 番のスワップチェーンのオブジェクト。
    pub chain: u32,
    /// 据えた深度の面のオブジェクト。
    pub depth: Option<u32>,
    /// 描く先の面のオブジェクト。
    pub target: u32,
    /// D3DCLIPSTATUS9。
    pub clip_status: [u32; 2],
    /// 据えたパレットの色 (番号から)。
    pub palettes: BTreeMap<u32, Box<[u32; 256]>>,
    /// D3DGAMMARAMP。
    pub gamma: Box<[u32]>,
    /// SetFVF の形ごとの、同じ並びの宣言のオブジェクト。
    pub implied: BTreeMap<u32, u32>,
    /// 開いている、隠れた面を数えるクエリのオブジェクトと、開いてから描いた画素の数。
    pub counting: BTreeMap<u32, u64>,
    /// 描画の状態と据えた資源と場面。
    pub state: State,
    /// Reset に失敗して、次の Reset が通るまで失われているか。
    pub lost: bool,
    /// D3DPRESENT_INTERVAL_ONE を使ったことがあるか ([`used_interval_one`])。
    pub used_interval_one: bool,
}

impl Device {
    /// 装置の留めている全てのオブジェクト (同じものが二度現れることがある)。
    ///
    /// # 契約
    /// - 後: 据えた物・スワップチェーン・深度の面・描く先・FVF の宣言の全て @test(tests::a_device_pins_what_it_binds)
    #[must_use]
    pub fn pinned(&self) -> Vec<u32> {
        let mut found = self.state.held();
        found.push(self.chain);
        found.extend(self.depth);
        found.push(self.target);
        found.extend(self.implied.values());
        found
    }

    /// CreateDevice に渡した焦点の窓 (出す窓を 0 にした設定が使う)。
    ///
    /// # 契約
    /// - 後: 作ったときの値の三番目 @test(tests::the_focus_and_behavior_come_from_the_creation_words)
    #[must_use]
    pub const fn focus(&self) -> u32 {
        let [_, _, focus, _] = self.creation;
        focus
    }

    /// 頂点の計算が GPU だけの装置か。
    ///
    /// # 契約
    /// - 後: D3DCREATE_HARDWARE_VERTEXPROCESSING の振る舞いの旗があれば真 @test(tests::the_focus_and_behavior_come_from_the_creation_words)
    #[must_use]
    pub const fn hardware_vertices(&self) -> bool {
        let [_, _, _, behavior] = self.creation;
        behavior & HARDWARE_VERTICES != 0
    }
}

#[cfg(test)]
mod tests;
