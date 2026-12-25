//! 状態の物 (混ぜ方・深さとステンシル・塗り方・標本の取り方) を作り、説明を尋ねる方法。
//!
//! 実機 (guest/d3d11make.golden): 説明は使わない欄を決まった値に直して持ち、直した説明が同じなら同じ物を返す。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::ComObject;
use super::Kind as Child;
use super::create::{failed, words};
use sake_d3d11_core::describe::Refused;
use sake_d3d11_core::states::{Class, blend, blend1, depth, raster, raster2, sampler};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, face, make, put, put_words};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;
use crate::dxgi::{Dxgi, S_FALSE};
use sake::win::ole32::com::S_OK;

/// 状態の物。
#[derive(Debug, PartialEq, Eq, Save)]
pub(crate) struct State {
    /// 種類。
    #[save(1)]
    pub(crate) class: Class,
    /// 作った装置。
    #[save(2)]
    device: Id,
    /// 直した説明の語 (混ぜ方と塗り方は版 1 の説明)。
    #[save(3)]
    pub(crate) desc: Vec<u32>,
}

impl Dxgi {
    /// 同じ装置の、直した説明が同じ状態の番号。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 見せる参照か結び付きの残る、等しい状態 @test(sake::guests d3d11make::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    fn state_like(&self, state: &State) -> Option<Id> {
        self.find(|object| matches!(&object.kind, Kind::Child(Child::State(known)) if known == state))
    }

    /// 番号 `id` の、種類 `class` の状態。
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

/// ID3D11Device::CreateBlendState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら混ぜ方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_blend_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateBlendState";
    let checked = words::<66>(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(|desc| blend(&desc));
    create(ctx, API, this.0, Class::Blend, checked, out.get())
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_blend_state1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device1::CreateBlendState1";
    let checked = words::<82>(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(|desc| blend1(&desc));
    create(ctx, API, this.0, Class::Blend, checked, out.get())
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_depth_stencil_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateDepthStencilState";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(depth);
    create(ctx, API, this.0, Class::Depth, checked, out.get())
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_rasterizer_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateRasterizerState";
    let checked = words::<10>(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(|[a, b, c, d, e, f, g, h, i, j]| raster([a, b, c, d, e, f, g, h, i, j, 0]));
    create(ctx, API, this.0, Class::Raster, checked, out.get())
}

/// ID3D11Device1::CreateRasterizerState1。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_rasterizer_state1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device1::CreateRasterizerState1";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(raster);
    create(ctx, API, this.0, Class::Raster, checked, out.get())
}

/// ID3D11Device3::CreateRasterizerState2。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11later::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_rasterizer_state2(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device3::CreateRasterizerState2";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(raster2);
    create(ctx, API, this.0, Class::Raster, checked, out.get())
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_sampler_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateSamplerState";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(sampler);
    create(ctx, API, this.0, Class::Sampler, checked, out.get())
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
#[flux_rs::spec(fn<F>(&mut Ctx<Dxgi>, &str, Class, (ComObject, Va), F) -> Result<Reply, End>)]
fn describe<F: Fn(usize) -> bool>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, class: Class, (this, out): (ComObject, Va), pick: F) -> Result<Reply, End> {
    let id = ctx.dll().id(api, this.0)?;
    let state = ctx.dll().state_of(id, class).ok_or(unsupported(api, D3d11Case::NotState))?;
    let mut bytes = Vec::new();
    for (at, word) in state.desc.iter().enumerate() {
        if pick(at) {
            bytes.extend(word.to_le_bytes());
        }
    }
    put(ctx, api, out.get(), &bytes)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn blend_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn blend_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn depth_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn raster_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn raster_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
    describe(ctx, "ID3D11RasterizerState1::GetDesc1", Class::Raster, args, |at| at < 11)
}

/// ID3D11RasterizerState2::GetDesc2。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明と保守的な塗り方の 12 語を書く @test(sake::guests d3d11later::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn raster_desc2(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11RasterizerState2::GetDesc2";
    let id = ctx.dll().id(API, this.0)?;
    let state = ctx.dll().state_of(id, Class::Raster).ok_or(unsupported(API, D3d11Case::NotState))?;
    let mut words = [0_u32; 12];
    for (word, held) in words.iter_mut().zip(&state.desc) {
        *word = *held;
    }
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(S_OK))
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn sampler_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
    describe(ctx, "ID3D11SamplerState::GetDesc", Class::Sampler, args, |_| true)
}
