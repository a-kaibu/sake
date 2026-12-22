//! 状態の物 (混ぜ方・深さとステンシル・塗り方・標本の取り方) を作り、説明を尋ねる方法。
//!
//! 実機 (guest/d3d11make.golden): 説明は使わない欄を決まった値に直して持ち、直した説明が同じなら同じ物を返す。

use super::Kind as Child;
use super::create::{BAD, Refused, failed, words};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::object::{Face, Id, Kind, face, make, put};
use crate::win::dxgi::{Dxgi, S_FALSE};
use crate::win::ole32::com::S_OK;

/// 状態の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Class {
    /// ID3D11BlendState1。
    Blend,
    /// ID3D11DepthStencilState。
    Depth,
    /// ID3D11RasterizerState1。
    Raster,
    /// ID3D11SamplerState。
    Sampler,
}

/// 状態の物。
#[derive(Debug, PartialEq, Eq)]
pub(in crate::win) struct State {
    /// 種類。
    pub(in crate::win) class: Class,
    /// 作った装置。
    device: Id,
    /// 直した説明の語 (混ぜ方と塗り方は版 1 の説明)。
    pub(in crate::win) desc: Vec<u32>,
}

/// 混ぜ方の一つの描く先 (D3D11_RENDER_TARGET_BLEND_DESC1 の語)。
type Target = [u32; 10];

/// D3D11_LOGIC_OP_NOOP。
const NOOP: u32 = 4;

/// D3D11_BLEND の番号か (`alpha` なら、色の係数を除く)。
///
/// # 契約
/// - 後: 1 から 19 のうち 12 と 13 を除いた番号なら真。アルファの欄は 3・4・9・10・16・17 も除く @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_state_enums)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, bool) -> bool)]
pub(super) const fn factor(value: u32, alpha: bool) -> bool {
    matches!(value, 1..=11 | 14..=19) && !(alpha && matches!(value, 3 | 4 | 9 | 10 | 16 | 17))
}

/// 混ぜ方の一つの描く先を確かめて直す。
///
/// # 契約
/// - 拒む: 混ぜるときの誤った係数か演算、15 より大きい書く色は E_INVALIDARG、論理の演算は `Unmeasured`
/// - 後: 混ぜない描く先は {0, 0, ONE, ZERO, ADD, ONE, ZERO, ADD, NOOP, 書く色}、混ぜる描く先は旗を 1 にした値 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn(Target) -> Result<Target, Refused>)]
const fn target(desc: Target) -> Result<Target, Refused> {
    let [enable, logic, from, to, op, from_alpha, to_alpha, op_alpha, _, mask] = desc;
    if logic != 0 {
        return Err(Refused::Unmeasured(D3d11Case::LogicOp));
    }
    if mask > 15 {
        return Err(BAD);
    }
    if enable == 0 {
        return Ok([0, 0, 2, 1, 1, 2, 1, 1, NOOP, mask]);
    }
    let known = factor(from, false) && factor(to, false) && factor(from_alpha, true) && factor(to_alpha, true) && matches!(op, 1..=5) && matches!(op_alpha, 1..=5);
    if known { Ok([1, 0, from, to, op, from_alpha, to_alpha, op_alpha, NOOP, mask]) } else { Err(BAD) }
}

/// 混ぜ方の説明 (版 1 の 82 語) を直す。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 二つの旗は 0 か 1。描く先ごとに分けないなら全ての描く先が一つ目と同じ @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn(u32, u32, &[Target; _]) -> Result<Vec<u32>, Refused>)]
fn blend(coverage: u32, independent: u32, targets: &[Target; 8]) -> Result<Vec<u32>, Refused> {
    let apart = independent != 0;
    let mut desc = vec![u32::from(coverage != 0), u32::from(apart)];
    let [first, ..] = targets;
    for each in targets {
        desc.extend(target(if apart { *each } else { *first })?);
    }
    Ok(desc)
}

/// D3D11_COMPARISON_FUNC の番号か。
///
/// # 契約
/// - 後: 1 から 8 なら真 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_state_enums)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn comparison(value: u32) -> bool {
    matches!(value, 1..=8)
}

/// 深さとステンシルの説明の 13 語を直す。
///
/// # 契約
/// - 拒む: 使う欄の誤った番号は E_INVALIDARG
/// - 後: 深さを使わなければ {0, 1, LESS}、ステンシルを使わなければ {0, 0xFFFF, KEEP・KEEP・KEEP・ALWAYS の二組} @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn([u32; _]) -> Result<Vec<u32>, Refused>)]
fn depth(desc: [u32; 13]) -> Result<Vec<u32>, Refused> {
    let [enable, write, func, stencil, masks, a0, a1, a2, a3, b0, b1, b2, b3] = desc;
    let faces = [a0, a1, a2, a3, b0, b1, b2, b3];
    if enable != 0 && (write > 1 || !comparison(func)) {
        return Err(BAD);
    }
    if stencil != 0 && !faces.iter().all(|value| comparison(*value)) {
        return Err(BAD);
    }
    let mut words = if enable == 0 { vec![0, 1, 2] } else { vec![1, write, func] };
    if stencil == 0 {
        words.extend([0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8]);
    } else {
        words.extend([1, masks & 0xFFFF]);
        words.extend(faces);
    }
    Ok(words)
}

/// 塗り方の説明 (版 1 の 11 語) を直す。
///
/// # 契約
/// - 拒む: 誤った塗り方か裏の消し方は E_INVALIDARG、標本の数を決める説明は `Unmeasured`
/// - 後: 真偽の欄は 0 か 1 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn([u32; _]) -> Result<Vec<u32>, Refused>)]
fn raster(desc: [u32; 11]) -> Result<Vec<u32>, Refused> {
    let [fill, cull, front, bias, clamp, slope, clip, scissor, multisample, line, forced] = desc;
    if !matches!(fill, 2 | 3) || !matches!(cull, 1..=3) {
        return Err(BAD);
    }
    if forced != 0 {
        return Err(Refused::Unmeasured(D3d11Case::ForcedSamples));
    }
    let flag = |value: u32| u32::from(value != 0);
    Ok(vec![fill, cull, flag(front), bias, clamp, slope, flag(clip), flag(scissor), flag(multisample), flag(line), 0])
}

/// D3D11_FILTER の番号か。
///
/// # 契約
/// - 後: 点と線の 8 通りと非等方を、そのまま・比べる・最小・最大の 4 組に並べた番号なら真 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_state_enums)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn filter(value: u32) -> bool {
    value < 0x200 && matches!(value & 0x7F, 0 | 1 | 4 | 5 | 0x10 | 0x11 | 0x14 | 0x15 | 0x55)
}

/// 標本の取り方の説明の 13 語を直す。
///
/// # 契約
/// - 拒む: 使う欄の誤った番号は E_INVALIDARG
/// - 後: 非等方でなければ非等方の度は 0、比べなければ比べ方は 1、縁を使わなければ縁の色は 0 @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn([u32; _]) -> Result<Vec<u32>, Refused>)]
fn sampler(desc: [u32; 13]) -> Result<Vec<u32>, Refused> {
    let [kind, u, v, w, bias, anisotropy, func, r, g, b, a, least, most] = desc;
    let addresses = [u, v, w];
    let anisotropic = kind & 0x55 == 0x55;
    let compares = kind & 0x180 == 0x80;
    if !filter(kind) || !addresses.iter().all(|address| matches!(address, 1..=5)) || (anisotropic && !matches!(anisotropy, 1..=16)) || (compares && !comparison(func)) {
        return Err(BAD);
    }
    let [r, g, b, a] = if addresses.contains(&4) { [r, g, b, a] } else { [0; 4] };
    let anisotropy = if anisotropic { anisotropy } else { 0 };
    Ok(vec![kind, u, v, w, bias, anisotropy, if compares { func } else { 1 }, r, g, b, a, least, most])
}

impl Dxgi {
    /// 同じ装置の、直した説明が同じ状態の番号。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 見せる参照か結び付きの残る、等しい状態 @test(sake::guests d3d11make::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    fn state_like(&self, state: &State) -> Option<Id> {
        self.ids().find(|id| matches!(self.object(*id).map(|object| &object.kind), Ok(Kind::Child(Child::State(known))) if known == state))
    }

    /// 番号 `id` の、種類 `class` の状態。
    ///
    /// # 契約
    /// - 拒む: 種類の合う状態でなければ `None`
    /// - 後: 状態
    /// - 失敗: 何も変えない
    pub(super) fn state_of(&self, id: Id, class: Class) -> Option<&State> {
        let Kind::Child(Child::State(state)) = &self.object(id).ok()?.kind else {
            return None;
        };
        (state.class == class).then_some(state)
    }
}

/// 直した説明の状態を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でない、測っていない組、書けない出力先なら `End`
/// - 後: 同じ装置の等しい状態があればその参照を一つ増やし、無ければ参照 1 で作って S_OK。誤った説明は E_INVALIDARG で NULL。出力先が NULL で受ける説明なら作らず S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, Class, Result<Vec<u32>, Refused>, u32) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: u32, class: Class, checked: Result<Vec<u32>, Refused>, out: u32) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this)?.0;
    let desc = match checked {
        Ok(desc) => desc,
        Err(refused) => return failed(ctx, api, out, refused),
    };
    if out == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let state = State { class, device, desc };
    let made = match ctx.dll().state_like(&state) {
        Some(id) => {
            ctx.dll_mut().retain(id)?;
            face(ctx, id, Face::Main)?
        }
        None => make(ctx, Kind::Child(Child::State(state)), vec![device], Vec::new())?,
    };
    put(ctx, api, out, &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 版 0 の描く先の 8 語を版 1 の 10 語にする。
///
/// # 契約
/// - 後: 論理の演算の無い、同じ混ぜ方 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (並べ替えるだけ)
#[flux_rs::spec(fn([u32; _]) -> Target)]
const fn widened(desc: [u32; 8]) -> Target {
    let [enable, from, to, op, from_alpha, to_alpha, op_alpha, mask] = desc;
    [enable, 0, from, to, op, from_alpha, to_alpha, op_alpha, NOOP, mask]
}

/// `words` の `at` 番目の描く先の `N` 語。
///
/// # 契約
/// - 後: 並びの外は 0
///
/// 篩型で絞らない: 番号はどの値でも (外は 0)
#[flux_rs::spec(fn<const N>(&[u32], usize) -> [u32; _])]
fn slot<const N: usize>(words: &[u32], at: usize) -> [u32; N] {
    let start = at.saturating_mul(N).saturating_add(2);
    core::array::from_fn(|word| words.get(start.saturating_add(word)).copied().unwrap_or(0))
}

/// 混ぜ方の書く色の語の、使う下のバイト (後ろの 3 バイトは詰め物)。
///
/// # 契約
/// - 後: 語の最後だけが下の 8 ビット
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
#[flux_rs::spec(fn<const N>([u32; _]) -> [u32; _])]
fn padded<const N: usize>(mut desc: [u32; N]) -> [u32; N] {
    if let Some(mask) = desc.last_mut() {
        *mask &= 0xFF;
    }
    desc
}

/// ID3D11Device::CreateBlendState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら混ぜ方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_blend_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateBlendState";
    let checked = words::<66>(ctx, API, desc)?.ok_or(BAD).and_then(|desc| {
        let targets = core::array::from_fn(|at| widened(padded(slot::<8>(&desc, at))));
        blend(desc[0], desc[1], &targets)
    });
    create(ctx, API, this, Class::Blend, checked, out)
}

/// ID3D11Device1::CreateBlendState1。
///
/// # 契約
/// - 拒む: 装置でない、論理の演算の説明、読み書きできない番地なら `End`
/// - 後: 受ける説明なら混ぜ方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_blend_state1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device1::CreateBlendState1";
    let checked = words::<82>(ctx, API, desc)?.ok_or(BAD).and_then(|desc| {
        let targets = core::array::from_fn(|at| padded(slot::<10>(&desc, at)));
        blend(desc[0], desc[1], &targets)
    });
    create(ctx, API, this, Class::Blend, checked, out)
}

/// ID3D11Device::CreateDepthStencilState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら深さとステンシルの状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_depth_stencil_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateDepthStencilState";
    let checked = words(ctx, API, desc)?.ok_or(BAD).and_then(depth);
    create(ctx, API, this, Class::Depth, checked, out)
}

/// ID3D11Device::CreateRasterizerState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_rasterizer_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateRasterizerState";
    let checked = words::<10>(ctx, API, desc)?.ok_or(BAD).and_then(|[a, b, c, d, e, f, g, h, i, j]| raster([a, b, c, d, e, f, g, h, i, j, 0]));
    create(ctx, API, this, Class::Raster, checked, out)
}

/// ID3D11Device1::CreateRasterizerState1。
///
/// # 契約
/// - 拒む: 装置でない、標本の数を決める説明、読み書きできない番地なら `End`
/// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_rasterizer_state1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device1::CreateRasterizerState1";
    let checked = words(ctx, API, desc)?.ok_or(BAD).and_then(raster);
    create(ctx, API, this, Class::Raster, checked, out)
}

/// ID3D11Device::CreateSamplerState。
///
/// # 契約
/// - 拒む: 装置でない、測っていない縁の色、読み書きできない番地なら `End`
/// - 後: 受ける説明なら標本の取り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_sampler_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateSamplerState";
    let checked = words(ctx, API, desc)?.ok_or(BAD).and_then(sampler);
    create(ctx, API, this, Class::Sampler, checked, out)
}

/// 状態の説明の語を `out` へ書く。
///
/// # 契約
/// - 拒む: 種類の合う状態でないか、書けない出力先なら `End`
/// - 後: 直した説明から `pick` の選んだ語を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Dxgi>, &str, Class, (u32, u32), F) -> Result<Reply, End>)]
fn describe<F: Fn(usize) -> bool>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, class: Class, (this, out): (u32, u32), pick: F) -> Result<Reply, End> {
    let id = ctx.dll().id(api, this)?;
    let state = ctx.dll().state_of(id, class).ok_or(unsupported(api, D3d11Case::NotState))?;
    let mut bytes = Vec::new();
    for (at, word) in state.desc.iter().enumerate() {
        if pick(at) {
            bytes.extend(word.to_le_bytes());
        }
    }
    put(ctx, api, out, &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11BlendState::GetDesc。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を版 0 の並びで書く @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn blend_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (u32, u32)) -> Result<Reply, End> {
    // 版 1 の描く先の 10 語のうち、論理の演算の 2 語を除く。
    describe(ctx, "ID3D11BlendState::GetDesc", Class::Blend, args, |at| at.checked_sub(2).is_none_or(|word| !matches!(word % 10, 1 | 8)))
}

/// ID3D11BlendState1::GetDesc1。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を書く @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn blend_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (u32, u32)) -> Result<Reply, End> {
    describe(ctx, "ID3D11BlendState1::GetDesc1", Class::Blend, args, |_| true)
}

/// ID3D11DepthStencilState::GetDesc。
///
/// # 契約
/// - 拒む: 深さとステンシルの状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn depth_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (u32, u32)) -> Result<Reply, End> {
    describe(ctx, "ID3D11DepthStencilState::GetDesc", Class::Depth, args, |_| true)
}

/// ID3D11RasterizerState::GetDesc。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明の、版 0 の 10 語を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn raster_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (u32, u32)) -> Result<Reply, End> {
    describe(ctx, "ID3D11RasterizerState::GetDesc", Class::Raster, args, |at| at < 10)
}

/// ID3D11RasterizerState1::GetDesc1。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を書く @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn raster_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (u32, u32)) -> Result<Reply, End> {
    describe(ctx, "ID3D11RasterizerState1::GetDesc1", Class::Raster, args, |_| true)
}

/// ID3D11SamplerState::GetDesc。
///
/// # 契約
/// - 拒む: 標本の取り方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn sampler_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (u32, u32)) -> Result<Reply, End> {
    describe(ctx, "ID3D11SamplerState::GetDesc", Class::Sampler, args, |_| true)
}
