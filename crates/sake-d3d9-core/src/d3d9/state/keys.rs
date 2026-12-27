//! 状態を指す鍵。

use super::*;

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

/// 塊の種類 `kind` (1 から始まる) の、番号の範囲の表 `lists` に `number` があるか。
///
/// # 契約
/// - 後: 種類の範囲のどれかに `number` が入れば真。無い種類は偽 @test(sake::guests d3d9block::the_default_host_matches_windows)
pub(super) fn listed(lists: &[&[(u32, u32)]], kind: u32, number: u32) -> bool {
    host_len(kind).checked_sub(1).and_then(|at| lists.get(at)).is_some_and(|ranges| ranges.iter().any(|(from, to)| *from <= number && number < *to))
}

impl Key {
    /// 番号を測ったか。
    ///
    /// # 契約
    /// - 後: 描画の状態・段の状態・標本の取り方は最初の値の表に在れば、他の番号は使える範囲に在れば真 @test(sake::guests d3d9state::the_default_host_matches_windows)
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
    #[must_use]
    pub fn readable(self) -> bool {
        !matches!(self, Key::Render(_) | Key::Stage(..) | Key::Sampler(..)) || self.initial().is_some()
    }

    /// 最初の値。
    ///
    /// # 契約
    /// - 拒む: 最初の値の無い状態 (視野・切り取りの矩形・光) と、実機が読みを断る番号なら `None`
    /// - 後: 実機の最初の値 @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9param::the_default_host_matches_windows)
    pub(super) fn initial(self) -> Option<&'static [u32]> {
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
    #[must_use]
    pub fn held(self, words: &Words) -> Option<u32> {
        match self {
            Key::Texture(_) | Key::Stream(_) | Key::Indices | Key::Layout | Key::VertexShader | Key::PixelShader => words.all().first().copied().filter(|object| *object != 0),
            Key::Render(_) | Key::Stage(..) | Key::Sampler(..) | Key::Transform(_) | Key::Material | Key::Light(_) | Key::LightOn(_) | Key::Plane(_) | Key::Viewport | Key::Scissor | Key::Patch | Key::Frequency(_)
            | Key::VertexFloat(_) | Key::VertexInt(_) | Key::VertexBool(_) | Key::PixelFloat(_) | Key::PixelInt(_) | Key::PixelBool(_) | Key::Palette => None,
        }
    }
}
