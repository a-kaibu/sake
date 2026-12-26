//! Direct3D 10 の資源の面: ID3D10Device1 の作成の方法と、ID3D10Buffer・ID3D10Texture1D・2D・3D の方法。
//! 説明の確かめ方は [`sake_d3d11_core::ten`]。D3D10 の資源は D3D11 の資源そのもので、面だけが違う。

use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Index, ValueType};
use sake_d3d11_core::describe::Refused;
use sake_d3d11_core::faces::{Face, Iid};
use sake_d3d11_core::resource::{Resource, Shape};
use sake_d3d11_core::view::{Role, ten_desc};
use sake_d3d11_core::ten::{self, Profile};
use sake::end::End;
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use super::cases::D3d11Case;
use super::create::{failed, finish, words};
use super::view::build;
use super::map::located;
use crate::dxgi::object::{Kind, face, put, put_words};
use crate::dxgi::{Dxgi, E_INVALIDARG};

/// `this` の装置の D3D10 の段階。
///
/// # 契約
/// - 拒む: 装置でないか、9 の段 (測っていない) なら `End`
/// - 後: 10.0 か 10.1 @test(sake::guests d3d10lim::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn profile(ctx: &Ctx<'_, '_, Dxgi>, api: &'static str, this: u32) -> Result<Profile, End> {
    let device = ctx.dll().device(api, this)?.1;
    Profile::of(device.level()).ok_or(unsupported(api, D3d11Case::FeatureLevel))
}

/// D3D10 の資源を作る: 説明を読んで `check` で確かめ、面 `seen` を書く。
///
/// # 契約
/// - 拒む: 装置でない、測っていない段・組、読み書きできない番地なら `End`
/// - 後: [`finish`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn created<const N: usize>(
    ctx: &mut Ctx<'_, '_, Dxgi>,
    api: &'static str,
    (this, desc, data, out): (ComObject, Va, Va, Va),
    check: fn([u32; N], Profile) -> Result<Resource<()>, Refused>,
    seen: Face,
) -> Result<Reply, End> {
    let profile = profile(ctx, api, this.0)?;
    let checked = words(ctx, api, desc.get())?.ok_or(Refused::Bad).and_then(|words| check(words, profile));
    finish(ctx, api, this.0, checked, (data, out, seen))
}

/// ID3D10Device1::CreateBuffer。
///
/// # 契約
/// - 拒む: [`created`] の拒むもの
/// - 後: 受ける説明なら ID3D10Buffer の面で S_OK @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_buffer10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    fn check(words: [u32; 5], _: Profile) -> Result<Resource<()>, Refused> {
        ten::buffer(words)
    }
    created(ctx, "ID3D10Device1::CreateBuffer", args, check, Face::D3d10Buffer)
}

/// ID3D10Device1::CreateTexture1D。
///
/// # 契約
/// - 拒む: [`created`] の拒むもの
/// - 後: 受ける説明なら ID3D10Texture1D の面で S_OK @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture1d10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    created(ctx, "ID3D10Device1::CreateTexture1D", args, ten::linear, Face::D3d10Line)
}

/// ID3D10Device1::CreateTexture2D。
///
/// # 契約
/// - 拒む: [`created`] の拒むもの
/// - 後: 受ける説明なら ID3D10Texture2D の面で S_OK @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture2d10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    created(ctx, "ID3D10Device1::CreateTexture2D", args, ten::plane, Face::D3d10Plane)
}

/// ID3D10Device1::CreateTexture3D。
///
/// # 契約
/// - 拒む: [`created`] の拒むもの
/// - 後: 受ける説明なら ID3D10Texture3D の面で S_OK @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture3d10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    created(ctx, "ID3D10Device1::CreateTexture3D", args, ten::volume, Face::D3d10Volume)
}

/// D3D10 の資源の GetDevice。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: D3D10 の装置が作った資源なら ID3D10Device の面で参照を一つ増やし、D3D11 の装置の資源なら NULL @test(sake::guests d3d10res::the_default_host_matches_windows) @test(sake::guests d3d10lim::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_device10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10DeviceChild::GetDevice";
    let id = ctx.dll().id(API, this.0)?;
    let device = ctx.dll().device_of(id)?;
    let ten = matches!(&ctx.dll().object(device)?.kind, Kind::Device(device) if device.is_ten());
    let addr = if ten {
        ctx.dll_mut().retain(device)?;
        face(ctx, device, Face::Device10)?
    } else {
        0
    };
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// D3D10 の資源の GetDesc。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先なら `End`
/// - 後: [`ten::described`] の語を書く @test(sake::guests d3d10res::the_default_host_matches_windows) @test(sake::guests d3d10lim::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn resource_desc10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Resource::GetDesc";
    let words = ten::described(ctx.dll().resource(API, this.0)?.1);
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(0))
}

/// 資源 `this` の番 `sub` を写し、`out` へ、写せれば番地と歩幅の先頭 `count` 語を、写せなければ 0 を `count` 語書く。
///
/// # 契約
/// - 拒む: 資源でないか、DO_NOT_WAIT を付けた STAGING の写し、書けない出力先なら `End`
/// - 後: 写せれば S_OK、写せなければ E_INVALIDARG @test(sake::guests d3d10res::the_default_host_matches_windows) @test(sake::guests d3d10lim::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn mapped(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: u32, (sub, kind, flags): (u32, u32, u32), out: Va) -> Result<Reply, End> {
    let found = ctx.dll().resource(api, this)?.1;
    let count = match found.shape {
        Shape::Buffer | Shape::Line => 1,
        Shape::Plane => 2,
        Shape::Volume => 3,
    };
    let words = located(api, found, (sub, kind, flags))?;
    put_words(ctx, api, out, words.absent_default(Absent::Declined).into_iter().take(count))?;
    Ok(Reply::Return(if words.is_some() { S_OK } else { E_INVALIDARG }))
}

/// ID3D10Buffer::Map。
///
/// # 契約
/// - 拒む: [`mapped`] の拒むもの
/// - 後: [`mapped`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map_buffer10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, kind, flags, out): (ComObject, ValueType, Flags, Va)) -> Result<Reply, End> {
    mapped(ctx, "ID3D10Buffer::Map", this.0, (0, kind.0, flags.0), out)
}

/// ID3D10Texture1D::Map。
///
/// # 契約
/// - 拒む: [`mapped`] の拒むもの
/// - 後: [`mapped`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map_line10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    mapped(ctx, "ID3D10Texture1D::Map", this.0, (sub.0, kind.0, flags.0), out)
}

/// ID3D10Texture2D::Map。
///
/// # 契約
/// - 拒む: [`mapped`] の拒むもの
/// - 後: [`mapped`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map_plane10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    mapped(ctx, "ID3D10Texture2D::Map", this.0, (sub.0, kind.0, flags.0), out)
}

/// ID3D10Texture3D::Map。
///
/// # 契約
/// - 拒む: [`mapped`] の拒むもの
/// - 後: [`mapped`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map_volume10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    mapped(ctx, "ID3D10Texture3D::Map", this.0, (sub.0, kind.0, flags.0), out)
}

/// ID3D10Buffer::Unmap — 写していない資源でも何も起こさない。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 何も変えない @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn unmap_buffer10(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().resource("ID3D10Buffer::Unmap", this.0)?;
    Ok(Reply::Return(0))
}

/// ID3D10Texture1D・2D・3D の Unmap — 写していない資源でも何も起こさない。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 何も変えない @test(sake::guests d3d10res::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unmap_texture10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _sub): (ComObject, Index)) -> Result<Reply, End> {
    ctx.dll().resource("ID3D10Texture::Unmap", this.0)?;
    Ok(Reply::Return(0))
}

/// D3D10 の装置の見え方を作る。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら D3D10 の面の参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn viewed(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, role: Role, (this, resource, desc, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this.0)?.0;
    if resource.0 == 0 {
        return failed(ctx, api, out.get(), Refused::Bad);
    }
    let profile = profile(ctx, api, this.0)?;
    // シェーダの見え方の説明は 6 語、他は 5 語。
    let words = match role {
        Role::Shader => words::<6>(ctx, api, desc.get())?,
        Role::Target | Role::Depth | Role::Unordered => words::<5>(ctx, api, desc.get())?.map(|[a, b, c, d, e]| [a, b, c, d, e, 0]),
    };
    let asked = match words.map(|words| ten_desc(role, words, profile)).transpose() {
        Ok(asked) => asked,
        Err(refused) => return failed(ctx, api, out.get(), refused),
    };
    build(ctx, api, device, (role, resource, asked, 0, out, true))
}

/// ID3D10Device1::CreateShaderResourceView。
///
/// # 契約
/// - 拒む: [`viewed`] の拒むもの
/// - 後: [`viewed`] の答え @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_shader_resource_view10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    viewed(ctx, "ID3D10Device1::CreateShaderResourceView", Role::Shader, args)
}

/// ID3D10Device1::CreateShaderResourceView1。
///
/// # 契約
/// - 拒む: [`viewed`] の拒むもの
/// - 後: [`viewed`] の答え @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_shader_resource_view101(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    viewed(ctx, "ID3D10Device1::CreateShaderResourceView1", Role::Shader, args)
}

/// ID3D10Device1::CreateRenderTargetView。
///
/// # 契約
/// - 拒む: [`viewed`] の拒むもの
/// - 後: [`viewed`] の答え @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_render_target_view10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    viewed(ctx, "ID3D10Device1::CreateRenderTargetView", Role::Target, args)
}

/// ID3D10Device1::CreateDepthStencilView。
///
/// # 契約
/// - 拒む: [`viewed`] の拒むもの
/// - 後: [`viewed`] の答え @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_depth_stencil_view10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    viewed(ctx, "ID3D10Device1::CreateDepthStencilView", Role::Depth, args)
}

/// D3D10 の見え方の GetResource。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: 見る資源の D3D10 の面を書き、参照を一つ増やす @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn view_resource10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10View::GetResource";
    let id = ctx.dll().id(API, this.0)?;
    let resource = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.resource;
    let seen = ctx.dll().shape(resource)?.answer(Iid::Resource10).ok_or(state("D3D10 の面の無い資源の見え方"))?;
    ctx.dll_mut().retain(resource)?;
    let addr = face(ctx, resource, seen)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// D3D10 の見え方の GetDesc と GetDesc1。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: 次元の使う語だけを書く。深さの説明に旗は無い @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn view_desc10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10View::GetDesc";
    let id = ctx.dll().id(API, this.0)?;
    let words = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.described_ten().ok_or(state("見え方の次元"))?;
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(0))
}
