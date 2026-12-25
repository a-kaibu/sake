//! 装置の状態: 番号と値の表と、その初めの値。据える方法と読む方法は [`super::fixed`]・[`super::render`]・[`super::bind`]・[`super::shader`]。
//!
//! 全ての状態を一つの表 ([`State`]) に語の並びで持つ。状態の塊 ([`super::block`]) は同じ形の表を覚えて戻すだけになる。初めの値は
//! Windows 実機 (guest/d3d8state.golden) から build/d3d8.rs が作った表と、行列なら単位行列、他は 0。

use sake_save::Save;
use std::collections::BTreeMap;

use super::D3d8;
use super::object::{pin, unpin};
use sake::end::End;
use sake::guest::host_len;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::IDENTITY;
pub(super) use sake_d3d9_core::common::ONE;

include!(concat!(env!("OUT_DIR"), "/d3d8_state.rs"));

/// 描画の状態の番号の数。
pub(super) const RENDER_STATES: u32 = 256;
/// テクスチャの段の数。
pub(super) const STAGE_COUNT: u32 = 8;
/// 段の状態の番号の数。
pub(super) const STAGE_STATES: u32 = 30;
/// 頂点の流れの数。
pub(super) const STREAMS: u32 = 16;
/// 記されていない番号の初めの値 (実機の中で埋めたままの語)。
const UNDOCUMENTED: u32 = 0xBAAD_CAFE;

/// 16 語の 0。
const ZEROS: [u32; 17] = [0; 17];
/// 据えていないパレットの番号。
const NO_PALETTE: [u32; 1] = [0xFFFF];

/// 状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(super) enum Key {
    /// 描画の状態。
    #[save(1)]
    Render(#[save(1)] u32),
    /// 段と、テクスチャの段の状態。
    #[save(2)]
    Stage(#[save(1)] u32, #[save(2)] u32),
    /// 変換の行列。
    #[save(3)]
    Transform(#[save(1)] u32),
    /// 材質。
    #[save(4)]
    Material,
    /// ビューポート。
    #[save(5)]
    Viewport,
    /// 光。
    #[save(6)]
    Light(#[save(1)] u32),
    /// 光を点けているか。
    #[save(7)]
    LightOn(#[save(1)] u32),
    /// 切り取りの面。
    #[save(8)]
    Plane(#[save(1)] u32),
    /// 段のテクスチャ (オブジェクト)。
    #[save(9)]
    Texture(#[save(1)] u32),
    /// 頂点の流れ (オブジェクトと、頂点の間のバイト数)。
    #[save(10)]
    Stream(#[save(1)] u32),
    /// 番号のバッファ (オブジェクトと、足す番号)。
    #[save(11)]
    Indices,
    /// 頂点シェーダーの番号か、頂点の形。
    #[save(12)]
    VertexShader,
    /// 画素シェーダーの番号。
    #[save(13)]
    PixelShader,
    /// 頂点シェーダーの定数。
    #[save(14)]
    VertexConstant(#[save(1)] u32),
    /// 画素シェーダーの定数。
    #[save(15)]
    PixelConstant(#[save(1)] u32),
    /// 今のパレットの番号。
    #[save(16)]
    Palette,
}

impl Key {
    /// 値が Reset の後も残るか。
    ///
    /// # 契約
    /// - 後: 切り取りの面と画素シェーダーの定数なら真 @test(sake::guests d3d8reset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (全ての番号で定まる)
    pub(super) const fn survives(self) -> bool {
        matches!(self, Key::Plane(_) | Key::PixelConstant(_))
    }

    /// 初めの値。
    ///
    /// # 契約
    /// - 拒む: 初めの無い状態 (ビューポート・光) と、読めない描画の状態なら `None`
    /// - 後: 実機の初めの値 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_initial_values)
    ///
    /// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
    pub(super) fn initial(self) -> Option<&'static [u32]> {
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
    ///
    /// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
    pub(super) fn covered(self, kind: u32) -> bool {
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
    ///
    /// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
    fn documented(self) -> bool {
        self.initial().is_some_and(|words| *words != [UNDOCUMENTED])
    }

    /// 値 `words` の持つオブジェクト。
    ///
    /// # 契約
    /// - 拒む: オブジェクトを持つ状態でないか、NULL なら `None`
    /// - 後: 初めの語 @test(sake::guests d3d8state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    pub(super) fn held(self, words: &[u32]) -> Option<u32> {
        match self {
            Key::Texture(_) | Key::Stream(_) | Key::Indices => words.first().copied().filter(|object| *object != 0),
            Key::Render(_) | Key::Stage(..) | Key::Transform(_) | Key::Material | Key::Viewport | Key::Light(_) | Key::LightOn(_) | Key::Plane(_) | Key::VertexShader | Key::PixelShader | Key::VertexConstant(_) | Key::PixelConstant(_) | Key::Palette => None,
        }
    }
}

/// 状態の番号から値へ。
pub(super) type Values = BTreeMap<Key, Vec<u32>>;

/// 装置の状態。
#[derive(Debug, Default, Save)]
pub(super) struct State {
    /// 据えた値。無い番号は初めの値。
    #[save(1)]
    pub(super) values: Values,
    /// 記録している塊の値 (BeginStateBlock から EndStateBlock まで)。
    #[save(2)]
    pub(super) recording: Option<Values>,
}

impl State {
    /// 今の値。
    ///
    /// # 契約
    /// - 拒む: 初めの無い状態を据えていなければ `None`
    /// - 後: 据えた値か、初めの値 @test(sake::guests d3d8state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
    pub(super) fn value(&self, key: Key) -> Option<&[u32]> {
        self.values.get(&key).map(Vec::as_slice).or_else(|| key.initial())
    }

    /// 今の値の `at` 番目の語。
    ///
    /// # 契約
    /// - 拒む: 値が無いか、語が無ければ 0
    /// - 後: 今の語 @test(sake::guests d3d8state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
    pub(super) fn word(&self, key: Key, at: usize) -> u32 {
        self.value(key).and_then(|words| words.get(at)).copied().unwrap_or(0)
    }

    /// 点けた光の番号。
    ///
    /// # 契約
    /// - 後: 小さい番号からの並び @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (アプリが決める)
    pub(super) fn lit(&self) -> Vec<u32> {
        let lamps = self.values.range(Key::LightOn(0)..=Key::LightOn(u32::MAX));
        lamps.filter_map(|(key, words)| if let Key::LightOn(index) = key { words.iter().any(|word| *word != 0).then_some(*index) } else { None }).collect()
    }

    /// 値 `words` を状態 `key` に置く。塊を記録していればその塊へ、いなければ装置の値へ。
    ///
    /// # 契約
    /// - 拒む: 前に置いてあった値が無ければ `None`
    /// - 後: 値が置かれ、前に置いてあった値 @test(sake::guests d3d8state::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 値はいつも置く
    ///
    /// 篩型で絞らない: 番号と語はどの値でも (表に置くだけ)
    #[flux_rs::spec(fn(&mut Self, Key, Vec<u32>) -> Option<Vec<u32>>)]
    fn put(&mut self, key: Key, words: Vec<u32>) -> Option<Vec<u32>> {
        self.recording.as_mut().unwrap_or(&mut self.values).insert(key, words)
    }
}

/// 装置 `device` の状態 `key` に値 `words` を据える。塊を記録しているときは装置の値を変えず、塊に足す。
///
/// # 契約
/// - 拒む: 装置でないか、値の持つオブジェクトが無ければ `api` の `End`
/// - 後: 値が `words` になり、値の持つオブジェクトを留め、前の値の持つオブジェクトの留めを外した @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 留めを外して消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Key, Vec<u32>) -> Result<(), End>)]
pub(super) fn set_value(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, device: u32, key: Key, words: Vec<u32>) -> Result<(), End> {
    if let Some(object) = key.held(&words) {
        pin(ctx.dll_mut(), api, object)?;
    }
    let old = ctx.dll_mut().device_mut(api, device)?.state.put(key, words);
    release_values(ctx, api, old.map(|words| (key, words)))
}

/// 値 `values` の持つオブジェクトの留めを外す。
///
/// # 契約
/// - 前: `values` は留めた値で、もうどの表にも無い @caller
/// - 拒む: 留めが無ければ `End`
/// - 後: 全ての留めを外した @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, I) -> Result<(), End>)]
pub(super) fn release_values<I: IntoIterator<Item = (Key, Vec<u32>)>>(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, values: I) -> Result<(), End> {
    for (key, words) in values {
        if let Some(object) = key.held(&words) {
            unpin(ctx, api, object)?;
        }
    }
    Ok(())
}
