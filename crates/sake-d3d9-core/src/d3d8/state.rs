//! 装置の状態: 番号と値の表と、その初めの値。据える方法と読む方法は `sake-d3d9` の d3d8 にある。
//!
//! 全ての状態を一つの表 ([`State`]) に語の並びで持つ。状態の塊 ([`super::block`]) は同じ形の表を覚えて戻すだけになる。初めの値は
//! Windows 実機 (guest/d3d8state.golden) から build/d3d8.rs が作った表と、行列なら単位行列、他は 0。

use sake_raster::geom::Size;
use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::common::{IDENTITY, ONE};
use sake_num::{Absent, OrAbsent, host_len};

include!(concat!(env!("OUT_DIR"), "/d3d8_state.rs"));

/// 描画の状態の番号の数。
pub const RENDER_STATES: u32 = 256;
/// テクスチャの段の数。
pub const STAGE_COUNT: u32 = 8;
/// 段の状態の番号の数。
pub const STAGE_STATES: u32 = 30;
/// 頂点の流れの数。
pub const STREAMS: u32 = 16;
/// 記されていない番号の初めの値 (実機の中で埋めたままの語)。
const UNDOCUMENTED: u32 = 0xBAAD_CAFE;

/// 16 語の 0。
const ZEROS: [u32; 17] = [0; 17];
/// 据えていないパレットの番号。
const NO_PALETTE: [u32; 1] = [0xFFFF];

/// 状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Key {
    /// 描画の状態。
    Render(u32),
    /// 段と、テクスチャの段の状態。
    Stage(u32, u32),
    /// 変換の行列。
    Transform(u32),
    /// 材質。
    Material,
    /// ビューポート。
    Viewport,
    /// 光。
    Light(u32),
    /// 光を点けているか。
    LightOn(u32),
    /// 切り取りの面。
    Plane(u32),
    /// 段のテクスチャ (オブジェクト)。
    Texture(u32),
    /// 頂点の流れ (オブジェクトと、頂点の間のバイト数)。
    Stream(u32),
    /// 番号のバッファ (オブジェクトと、足す番号)。
    Indices,
    /// 頂点シェーダーの番号か、頂点の形。
    VertexShader,
    /// 画素シェーダーの番号。
    PixelShader,
    /// 頂点シェーダーの定数。
    VertexConstant(u32),
    /// 画素シェーダーの定数。
    PixelConstant(u32),
    /// 今のパレットの番号。
    Palette,
}

impl Key {
    /// 値が Reset の後も残るか。
    ///
    /// # 契約
    /// - 後: 切り取りの面と画素シェーダーの定数なら真 @test(sake::guests d3d8reset::the_default_host_matches_windows)
    #[must_use]
    pub const fn survives(self) -> bool {
        matches!(self, Key::Plane(_) | Key::PixelConstant(_))
    }

    /// 初めの値。
    ///
    /// # 契約
    /// - 拒む: 初めの無い状態 (ビューポート・光) と、読めない描画の状態なら `None`
    /// - 後: 実機の初めの値 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_initial_values)
    #[must_use]
    pub fn initial(self) -> Option<&'static [u32]> {
        match self {
            Key::Render(state) => RENDER.get(host_len(state))?.as_ref().map(<[u32; 1]>::as_slice),
            Key::Stage(stage, state) => STAGES.get(host_len(stage))?.get(host_len(state)).map(<[u32; 1]>::as_slice),
            Key::Transform(_) => Some(&IDENTITY),
            Key::Material => Some(&ZEROS),
            Key::Viewport | Key::Light(_) | Key::LightOn(_) => None,
            Key::Plane(_) | Key::VertexConstant(_) | Key::PixelConstant(_) => ZEROS.get(..4),
            Key::Texture(_) | Key::VertexShader | Key::PixelShader => ZEROS.get(..1),
            Key::Stream(_) | Key::Indices => ZEROS.get(..2),
            Key::Palette => Some(&NO_PALETTE),
        }
    }

    /// 塊の種類 `kind` (D3DSTATEBLOCKTYPE) が覚えて戻す状態か。
    ///
    /// # 契約
    /// - 後: 全て (1) は全ての状態、画素 (2) は画素の描画の状態と段の状態と画素シェーダー、頂点 (3) は頂点の描画の状態と段の状態と光と頂点シェーダー。実機の記されていない番号と戻さない番号は偽 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_block_kinds)
    #[must_use]
    pub fn covered(self, kind: u32) -> bool {
        let kept = |lists: &'static [&'static [u32]], state: u32| host_len(kind).checked_sub(1).and_then(|at| lists.get(at)).is_none_or(|list| list.contains(&state));
        match self {
            Key::Render(state) => self.documented() && !kept(&RENDER_KEPT, state),
            Key::Stage(_, state) => self.documented() && !kept(&STAGE_KEPT, state),
            Key::VertexShader | Key::VertexConstant(_) | Key::Light(_) | Key::LightOn(_) => matches!(kind, 1 | 3),
            Key::PixelShader | Key::PixelConstant(_) => matches!(kind, 1 | 2),
            Key::Transform(_) | Key::Material | Key::Viewport | Key::Plane(_) | Key::Texture(_) | Key::Stream(_) | Key::Indices | Key::Palette => kind == 1,
        }
    }

    /// 初めの値のある、記された状態か。
    ///
    /// # 契約
    /// - 後: 読めて、実機の中で埋めたままの語でなければ真 @test(sake::guests d3d8state::the_default_host_matches_windows)
    fn documented(self) -> bool {
        self.initial().is_some_and(|words| *words != [UNDOCUMENTED])
    }

    /// 値 `words` の持つオブジェクト。
    ///
    /// # 契約
    /// - 拒む: オブジェクトを持つ状態でないか、NULL なら `None`
    /// - 後: 初めの語 @test(sake::guests d3d8state::the_default_host_matches_windows)
    #[must_use]
    pub fn held(self, words: &[u32]) -> Option<u32> {
        match self {
            Key::Texture(_) | Key::Stream(_) | Key::Indices => words.first().copied().filter(|object| *object != 0),
            Key::Render(_) | Key::Stage(..) | Key::Transform(_) | Key::Material | Key::Viewport | Key::Light(_) | Key::LightOn(_) | Key::Plane(_) | Key::VertexShader | Key::PixelShader | Key::VertexConstant(_) | Key::PixelConstant(_) | Key::Palette => None,
        }
    }
}

/// 値がオブジェクトを持たない状態の番号。持つ状態は留めを数える所で据える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixed {
    /// 変換の行列。
    Transform(u32),
    /// 材質。
    Material,
    /// ビューポート。
    Viewport,
    /// 光。
    Light(u32),
    /// 光を点けているか。
    LightOn(u32),
    /// 切り取りの面。
    Plane(u32),
    /// 今のパレットの番号。
    Palette,
    /// 描画の状態。
    Render(u32),
    /// 段の状態 (段と状態の番号)。
    Stage(u32, u32),
    /// 頂点シェーダーの番号か頂点の形。
    VertexShader,
    /// 画素シェーダーの番号。
    PixelShader,
    /// 頂点シェーダーの定数。
    VertexConstant(u32),
    /// 画素シェーダーの定数。
    PixelConstant(u32),
}

impl From<Fixed> for Key {
    fn from(fixed: Fixed) -> Self {
        match fixed {
            Fixed::Transform(index) => Key::Transform(index),
            Fixed::Material => Key::Material,
            Fixed::Viewport => Key::Viewport,
            Fixed::Light(index) => Key::Light(index),
            Fixed::LightOn(index) => Key::LightOn(index),
            Fixed::Plane(index) => Key::Plane(index),
            Fixed::Palette => Key::Palette,
            Fixed::Render(number) => Key::Render(number),
            Fixed::Stage(stage, state) => Key::Stage(stage, state),
            Fixed::VertexShader => Key::VertexShader,
            Fixed::PixelShader => Key::PixelShader,
            Fixed::VertexConstant(register) => Key::VertexConstant(register),
            Fixed::PixelConstant(register) => Key::PixelConstant(register),
        }
    }
}

/// 状態の番号から値へ。
pub type Values = BTreeMap<Key, Vec<u32>>;

/// 装置の状態。
#[derive(Clone, Debug, Default, Save)]
pub struct State {
    /// 据えた値。無い番号は初めの値。
    pub values: Values,
    /// 記録している塊の値 (BeginStateBlock から EndStateBlock まで)。
    pub recording: Option<Values>,
}

/// 幅 `width`・高さ `height` の描く先の全面の視野。
///
/// # 契約
/// - 後: 左上から端までの、奥行が 0 から 1 の D3DVIEWPORT8 @test(sake::guests d3d8init::the_default_host_matches_windows)
#[must_use]
pub fn full_view(Size { width, height }: Size<u32>) -> Vec<u32> {
    vec![0, 0, width, height, 0, ONE]
}

/// D3DRS_ZENABLE。
const ZENABLE: u32 = 7;
/// D3DRS_SOFTWAREVERTEXPROCESSING。
pub const SOFTWARE_VERTICES: u32 = 153;

/// 装置の作り方のうち、初めの状態を変えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// 描く先の幅。
    pub width: u32,
    /// 描く先の高さ。
    pub height: u32,
    /// 自動の深度の面があるか。
    pub depth: bool,
    /// 頂点をソフトウェアで処理する装置か。
    pub software: bool,
}

/// Reset が、残す値と、留めを外す値に分けた状態。
#[derive(Debug)]
#[must_use]
pub struct Stripped {
    /// Reset の後も残る値。
    pub kept: Values,
    /// もうどの表にも無い値。持つオブジェクトの留めを外す。
    pub dropped: Vec<(Key, Vec<u32>)>,
}

impl State {
    /// `setup` の装置の、作ったか Reset した直後の状態。`kept` は Reset の前から残る値。
    ///
    /// # 契約
    /// - 後: `kept` と、全面の視野と、深度の面とソフトウェアの処理の決める描画の状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[must_use]
    pub fn new(kept: Values, setup: Setup) -> Self {
        let mut values = kept;
        values.insert(Key::Viewport, full_view(Size { width: setup.width, height: setup.height }));
        if setup.depth {
            values.insert(Key::Render(ZENABLE), vec![1]);
        }
        if setup.software {
            values.insert(Key::Render(SOFTWARE_VERTICES), vec![1]);
        }
        State { values, recording: None }
    }

    /// Reset の残す値と、記録中の塊も含めて捨てる値に分ける。
    ///
    /// # 契約
    /// - 後: [`Key::survives`] の据えた値が残り、他の値の全てが捨てる値にある @test(sake::guests d3d8reset::the_default_host_matches_windows) @test(tests::a_reset_loses_no_object)
    pub fn strip(self) -> Stripped {
        let (kept, lost): (Values, Values) = self.values.into_iter().partition(|(key, _)| key.survives());
        Stripped { kept, dropped: lost.into_iter().chain(self.recording.into_iter().flatten()).collect() }
    }

    /// 今の値。
    ///
    /// # 契約
    /// - 拒む: 初めの無い状態を据えていなければ `None`
    /// - 後: 据えた値か、初めの値 @test(sake::guests d3d8state::the_default_host_matches_windows)
    #[must_use]
    pub fn value(&self, key: Key) -> Option<&[u32]> {
        self.values.get(&key).map(Vec::as_slice).or_else(|| key.initial())
    }

    /// 今の値の `at` 番目の語。
    ///
    /// # 契約
    /// - 拒む: 値が無いか、語が無ければ 0
    /// - 後: 今の語 @test(sake::guests d3d8state::the_default_host_matches_windows)
    #[must_use]
    pub fn word(&self, key: Key, at: usize) -> u32 {
        self.value(key).and_then(|words| words.get(at)).copied().absent(Absent::Unset, 0)
    }

    /// 点けた光の番号。
    ///
    /// # 契約
    /// - 後: 小さい番号からの並び @test(sake::guests d3d8light::the_default_host_matches_windows)
    #[must_use]
    pub fn lit(&self) -> Vec<u32> {
        let lamps = self.values.range(Key::LightOn(0)..=Key::LightOn(u32::MAX));
        lamps.filter_map(|(key, words)| if let Key::LightOn(index) = key { words.iter().any(|word| *word != 0).then_some(*index) } else { None }).collect()
    }

    /// 値 `words` を状態 `key` に置く。塊を記録していればその塊へ、いなければ装置の値へ。
    ///
    /// # 契約
    /// - 拒む: 前に置いてあった値が無ければ `None`
    /// - 後: 値が置かれ、前に置いてあった値 @test(sake::guests d3d8state::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 値はいつも置く
    #[flux_rs::spec(fn(&mut Self, Key, Vec<u32>) -> Option<Vec<u32>>)]
    #[must_use]
    pub fn put(&mut self, key: Key, words: Vec<u32>) -> Option<Vec<u32>> {
        self.recording.as_mut().absent(Absent::Unset, &mut self.values).insert(key, words)
    }

    /// 値 `words` を状態 `key` に据える。前の値はオブジェクトを持たないので捨てる。
    ///
    /// # 契約
    /// - 後: [`State::put`] と同じ所に値が置かれる @test(sake_d3d9_core::d3d8::fixed::tests::a_transform_comes_back)
    pub fn set_fixed(&mut self, key: Fixed, words: Vec<u32>) {
        self.recording.as_mut().absent(Absent::Unset, &mut self.values).insert(key.into(), words);
    }
}

#[cfg(test)]
pub(super) mod tests;
