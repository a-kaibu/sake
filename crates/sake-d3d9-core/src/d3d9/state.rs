//! 装置の状態: 番号と値の表と、その初めの値。
//!
//! 全ての状態を一つの表 ([`State`]) に語の並びで持つ。状態のブロックは同じ形の表を覚えて戻すだけになる。
//! 初めの値と読める番号は Windows 実機 (guest/d3d9state.golden) から、種類ごとにブロックの覚える番号は guest/d3d9block.golden から
//! build/d3d9.rs が作った表。
//!
//! 据えた資源の見せる参照は増えない。参照が 0 になっても据えている間は中身が残り、外したときに消える。留めを数えるのは呼ぶ側なので、
//! 値を置き換える [`State::put`] と [`State::clear`] は、外れたオブジェクトを答える。

use sake_raster::geom::Size;
use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::common::{IDENTITY, ONE, is_transform};
use sake_num::{Absent, OrAbsent, host_len};

include!(concat!(env!("OUT_DIR"), "/d3d9_state.rs"));
include!(concat!(env!("OUT_DIR"), "/d3d9_blocks.rs"));

/// 画素の標本の数。
pub const SAMPLERS: u32 = 16;
/// D3DDMAPSAMPLER。
const DISPLACEMENT: u32 = 256;
/// D3DVERTEXTEXTURESAMPLER3。
const LAST_VERTEX_SAMPLER: u32 = 260;
/// 頂点の流れの数。
pub const STREAMS: u32 = 16;
/// 材質の語の数 (他の 0 で始まる値の一番長いもの)。
const ZEROS: [u32; 17] = [0; 17];
/// 据えていないパレットの番号。
const NO_PALETTE: [u32; 1] = [0xFFFF];
/// 頂点の流れの、流れごとの割合の最初の値。
const EVERY_VERTEX: [u32; 1] = [1];
/// 状態のブロックを作るときに正しく写る、浮動小数点のシェーダーの定数の数。
const FIRST_FLOATS: u32 = 128;

/// 状態の番号から値へ。
pub type Values = BTreeMap<Key, Words>;

/// 値 `values` の持つ全てのオブジェクト (同じものが二度現れることがある)。
///
/// # 契約
/// - 後: 据えたテクスチャ・頂点とインデックスのバッファ・頂点の宣言の番地 @test(sake::guests d3d9state::the_default_host_matches_windows)
#[must_use]
pub fn objects_in(values: &Values) -> Vec<u32> {
    let mut found = Vec::new();
    for (key, words) in values {
        found.extend(key.held(words));
    }
    found
}

/// 装置の描画の状態。
#[derive(Debug, Save)]
pub struct State {
    /// 自動の深度の面を持つ装置か (D3DRS_ZENABLE の最初の値が変わる)。
    depth: bool,
    /// 据えた値。無い番号は最初の値。
    pub values: Values,
    /// 記録しているブロックの値 (BeginStateBlock から EndStateBlock まで)。
    pub recording: Option<Values>,
    /// 場面の中か。
    pub scene: bool,
    /// 場面の中で描いたことがあるか。
    pub drew: bool,
}

impl State {
    /// 描く先が `width`×`height` の、作ったばかりの装置の状態。
    ///
    /// # 契約
    /// - 後: 何も設定せず、何も据えず、視野と切り取りの矩形は描く先の全体で、場面の外 @test(sake::guests d3d9param::the_default_host_matches_windows)
    #[must_use]
    pub fn new(depth: bool, target: Size<u32>) -> Self {
        let mut state = State { depth, values: Values::new(), recording: None, scene: false, drew: false };
        state.fit(target);
        state
    }

    /// 視野と切り取りの矩形を、大きさ `target` の描く先の全体にする。
    ///
    /// # 契約
    /// - 後: 視野は左上から描く先の大きさで奥行き 0 から 1、切り取りの矩形は描く先の全体 @test(sake::guests d3d9param::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Size<u32>))]
    pub fn fit(&mut self, Size { width, height }: Size<u32>) {
        self.values.insert(Key::Viewport, [0, 0, width, height, 0, ONE].as_slice().into());
        self.values.insert(Key::Scissor, [0, 0, width, height].as_slice().into());
    }

    /// 今の値。
    ///
    /// # 契約
    /// - 拒む: 据えていない光と、実機が読みを断る番号なら `None`
    /// - 後: 据えた値か、最初の値。深度の面を持つ装置の D3DRS_ZENABLE の最初の値は D3DZB_TRUE @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9reset::the_default_host_matches_windows)
    #[must_use]
    pub fn value(&self, key: Key) -> Option<&[u32]> {
        match self.values.get(&key) {
            Some(words) => Some(words.all()),
            None if self.depth && key == Z_ENABLE => Some(&Z_ON),
            None => key.initial(),
        }
    }

    /// 今の値の初めの語。
    ///
    /// # 契約
    /// - 拒む: [`State::value`] が無ければ `None`
    /// - 後: 今の値の初めの語 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    #[must_use]
    pub fn word(&self, key: Key) -> Option<u32> {
        self.value(key)?.first().copied()
    }

    /// `N` 語の状態の今の値。
    ///
    /// # 契約
    /// - 拒む: [`State::value`] が無いか、`N` 語でなければ `None`
    /// - 後: 今の値の全ての語 @test(sake::guests d3d9param::the_default_host_matches_windows)
    #[must_use]
    pub fn words<const N: usize>(&self, key: Key) -> Option<[u32; N]> {
        self.value(key)?.try_into().ok()
    }

    /// 据えたオブジェクトの状態 `key` の、今据えているオブジェクト。
    ///
    /// # 契約
    /// - 拒む: 据えていなければ `None`
    /// - 後: 最後に据えたオブジェクトの番地 @test(sake::guests d3d9state::the_default_host_matches_windows)
    #[must_use]
    pub fn bound(&self, key: Key) -> Option<u32> {
        self.values.get(&key).and_then(|words| key.held(words))
    }

    /// 据えた頂点の並び。
    ///
    /// # 契約
    /// - 拒む: [`Layout::words`] の作らない語なら `None`
    /// - 後: 最後に据えた宣言か形 @test(sake::guests d3d9own::the_default_host_matches_windows)
    #[must_use]
    pub fn layout(&self) -> Option<Layout> {
        self.words(Key::Layout).and_then(Layout::from_words)
    }

    /// 装置の状態と記録の持つ全てのオブジェクト (同じものが二度現れることがある)。
    #[must_use]
    pub fn held(&self) -> Vec<u32> {
        let mut found = objects_in(&self.values);
        if let Some(recorded) = &self.recording {
            found.extend(objects_in(recorded));
        }
        found
    }

    /// 今描けるか。場面の中なら、描いたことを覚える。
    ///
    /// 実機 (guest/d3d9view.golden・guest/d3d9state.golden): 場面の外の描画は、装置が場面の中で一度も描いていない間だけ D3DERR_INVALIDCALL。
    ///
    /// # 契約
    /// - 拒む: 状態のブロックを記録していれば `None` (覚え方を測っていない)
    /// - 後: 場面の中か、場面の中で描いたことがあれば真 @test(sake::guests d3d9view::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<bool>)]
    #[must_use]
    pub const fn admit(&mut self) -> Option<bool> {
        if self.recording.is_some() {
            return None;
        }
        self.drew |= self.scene;
        Some(self.drew)
    }

    /// 値 `words` を状態 `key` に置く。ブロックを記録していればそのブロックへ、いなければ装置の値へ。
    ///
    /// # 契約
    /// - 後: 値が置かれ、前に置いてあった値の持っていたオブジェクト @test(sake::guests d3d9block::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Key, Words) -> Option<u32>)]
    #[must_use]
    pub fn put(&mut self, key: Key, words: Words) -> Option<u32> {
        let old = self.recording.as_mut().absent(Absent::Unset, &mut self.values).insert(key, words)?;
        key.held(&old)
    }

    /// 装置の状態 `key` を最初の値に戻す。
    ///
    /// # 契約
    /// - 後: 据えた値が無く、前の値の持っていたオブジェクト @test(sake::guests d3d9block::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Key) -> Option<u32>)]
    #[must_use]
    pub fn clear(&mut self, key: Key) -> Option<u32> {
        let old = self.values.remove(&key)?;
        key.held(&old)
    }
}

#[cfg(test)]
mod tests;

mod keys;
mod words;

pub use keys::{Key};
use words::*;
pub use words::{Layout, Words, Z_ENABLE};
