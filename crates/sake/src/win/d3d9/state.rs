//! 装置の状態: 番号と値の表と、その初めの値。据える方法と読む方法は [`super::numbered`]・[`super::fixed`]・[`super::bind`]・
//! [`super::constants`]・[`super::declaration`]。
//!
//! 全ての状態を一つの表 ([`State`]) に語の並びで持つ。状態のブロック ([`super::block`]) は同じ形の表を覚えて戻すだけになる。
//! 初めの値と読める番号は Windows 実機 (guest/d3d9state.golden) から、種類ごとにブロックの覚える番号は guest/d3d9block.golden から
//! build/d3d9.rs が作った表。
//!
//! 据えた資源の見せる参照は増えない。参照が 0 になっても据えている間は中身が残り、外したときに消える ([`super::object::counts::pin`])。

use std::collections::BTreeMap;

use super::D3d9;
use super::object::counts::{pin, unpin};
use super::device::ONE;
use crate::end::End;
use crate::guest::host_len;
use crate::win::ctx::Ctx;
use crate::win::d3d::IDENTITY;

include!(concat!(env!("OUT_DIR"), "/d3d9_state.rs"));
include!(concat!(env!("OUT_DIR"), "/d3d9_blocks.rs"));

/// 画素の標本の数。
pub(super) const SAMPLERS: u32 = 16;
/// 頂点の流れの数。
pub(super) const STREAMS: u32 = 16;
/// 材質の語の数 (他の 0 で始まる値の一番長いもの)。
const ZEROS: [u32; 17] = [0; 17];
/// 据えていないパレットの番号。
const NO_PALETTE: [u32; 1] = [0xFFFF];
/// 頂点の流れの、流れごとの割合の最初の値。
const EVERY_VERTEX: [u32; 1] = [1];
/// 状態のブロックを作るときに正しく写る、浮動小数点のシェーダーの定数の数。
const FIRST_FLOATS: u32 = 128;

/// 状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    /// 描画の状態 (D3DRENDERSTATETYPE)。
    Render(u32),
    /// テクスチャの段の状態 (段と D3DTEXTURESTAGESTATETYPE)。
    Stage(u32, u32),
    /// 標本の取り方 (標本の番号と D3DSAMPLERSTATETYPE)。
    Sampler(u32, u32),
    /// 標本のテクスチャ (オブジェクト)。
    Texture(u32),
    /// 変換の行列。
    Transform(u32),
    /// 材質。
    Material,
    /// 光。
    Light(u32),
    /// 光を点けているか。
    LightOn(u32),
    /// 切り取りの面。
    Plane(u32),
    /// 視野。
    Viewport,
    /// 切り取りの矩形。
    Scissor,
    /// 面の分け方の細かさ (SetNPatchMode)。
    Patch,
    /// 頂点の流れ (頂点バッファ、始まりのバイト、頂点一つのバイト数)。
    Stream(u32),
    /// 頂点の流れの割合 (SetStreamSourceFreq)。
    Frequency(u32),
    /// インデックスのバッファ (オブジェクト)。
    Indices,
    /// 頂点の並び ([`Layout`] の語)。
    Layout,
    /// 頂点シェーダー (オブジェクト)。
    VertexShader,
    /// 画素シェーダー (オブジェクト)。
    PixelShader,
    /// 頂点シェーダーの浮動小数点の定数。
    VertexFloat(u32),
    /// 頂点シェーダーの整数の定数。
    VertexInt(u32),
    /// 頂点シェーダーの真偽の定数。
    VertexBool(u32),
    /// 画素シェーダーの浮動小数点の定数。
    PixelFloat(u32),
    /// 画素シェーダーの整数の定数。
    PixelInt(u32),
    /// 画素シェーダーの真偽の定数。
    PixelBool(u32),
    /// 今のパレットの番号。
    Palette,
}

/// 据えた頂点の並び。
///
/// 実機 (guest/d3d9own.golden): SetFVF(0) は、最後に据えたのが宣言 (NULL も) なら何も変えず、形か、まだ何も据えていなければ要素の無い宣言を据える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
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
    #[flux_rs::spec(fn(Self) -> [u32; 3])]
    pub(super) const fn words(self) -> [u32; 3] {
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
    #[flux_rs::spec(fn([u32; 3]) -> Option<Self>)]
    pub(super) const fn from_words(words: [u32; 3]) -> Option<Self> {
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
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn form(self) -> u32 {
        match self {
            Layout::Unset => 0,
            Layout::Form(form) | Layout::Declared { form, .. } => form,
        }
    }
}

/// D3DRS_ZENABLE。
pub(super) const Z_ENABLE: Key = Key::Render(7);

/// 一つの状態の値の語。一語の値は領域を取らない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Words {
    /// 一語。
    One(u32),
    /// 語の並び。
    Many(Box<[u32]>),
}

impl Words {
    /// 語の並び。
    ///
    /// # 契約
    /// - 後: 全ての語 @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (貸すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u32])]
    pub(super) fn all(&self) -> &[u32] {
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
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from(word: u32) -> Self {
        Words::One(word)
    }
}

impl From<&[u32]> for Words {
    /// # 契約
    /// - 後: `words` の写し @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&[u32]) -> Self)]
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
#[flux_rs::spec(fn(&[&[(u32, u32)]], u32, u32) -> bool)]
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
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) fn known(self) -> bool {
        match self {
            Key::Render(state) => RENDER_STATES.get(host_len(state)).is_some(),
            Key::Stage(stage, state) => TEXTURE_STAGES.get(host_len(stage)).is_some_and(|states| states.get(host_len(state)).is_some()),
            Key::Sampler(sampler, state) => sampler < SAMPLERS && SAMPLER_STATE.get(host_len(state)).is_some(),
            Key::Texture(sampler) => sampler < SAMPLERS,
            Key::Stream(stream) | Key::Frequency(stream) => stream < STREAMS,
            Key::Transform(state) => crate::win::d3d::is_transform(state),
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
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) fn readable(self) -> bool {
        !matches!(self, Key::Render(_) | Key::Stage(..) | Key::Sampler(..)) || self.initial().is_some()
    }

    /// 最初の値。
    ///
    /// # 契約
    /// - 拒む: 最初の値の無い状態 (視野・切り取りの矩形・光) と、実機が読みを断る番号なら `None`
    /// - 後: 実機の最初の値 @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Self) -> Option<&[u32]>)]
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
    #[flux_rs::spec(fn(Self, u32) -> bool)]
    pub(super) fn covered(self, kind: u32) -> bool {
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
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) const fn first_source(self) -> Self {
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
    #[flux_rs::spec(fn(Self, &Words) -> Option<u32>)]
    fn held(self, words: &Words) -> Option<u32> {
        match self {
            Key::Texture(_) | Key::Stream(_) | Key::Indices | Key::Layout | Key::VertexShader | Key::PixelShader => words.all().first().copied().filter(|object| *object != 0),
            Key::Render(_) | Key::Stage(..) | Key::Sampler(..) | Key::Transform(_) | Key::Material | Key::Light(_) | Key::LightOn(_) | Key::Plane(_) | Key::Viewport | Key::Scissor | Key::Patch | Key::Frequency(_)
            | Key::VertexFloat(_) | Key::VertexInt(_) | Key::VertexBool(_) | Key::PixelFloat(_) | Key::PixelInt(_) | Key::PixelBool(_) | Key::Palette => None,
        }
    }
}

/// 状態の番号から値へ。
pub(super) type Values = BTreeMap<Key, Words>;

/// 値 `values` の持つ全てのオブジェクト (同じものが二度現れることがある)。
///
/// # 契約
/// - 後: 据えたテクスチャ・頂点とインデックスのバッファ・頂点の宣言の番地 @test(sake::guests d3d9state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Values) -> Vec<u32>)]
pub(super) fn objects_in(values: &Values) -> Vec<u32> {
    let mut found = Vec::new();
    for (key, words) in values {
        found.extend(key.held(words));
    }
    found
}

/// 装置の描画の状態。
#[derive(Debug)]
pub(super) struct State {
    /// 自動の深度の面を持つ装置か (D3DRS_ZENABLE の最初の値が変わる)。
    depth: bool,
    /// 据えた値。無い番号は最初の値。
    pub(super) values: Values,
    /// 記録しているブロックの値 (BeginStateBlock から EndStateBlock まで)。
    pub(super) recording: Option<Values>,
    /// 場面の中か。
    pub(super) scene: bool,
    /// 場面の中で描いたことがあるか。
    pub(super) drew: bool,
}

impl State {
    /// 描く先が `width`×`height` の、作ったばかりの装置の状態。
    ///
    /// # 契約
    /// - 後: 何も設定せず、何も据えず、視野と切り取りの矩形は描く先の全体で、場面の外 @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(bool, u32, u32) -> Self)]
    pub(super) fn new(depth: bool, width: u32, height: u32) -> Self {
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
    pub(super) fn fit(&mut self, width: u32, height: u32) {
        self.values.insert(Key::Viewport, [0, 0, width, height, 0, ONE].as_slice().into());
        self.values.insert(Key::Scissor, [0, 0, width, height].as_slice().into());
    }

    /// 今の値。
    ///
    /// # 契約
    /// - 拒む: 据えていない光、実機が読みを断る番号、深度の面を持つ装置の設定していない D3DRS_ZENABLE なら `None`
    /// - 後: 据えた値か、最初の値 @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Key) -> Option<&[u32]>)]
    pub(super) fn value(&self, key: Key) -> Option<&[u32]> {
        match self.values.get(&key) {
            Some(words) => Some(words.all()),
            None if self.depth && key == Z_ENABLE => None,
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
    #[flux_rs::spec(fn(&Self, Key) -> Option<u32>)]
    pub(super) fn word(&self, key: Key) -> Option<u32> {
        self.value(key)?.first().copied()
    }

    /// `N` 語の状態の今の値。
    ///
    /// # 契約
    /// - 拒む: [`State::value`] が無いか、`N` 語でなければ `None`
    /// - 後: 今の値の全ての語 @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Key) -> Option<[u32; _]>)]
    pub(super) fn words<const N: usize>(&self, key: Key) -> Option<[u32; N]> {
        self.value(key)?.try_into().ok()
    }

    /// 据えたオブジェクトの状態 `key` の、今据えているオブジェクト。
    ///
    /// # 契約
    /// - 拒む: 据えていなければ `None`
    /// - 後: 最後に据えたオブジェクトの番地 @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Key) -> Option<u32>)]
    pub(super) fn bound(&self, key: Key) -> Option<u32> {
        self.values.get(&key).and_then(|words| key.held(words))
    }

    /// 据えた頂点の並び。
    ///
    /// # 契約
    /// - 拒む: [`Layout::words`] の作らない語なら `End`
    /// - 後: 最後に据えた宣言か形 @test(sake::guests d3d9own::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&Self) -> Result<Layout, End>)]
    pub(super) fn layout(&self) -> Result<Layout, End> {
        self.words(Key::Layout).and_then(Layout::from_words).ok_or(crate::win::state("頂点の並びでない語"))
    }

    /// 装置の状態と記録の持つ全てのオブジェクト (同じものが二度現れることがある)。
    ///
    /// # 契約
    /// - 後: 据えたものと記録したものの番地
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u32>)]
    pub(super) fn held(&self) -> Vec<u32> {
        let mut found = objects_in(&self.values);
        if let Some(recorded) = &self.recording {
            found.extend(objects_in(recorded));
        }
        found
    }

    /// 値 `words` を状態 `key` に置く。ブロックを記録していればそのブロックへ、いなければ装置の値へ。
    ///
    /// # 契約
    /// - 拒む: 前に置いてあった値が無ければ `None`
    /// - 後: 値が置かれ、前に置いてあった値 @test(sake::guests d3d9block::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 値はいつも置く
    ///
    /// 篩型で絞らない: 番号と語はどの値でも (表に置くだけ)
    #[flux_rs::spec(fn(&mut Self, Key, Words) -> Option<Words>)]
    fn put(&mut self, key: Key, words: Words) -> Option<Words> {
        self.recording.as_mut().unwrap_or(&mut self.values).insert(key, words)
    }
}

/// 装置 `device` の状態 `key` に値 `words` を据える。ブロックを記録しているときは装置の値を変えず、ブロックに足す。
///
/// # 契約
/// - 拒む: 装置でないか、値の持つオブジェクトが無ければ `api` の `End`
/// - 後: 値が `words` になり、値の持つオブジェクトを留め、前の値の持つオブジェクトの留めを外した @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 留めを外して消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key, Words) -> Result<(), End>)]
pub(super) fn set_value(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, key: Key, words: Words) -> Result<(), End> {
    if let Some(object) = key.held(&words) {
        pin(ctx.dll_mut(), api, object)?;
    }
    let old = ctx.dll_mut().device_mut(api, device)?.state.put(key, words);
    match old.and_then(|words| key.held(&words)) {
        Some(object) => unpin(ctx, api, object),
        None => Ok(()),
    }
}

/// 装置 `device` の状態 `key` を最初の値に戻す。
///
/// # 契約
/// - 拒む: 装置でないか、前の値の持つオブジェクトを消せなければ `api` の `End`
/// - 後: 据えた値が無く、前の値の持つオブジェクトの留めを外した @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 留めを外して消す途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表から外すだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key) -> Result<(), End>)]
pub(super) fn clear_value(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, key: Key) -> Result<(), End> {
    let old = ctx.dll_mut().device_mut(api, device)?.state.values.remove(&key);
    match old.and_then(|words| key.held(&words)) {
        Some(object) => unpin(ctx, api, object),
        None => Ok(()),
    }
}

/// 値 `values` の持つオブジェクトを留める。
///
/// # 契約
/// - 拒む: 無いオブジェクトを持てば `End`
/// - 後: 値の持つオブジェクトの留めが一つずつ増えた @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 途中まで留めて止まる
///
/// 篩型で絞らない: 語はどの値でも (引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, &Values) -> Result<(), End>)]
pub(super) fn keep_values(d3d: &mut D3d9, api: &'static str, values: &Values) -> Result<(), End> {
    for object in objects_in(values) {
        pin(d3d, api, object)?;
    }
    Ok(())
}

/// 値 `values` の持つオブジェクトの留めを外す。
///
/// # 契約
/// - 前: `values` は留めた値で、もうどの表にも無い @caller
/// - 拒む: 留めが無ければ `End`
/// - 後: 全ての留めを外した @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Values) -> Result<(), End>)]
pub(super) fn release_values(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, values: Values) -> Result<(), End> {
    for object in objects_in(&values) {
        unpin(ctx, api, object)?;
    }
    Ok(())
}
