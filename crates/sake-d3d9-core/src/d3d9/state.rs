//! 装置の状態: 番号と値の表と、その初めの値。
//!
//! 全ての状態を一つの表 ([`State`]) に語の並びで持つ。状態のブロックは同じ形の表を覚えて戻すだけになる。
//! 初めの値と読める番号は Windows 実機 (guest/d3d9state.golden) から、種類ごとにブロックの覚える番号は guest/d3d9block.golden から
//! build/d3d9.rs が作った表。
//!
//! 据えた資源の見せる参照は増えない。参照が 0 になっても据えている間は中身が残り、外したときに消える。留めを数えるのは呼ぶ側なので、
//! 値を置き換える [`State::put`] と [`State::clear`] は、外れたオブジェクトを答える。

use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::common::{IDENTITY, ONE, is_transform};
use sake_num::host_len;

include!(concat!(env!("OUT_DIR"), "/d3d9_state.rs"));
include!(concat!(env!("OUT_DIR"), "/d3d9_blocks.rs"));

/// 画素の標本の数。
pub const SAMPLERS: u32 = 16;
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

/// 状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Key {
    /// 描画の状態 (D3DRENDERSTATETYPE)。
    #[save(1)]
    Render(#[save(1)] u32),
    /// テクスチャの段の状態 (段と D3DTEXTURESTAGESTATETYPE)。
    #[save(2)]
    Stage(#[save(1)] u32, #[save(2)] u32),
    /// 標本の取り方 (標本の番号と D3DSAMPLERSTATETYPE)。
    #[save(3)]
    Sampler(#[save(1)] u32, #[save(2)] u32),
    /// 標本のテクスチャ (オブジェクト)。
    #[save(4)]
    Texture(#[save(1)] u32),
    /// 変換の行列。
    #[save(5)]
    Transform(#[save(1)] u32),
    /// 材質。
    #[save(6)]
    Material,
    /// 光。
    #[save(7)]
    Light(#[save(1)] u32),
    /// 光を点けているか。
    #[save(8)]
    LightOn(#[save(1)] u32),
    /// 切り取りの面。
    #[save(9)]
    Plane(#[save(1)] u32),
    /// 視野。
    #[save(10)]
    Viewport,
    /// 切り取りの矩形。
    #[save(11)]
    Scissor,
    /// 面の分け方の細かさ (SetNPatchMode)。
    #[save(12)]
    Patch,
    /// 頂点の流れ (頂点バッファ、始まりのバイト、頂点一つのバイト数)。
    #[save(13)]
    Stream(#[save(1)] u32),
    /// 頂点の流れの割合 (SetStreamSourceFreq)。
    #[save(14)]
    Frequency(#[save(1)] u32),
    /// インデックスのバッファ (オブジェクト)。
    #[save(15)]
    Indices,
    /// 頂点の並び ([`Layout`] の語)。
    #[save(16)]
    Layout,
    /// 頂点シェーダー (オブジェクト)。
    #[save(17)]
    VertexShader,
    /// 画素シェーダー (オブジェクト)。
    #[save(18)]
    PixelShader,
    /// 頂点シェーダーの浮動小数点の定数。
    #[save(19)]
    VertexFloat(#[save(1)] u32),
    /// 頂点シェーダーの整数の定数。
    #[save(20)]
    VertexInt(#[save(1)] u32),
    /// 頂点シェーダーの真偽の定数。
    #[save(21)]
    VertexBool(#[save(1)] u32),
    /// 画素シェーダーの浮動小数点の定数。
    #[save(22)]
    PixelFloat(#[save(1)] u32),
    /// 画素シェーダーの整数の定数。
    #[save(23)]
    PixelInt(#[save(1)] u32),
    /// 画素シェーダーの真偽の定数。
    #[save(24)]
    PixelBool(#[save(1)] u32),
    /// 今のパレットの番号。
    #[save(25)]
    Palette,
}

/// 据えた頂点の並び。
///
/// 実機 (guest/d3d9own.golden): SetFVF(0) は、最後に据えたのが宣言 (NULL も) なら何も変えず、形か、まだ何も据えていなければ要素の無い宣言を据える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// まだ何も据えていない。
    Unset,
    /// SetFVF の形。
    Form(u32),
    /// SetVertexDeclaration の宣言。
    Declared {
        /// 宣言のオブジェクト (NULL なら 0)。
        declaration: u32,
        /// 宣言と同じ並びの形 (無ければ 0)。
        form: u32,
    },
}

impl Layout {
    /// [`Key::Layout`] の三語 (宣言のオブジェクト・形・どれか)。
    ///
    /// # 契約
    /// - 後: [`Layout::from_words`] の逆 @kani(d3d9_layout_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[must_use]
    pub const fn words(self) -> [u32; 3] {
        match self {
            Layout::Unset => [0; 3],
            Layout::Form(form) => [0, form, 1],
            Layout::Declared { declaration, form } => [declaration, form, 2],
        }
    }

    /// 三語から。
    ///
    /// # 契約
    /// - 拒む: [`Layout::words`] の作らない語なら `None`
    /// - 後: [`Layout::words`] の逆 @kani(d3d9_layout_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (作らない語は拒む)
    #[must_use]
    pub const fn from_words(words: [u32; 3]) -> Option<Self> {
        match words {
            [0, 0, 0] => Some(Layout::Unset),
            [0, form, 1] => Some(Layout::Form(form)),
            [declaration, form, 2] => Some(Layout::Declared { declaration, form }),
            _ => None,
        }
    }

    /// GetFVF の答え。
    ///
    /// # 契約
    /// - 後: 据えた形か、宣言と同じ並びの形。無ければ 0 @test(sake::guests d3d9own::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 形はどの値でも (写すだけ)
    #[must_use]
    pub const fn form(self) -> u32 {
        match self {
            Layout::Unset => 0,
            Layout::Form(form) | Layout::Declared { form, .. } => form,
        }
    }
}

/// D3DRS_ZENABLE。
pub const Z_ENABLE: Key = Key::Render(7);
/// 深度の面を持つ装置の D3DRS_ZENABLE の最初の値 (D3DZB_TRUE)。
const Z_ON: [u32; 1] = [1];

/// 一つの状態の値の語。一語の値は領域を取らない。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Words {
    /// 一語。
    #[save(1)]
    One(#[save(1)] u32),
    /// 語の並び。
    #[save(2)]
    Many(#[save(1)] Box<[u32]>),
}

impl Words {
    /// 語の並び。
    ///
    /// # 契約
    /// - 後: 全ての語 @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (貸すだけ)
    #[must_use]
    pub fn all(&self) -> &[u32] {
        match self {
            Words::One(word) => std::slice::from_ref(word),
            Words::Many(words) => words,
        }
    }
}

impl From<u32> for Words {
    /// # 契約
    /// - 後: 一語の値 @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (包むだけ)
    fn from(word: u32) -> Self {
        Words::One(word)
    }
}

impl From<&[u32]> for Words {
    /// # 契約
    /// - 後: `words` の写し @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    fn from(words: &[u32]) -> Self {
        match words {
            [word] => Words::One(*word),
            _ => Words::Many(words.into()),
        }
    }
}

/// 塊の種類 `kind` (1 から始まる) の、番号の範囲の表 `lists` に `number` があるか。
///
/// # 契約
/// - 後: 種類の範囲のどれかに `number` が入れば真。無い種類は偽 @test(sake::guests d3d9block::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn listed(lists: &[&[(u32, u32)]], kind: u32, number: u32) -> bool {
    host_len(kind).checked_sub(1).and_then(|at| lists.get(at)).is_some_and(|ranges| ranges.iter().any(|(from, to)| *from <= number && number < *to))
}

impl Key {
    /// 番号を測ったか。
    ///
    /// # 契約
    /// - 後: 描画の状態・段の状態・標本の取り方は最初の値の表に在れば、他の番号は使える範囲に在れば真 @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn known(self) -> bool {
        match self {
            Key::Render(state) => RENDER_STATES.get(host_len(state)).is_some(),
            Key::Stage(stage, state) => TEXTURE_STAGES.get(host_len(stage)).is_some_and(|states| states.get(host_len(state)).is_some()),
            Key::Sampler(sampler, state) => sampler < SAMPLERS && SAMPLER_STATE.get(host_len(state)).is_some(),
            Key::Texture(sampler) => sampler < SAMPLERS,
            Key::Stream(stream) | Key::Frequency(stream) => stream < STREAMS,
            Key::Transform(state) => is_transform(state),
            Key::Plane(plane) => plane < 8,
            Key::VertexFloat(register) => register < 256,
            Key::PixelFloat(register) => register < 224,
            Key::VertexInt(register) | Key::VertexBool(register) | Key::PixelInt(register) | Key::PixelBool(register) => register < 16,
            Key::Material | Key::Light(_) | Key::LightOn(_) | Key::Viewport | Key::Scissor | Key::Patch | Key::Indices | Key::Layout | Key::VertexShader | Key::PixelShader | Key::Palette => true,
        }
    }

    /// 設定した値を実機が読ませる番号か。
    ///
    /// # 契約
    /// - 後: 描画の状態・段の状態・標本の取り方は最初の値を読めた番号なら、他はいつも真 @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn readable(self) -> bool {
        !matches!(self, Key::Render(_) | Key::Stage(..) | Key::Sampler(..)) || self.initial().is_some()
    }

    /// 最初の値。
    ///
    /// # 契約
    /// - 拒む: 最初の値の無い状態 (視野・切り取りの矩形・光) と、実機が読みを断る番号なら `None`
    /// - 後: 実機の最初の値 @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    fn initial(self) -> Option<&'static [u32]> {
        match self {
            Key::Render(state) => RENDER_STATES.get(host_len(state))?.as_ref().map(std::slice::from_ref),
            Key::Stage(stage, state) => TEXTURE_STAGES.get(host_len(stage))?.get(host_len(state))?.as_ref().map(std::slice::from_ref),
            Key::Sampler(_, state) => SAMPLER_STATE.get(host_len(state))?.as_ref().map(std::slice::from_ref),
            Key::Transform(_) => Some(&IDENTITY),
            Key::Material => Some(&ZEROS),
            Key::Light(_) | Key::LightOn(_) | Key::Viewport | Key::Scissor => None,
            Key::Plane(_) | Key::VertexFloat(_) | Key::VertexInt(_) | Key::PixelFloat(_) | Key::PixelInt(_) => ZEROS.get(..4),
            Key::Stream(_) | Key::Layout => ZEROS.get(..3),
            Key::Texture(_) | Key::Patch | Key::Indices | Key::VertexShader | Key::PixelShader | Key::VertexBool(_) | Key::PixelBool(_) => ZEROS.get(..1),
            Key::Frequency(_) => Some(&EVERY_VERTEX),
            Key::Palette => Some(&NO_PALETTE),
        }
    }

    /// 種類 `kind` (D3DSTATEBLOCKTYPE) のブロックが覚えて戻す状態か。
    ///
    /// # 契約
    /// - 後: 全て (1) は実機の触れる全ての状態、画素 (2) は画素の描画の状態・段の状態・標本の取り方・画素シェーダーとその定数、頂点 (3) は頂点の描画の状態・段の状態・標本の取り方・光・面の分け方・流れの割合・宣言・頂点シェーダーとその定数。他の種類は何も覚えない @test(sake::guests d3d9block::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn covered(self, kind: u32) -> bool {
        match self {
            Key::Render(state) => listed(&RENDER_BLOCKS, kind, state),
            Key::Stage(_, state) => listed(&STAGE_BLOCKS, kind, state),
            Key::Sampler(_, state) => listed(&SAMPLER_BLOCKS, kind, state),
            Key::Light(_) | Key::LightOn(_) | Key::Patch | Key::Frequency(_) | Key::Layout | Key::VertexShader | Key::VertexFloat(_) | Key::VertexInt(_) | Key::VertexBool(_) => matches!(kind, 1 | 3),
            Key::PixelShader | Key::PixelFloat(_) | Key::PixelInt(_) | Key::PixelBool(_) => matches!(kind, 1 | 2),
            Key::Texture(_) | Key::Transform(_) | Key::Material | Key::Plane(_) | Key::Viewport | Key::Scissor | Key::Stream(_) | Key::Indices | Key::Palette => kind == 1,
        }
    }

    /// 種類を渡してブロックを作るとき、この状態の値として写す元の状態。
    ///
    /// 実機 (guest/d3d9block.golden) の作ったばかりのブロックは、128 番からの浮動小数点の定数に 128 番前の定数の値を持つ。取り直した後は正しい。
    ///
    /// # 契約
    /// - 後: 128 番からの浮動小数点の定数なら 128 番前の定数、他は自身 @test(sake::guests d3d9block::the_default_host_matches_windows) @kani(d3d9_block_sources)
    ///
    /// 篩型で絞らない: 番号はどの値でも (引くだけ)
    #[must_use]
    pub const fn first_source(self) -> Self {
        match self {
            Key::VertexFloat(register @ FIRST_FLOATS..) => Key::VertexFloat(register.saturating_sub(FIRST_FLOATS)),
            Key::PixelFloat(register @ FIRST_FLOATS..) => Key::PixelFloat(register.saturating_sub(FIRST_FLOATS)),
            Key::Render(_) | Key::Stage(..) | Key::Sampler(..) | Key::Texture(_) | Key::Transform(_) | Key::Material | Key::Light(_) | Key::LightOn(_) | Key::Plane(_) | Key::Viewport | Key::Scissor | Key::Patch | Key::Stream(_) | Key::Frequency(_) | Key::Indices | Key::Layout | Key::VertexShader | Key::PixelShader | Key::VertexFloat(_) | Key::VertexInt(_) | Key::VertexBool(_) | Key::PixelFloat(_) | Key::PixelInt(_) | Key::PixelBool(_) | Key::Palette => self,
        }
    }

    /// 値 `words` の持つオブジェクト。
    ///
    /// # 契約
    /// - 拒む: オブジェクトを持つ状態でないか、NULL なら `None`
    /// - 後: 初めの語 @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[must_use]
    pub fn held(self, words: &Words) -> Option<u32> {
        match self {
            Key::Texture(_) | Key::Stream(_) | Key::Indices | Key::Layout | Key::VertexShader | Key::PixelShader => words.all().first().copied().filter(|object| *object != 0),
            Key::Render(_) | Key::Stage(..) | Key::Sampler(..) | Key::Transform(_) | Key::Material | Key::Light(_) | Key::LightOn(_) | Key::Plane(_) | Key::Viewport | Key::Scissor | Key::Patch | Key::Frequency(_)
            | Key::VertexFloat(_) | Key::VertexInt(_) | Key::VertexBool(_) | Key::PixelFloat(_) | Key::PixelInt(_) | Key::PixelBool(_) | Key::Palette => None,
        }
    }
}

/// 状態の番号から値へ。
pub type Values = BTreeMap<Key, Words>;

/// 値 `values` の持つ全てのオブジェクト (同じものが二度現れることがある)。
///
/// # 契約
/// - 後: 据えたテクスチャ・頂点とインデックスのバッファ・頂点の宣言の番地 @test(sake::guests d3d9state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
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
    #[save(1)]
    depth: bool,
    /// 据えた値。無い番号は最初の値。
    #[save(2)]
    pub values: Values,
    /// 記録しているブロックの値 (BeginStateBlock から EndStateBlock まで)。
    #[save(3)]
    pub recording: Option<Values>,
    /// 場面の中か。
    #[save(4)]
    pub scene: bool,
    /// 場面の中で描いたことがあるか。
    #[save(5)]
    pub drew: bool,
}

impl State {
    /// 描く先が `width`×`height` の、作ったばかりの装置の状態。
    ///
    /// # 契約
    /// - 後: 何も設定せず、何も据えず、視野と切り取りの矩形は描く先の全体で、場面の外 @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (覚えるだけ)
    #[must_use]
    pub fn new(depth: bool, width: u32, height: u32) -> Self {
        let mut state = State { depth, values: Values::new(), recording: None, scene: false, drew: false };
        state.fit(width, height);
        state
    }

    /// 視野と切り取りの矩形を、`width`×`height` の描く先の全体にする。
    ///
    /// # 契約
    /// - 後: 視野は左上から描く先の大きさで奥行き 0 から 1、切り取りの矩形は描く先の全体 @test(sake::guests d3d9param::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 大きさはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32))]
    pub fn fit(&mut self, width: u32, height: u32) {
        self.values.insert(Key::Viewport, [0, 0, width, height, 0, ONE].as_slice().into());
        self.values.insert(Key::Scissor, [0, 0, width, height].as_slice().into());
    }

    /// 今の値。
    ///
    /// # 契約
    /// - 拒む: 据えていない光と、実機が読みを断る番号なら `None`
    /// - 後: 据えた値か、最初の値。深度の面を持つ装置の D3DRS_ZENABLE の最初の値は D3DZB_TRUE @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9reset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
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
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn word(&self, key: Key) -> Option<u32> {
        self.value(key)?.first().copied()
    }

    /// `N` 語の状態の今の値。
    ///
    /// # 契約
    /// - 拒む: [`State::value`] が無いか、`N` 語でなければ `None`
    /// - 後: 今の値の全ての語 @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn words<const N: usize>(&self, key: Key) -> Option<[u32; N]> {
        self.value(key)?.try_into().ok()
    }

    /// 据えたオブジェクトの状態 `key` の、今据えているオブジェクト。
    ///
    /// # 契約
    /// - 拒む: 据えていなければ `None`
    /// - 後: 最後に据えたオブジェクトの番地 @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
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
    /// - 変える: self
    /// - 失敗: 何も変えない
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号と語はどの値でも (表に置くだけ)
    #[flux_rs::spec(fn(&mut Self, Key, Words) -> Option<u32>)]
    #[must_use]
    pub fn put(&mut self, key: Key, words: Words) -> Option<u32> {
        let old = self.recording.as_mut().unwrap_or(&mut self.values).insert(key, words)?;
        key.held(&old)
    }

    /// 装置の状態 `key` を最初の値に戻す。
    ///
    /// # 契約
    /// - 後: 据えた値が無く、前の値の持っていたオブジェクト @test(sake::guests d3d9block::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (表から外すだけ)
    #[flux_rs::spec(fn(&mut Self, Key) -> Option<u32>)]
    #[must_use]
    pub fn clear(&mut self, key: Key) -> Option<u32> {
        let old = self.values.remove(&key)?;
        key.held(&old)
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, Layout, SAMPLERS, STREAMS, State, Values, Words, Z_ENABLE, objects_in};
    use proptest::prelude::{Just, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
    use sake_ordered::BTreeMap;

    /// 装置の状態を変える操作。
    #[derive(Clone, Debug)]
    enum Step {
        /// 据える。
        Put(Key, Vec<u32>),
        /// 最初の値に戻す。
        Clear(Key),
        /// ブロックの記録を始める。
        Record,
        /// 記録を終え、その値を捨てる。
        Drop,
    }

    /// 番号の狭い、オブジェクトを持つ状態と持たない状態。
    fn keys() -> impl Strategy<Value = Key> {
        let numbered = (0..SAMPLERS, 0..3u32).prop_flat_map(|(number, state)| prop_oneof![
            Just(Key::Texture(number)), Just(Key::Stream(number)), Just(Key::Frequency(number)), Just(Key::Render(number)), Just(Key::Sampler(number, state)), Just(Key::VertexFloat(number)), Just(Key::Light(number)),
        ]);
        prop_oneof![numbered, Just(Key::Indices), Just(Key::Layout), Just(Key::VertexShader), Just(Key::PixelShader), Just(Key::Viewport), Just(Z_ENABLE)]
    }

    /// 状態を変える操作。値の語は 0 を多く含む。
    fn steps() -> impl Strategy<Value = Vec<Step>> {
        let word = prop_oneof![Just(0), 1..5u32, any::<u32>()];
        let step = prop_oneof![
            6 => (keys(), proptest::collection::vec(word, 1..5)).prop_map(|(key, words)| Step::Put(key, words)),
            2 => keys().prop_map(Step::Clear),
            1 => Just(Step::Record),
            1 => Just(Step::Drop),
        ];
        proptest::collection::vec(step, 0..60)
    }

    /// 並べ替えた `objects`。
    fn sorted(mut objects: Vec<u32>) -> Vec<u32> {
        objects.sort_unstable();
        objects
    }

    /// 留め `pins` から `object` を一つ外す。
    fn unpin(pins: &mut Vec<u32>, object: u32) {
        let at = pins.iter().position(|pinned| *pinned == object).expect("留めていないオブジェクトを外した");
        pins.swap_remove(at);
    }

    proptest! {
        /// 場面の外の描画は、場面の中で一度でも描いた後だけ受ける。記録の間は答えず、何も覚えない。
        #[test]
        fn drawing_starts_inside_a_scene(steps in proptest::collection::vec((any::<bool>(), proptest::bool::weighted(0.2)), 1..12)) {
            let mut state = State::new(false, 640, 480);
            let mut seen = false;
            for (scene, records) in steps {
                state.scene = scene;
                state.recording = records.then(Values::new);
                seen |= scene && !records;
                prop_assert_eq!(state.admit(), (!records).then_some(seen));
            }
        }

        /// 据えたときに留め、[`State::put`] と [`State::clear`] の答えたときに外せば、留めの数はいつも状態の持つオブジェクトの数と同じ。
        /// 記録の間に据えた値は装置の値を変えない。
        #[test]
        fn every_object_put_in_is_given_back_once(steps in steps()) {
            let mut state = State::new(false, 640, 480);
            let mut device: BTreeMap<Key, Vec<u32>> = state.values.iter().map(|(key, words)| (*key, words.all().to_vec())).collect();
            let mut pins: Vec<u32> = Vec::new();
            for step in steps {
                match step {
                    Step::Put(key, words) => {
                        let value = Words::from(words.as_slice());
                        if let Some(object) = key.held(&value) {
                            pins.push(object);
                        }
                        if state.recording.is_none() {
                            device.insert(key, words);
                        }
                        if let Some(object) = state.put(key, value) {
                            unpin(&mut pins, object);
                        }
                    }
                    Step::Clear(key) => {
                        device.remove(&key);
                        if let Some(object) = state.clear(key) {
                            unpin(&mut pins, object);
                        }
                        prop_assert_eq!(state.value(key), key.initial());
                    }
                    Step::Record => {
                        if state.recording.is_none() {
                            state.recording = Some(Values::new());
                        }
                    }
                    Step::Drop => {
                        for object in objects_in(&state.recording.take().unwrap_or_default()) {
                            unpin(&mut pins, object);
                        }
                    }
                }
                prop_assert_eq!(sorted(pins.clone()), sorted(state.held()));
                for (key, words) in &device {
                    prop_assert_eq!(state.value(*key), Some(words.as_slice()));
                }
                prop_assert_eq!(state.values.len(), device.len());
            }
        }

        /// 保存した装置の状態は、同じ値で開く。
        #[test]
        fn a_saved_state_opens_with_the_same_values(steps in steps(), depth in any::<bool>()) {
            let mut state = State::new(depth, 800, 600);
            for step in steps {
                if let Step::Put(key, words) = step {
                    let _object = state.put(key, words.as_slice().into());
                }
            }
            let opened: State = sake_save::read(&sake_save::write(&state)).expect("書いた状態を読める");
            prop_assert_eq!(&opened.values, &state.values);
            prop_assert_eq!(opened.value(Z_ENABLE), state.value(Z_ENABLE));
        }

        /// 設定していない D3DRS_ZENABLE は、深度の面を持つ装置なら 1、持たなければ 0。
        #[test]
        fn depth_testing_starts_on_only_with_a_depth_surface(depth in any::<bool>()) {
            prop_assert_eq!(State::new(depth, 4, 4).word(Z_ENABLE), Some(u32::from(depth)));
        }

        /// 画素だけのブロックと頂点だけのブロックの覚える状態は、全てを覚えるブロックも覚える。他の種類は何も覚えない。
        #[test]
        fn a_full_block_covers_the_partial_ones(key in keys(), other in 4..u32::MAX) {
            prop_assert!(key.covered(1) || !(key.covered(2) || key.covered(3)));
            prop_assert!(!key.covered(0) && !key.covered(other));
        }

        /// 標本・流れ・描画の状態の、装置に無い番号は知らない番号。
        #[test]
        fn known_numbers_end_where_the_hardware_ends(number in any::<u32>(), state in 0..14u32) {
            prop_assert_eq!(Key::Texture(number).known(), number < SAMPLERS);
            prop_assert_eq!(Key::Stream(number).known(), number < STREAMS);
            prop_assert!(!Key::Sampler(number, state).known() || number < SAMPLERS);
            prop_assert!(!Key::Render(number).known() || number < 210);
        }

        /// 頂点の並びは、状態に据えて読むと同じもので返る。
        #[test]
        fn a_bound_layout_reads_back(declaration in any::<u32>(), form in any::<u32>()) {
            for layout in [Layout::Unset, Layout::Form(form), Layout::Declared { declaration, form }] {
                let mut state = State::new(false, 1, 1);
                prop_assert_eq!(state.put(Key::Layout, layout.words().as_slice().into()), None);
                prop_assert_eq!(state.layout(), Some(layout));
            }
        }
    }
}
