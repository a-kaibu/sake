//! Direct3D 9 のオブジェクトの参照の数と、要らなくなったオブジェクトを消すこと。
//!
//! 実機 (guest/d3d9init.golden) の参照の数え方:
//! - 装置は作った IDirect3D9 の参照を一つ、資源・頂点の宣言・状態のブロックは装置の参照を一つずつ持つ。
//! - 裏の面と自動の深度の面は装置が持ち、見せる参照は 0 から始まる。0 から 1 になると装置の参照を一つ取り、0 に戻ると返す。
//! - テクスチャの段の面の参照は、テクスチャの参照そのもの。
//! - 装置に据えたテクスチャと頂点バッファと描く先は、参照が 0 になると装置の参照を返すが、外すまで残る (guest/d3d9state.golden・
//!   guest/d3d9view.golden)。状態のブロックの覚える資源も同じ (guest/d3d9block.golden)。
//!
//! どのオブジェクトも、見せる参照が 0 でない間だけ持ち主の参照を一つ持つ ([`retain`] と [`drop_reference`])。装置の持つ面・据えた資源・
//! ブロックの覚える資源は、参照の数に現れない留め ([`pin`]) で残る。参照も留めも無くなると消える。

use kome::Resource;

use super::super::D3d9;
use super::super::state::release_values;
use super::{Kind, Lowered, Private, Surface};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::state;

/// `this` の参照を一つ増やし、増やした後の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 段の面ならテクスチャの、他はそのオブジェクトの参照が一つ増えた数。0 から 1 になれば持ち主の参照も増える @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 持ち主の参照を増やした後で面の参照があふれる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<u32, End>)]
pub(in crate::win::d3d9) fn retain(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<u32, End> {
    let object = d3d.object(api, this)?;
    if let Kind::Surface(Surface::Level { texture, .. }) = &object.kind {
        let texture = *texture;
        return retain(d3d, api, texture);
    }
    if let (0, Some(owner)) = (object.refs, object.kind.owner()) {
        raise(d3d, api, owner)?;
    }
    raise(d3d, api, this)
}

/// 在るオブジェクト `object` の参照を増やして `out` に書く。
///
/// # 契約
/// - 拒む: オブジェクトでないか、書けない出力先なら `End`
/// - 後: `out` は `object` で、参照が一つ増えて D3D_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<Reply, End>)]
pub(in crate::win::d3d9) fn give(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, object: u32, out: u32) -> Result<Reply, End> {
    retain(ctx.dll_mut(), api, object)?;
    crate::win::d3d9::image::put_words(ctx, api, out, &[object])?;
    Ok(Reply::Return(crate::win::d3d9::D3D_OK))
}

/// オブジェクト `this` の数だけを一つ増やす。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。あふれれば `Limit(Objects)`
/// - 後: 増やした後の数
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<u32, End>)]
fn raise(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<u32, End> {
    d3d.object_mut(api, this)?.raise().ok_or(End::Limit(Resource::Objects))
}

/// `this` の参照を一つ手放し、手放した後の数を返す。0 になれば持ち主の参照を返し、留めが無ければオブジェクトを消す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでないか、DC を取ったままの面が消えるなら `End`
/// - 後: 段の面ならテクスチャの、他はそのオブジェクトの参照が一つ減った数。0 になれば持ち主の参照を返し、留めてあれば残し、他は中身と区画を返す @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
/// - 順序: オブジェクトを消してから持ち主の参照を返す
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<u32, End>)]
pub(in crate::win::d3d9) fn drop_reference(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<u32, End> {
    let object = ctx.dll_mut().object_mut(api, this)?;
    let owner = object.kind.owner();
    let gone = match object.lower() {
        Lowered::Left(refs) => return Ok(refs),
        Lowered::Shared { texture } => return drop_reference(ctx, api, texture),
        Lowered::Hidden => false,
        Lowered::Gone => true,
    };
    if gone {
        destroy(ctx, api, this)?;
    }
    if let Some(owner) = owner {
        drop_reference(ctx, api, owner)?;
    }
    Ok(0)
}

/// オブジェクト `this` を参照の数に現れずに留める。テクスチャの段の面はテクスチャを留める。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。あふれれば `Limit(Objects)`
/// - 後: 留めが一つ増えた @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<(), End>)]
pub(in crate::win::d3d9) fn pin(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<(), End> {
    let kept = d3d.keeper(this);
    let object = d3d.object_mut(api, kept)?;
    object.pins = object.pins.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    Ok(())
}

/// オブジェクト `this` の留めを一つ外し、参照も留めも無くなれば消す。
///
/// # 契約
/// - 前: `this` は [`pin`] で留めたオブジェクト @caller
/// - 拒む: 留めが無いか、消せなければ `End`
/// - 後: 留めが一つ減り、参照も留めも無ければ中身と区画が無い @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(), End>)]
pub(in crate::win::d3d9) fn unpin(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<(), End> {
    let kept = ctx.dll().keeper(this);
    let object = ctx.dll_mut().object_mut(api, kept)?;
    object.pins = object.pins.checked_sub(1).ok_or(state("留めていない Direct3D 9 のオブジェクト"))?;
    if (object.refs, object.pins) == (0, 0) { destroy(ctx, api, kept) } else { Ok(()) }
}

/// 裏の面 `back` から、消えるスワップチェーンの番地を外す。
///
/// # 契約
/// - 拒む: 面でなければ `api` の `End`
/// - 後: 裏の面はスワップチェーンを指さない (据えたままの面は残る) @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<(), End>)]
fn leave_chain(d3d: &mut D3d9, api: &'static str, back: u32) -> Result<(), End> {
    match d3d.kind_mut(api, back)? {
        Kind::Surface(Surface::Back { chain, .. }) => {
            *chain = None;
            Ok(())
        }
        Kind::Factory | Kind::Device(_) | Kind::Surface(Surface::Level { .. } | Surface::Own { .. }) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) => Err(state("スワップチェーンの裏の面が面でない")),
    }
}

/// 消えるスワップチェーンの裏の面 `backs` を手放す。
///
/// # 契約
/// - 前: `backs` は消えるスワップチェーンの裏の面で、一つずつ留めてある @caller
/// - 拒む: 裏の面でないか、面を消せなければ `End`
/// - 後: どの面もスワップチェーンのものでなくなり、留めが一つ減る。据えてある面は残る @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の面を手放した後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, &[u32]) -> Result<(), End>)]
fn release_backs(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, backs: &[u32]) -> Result<(), End> {
    for back in backs {
        leave_chain(ctx.dll_mut(), api, *back)?;
        unpin(ctx, api, *back)?;
    }
    Ok(())
}

/// オブジェクト `this` を外し、中身の領域と区画を返す。
///
/// # 契約
/// - 前: `this` は参照も留めも無くなったオブジェクト @caller
/// - 拒む: オブジェクトが無いか、DC を取ったままの面か、領域か区画を返せなければ `End`
/// - 後: オブジェクトとテクスチャの段の面と、それらの中身が無い。装置と状態のブロックの留めと、持たせたオブジェクトの参照を返した
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(), End>)]
fn destroy(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<(), End> {
    let object = ctx.dll_mut().objects.remove(&this).ok_or(state("消す Direct3D 9 のオブジェクトが無い"))?;
    let (mut memory, mut held) = (None, false);
    match object.kind {
        Kind::Factory | Kind::Validator(_) | Kind::Surface(Surface::Level { .. }) | Kind::Declaration(_) | Kind::Shader(_) => {}
        Kind::Device(device) => {
            for kept in device.pinned() {
                unpin(ctx, api, kept)?;
            }
        }
        Kind::StateBlock(block) => release_values(ctx, api, block.values)?,
        Kind::Query(query) => {
            ctx.dll_mut().device_mut(api, query.device)?.counting.remove(&this);
        }
        Kind::SwapChain(chain) => release_backs(ctx, api, &chain.backs.all())?,
        Kind::Surface(Surface::Back { image, .. } | Surface::Own { image, .. }) => (memory, held) = (image.memory(), image.drawn_on()),
        Kind::Texture(texture) => {
            (memory, held) = (texture.memory, texture.drawn_on());
            for level in texture.surfaces() {
                destroy(ctx, api, level)?;
            }
        }
        Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => memory = Some(buffer.base),
    }
    if held {
        return Err(unsupported(api, D3d9Case::DcOutlivesSurface));
    }
    if let Some(base) = memory {
        ctx.free_surface_memory(base)?;
    }
    for given in object.private.into_values() {
        release_private(ctx, api, given)?;
    }
    ctx.free_com_object(this)
}

/// 持たせたデータ `given` を手放す。
///
/// # 契約
/// - 前: `given` はもうどのオブジェクトも持たない @caller
/// - 拒む: オブジェクトを消せなければ `End`
/// - 後: オブジェクトなら、その参照が一つ減った @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Private) -> Result<(), End>)]
pub(in crate::win::d3d9) fn release_private(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, given: Private) -> Result<(), End> {
    match given {
        Private::Bytes(_) => Ok(()),
        Private::Object(object) => drop_reference(ctx, api, object).map(|_| ()),
    }
}

/// どのインターフェイスでも同じ AddRef — 増やした後の参照の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を一つ増やした後の数 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置の参照を増やした後で面の参照があふれる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::d3d9) fn add_ref(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(retain(ctx.dll_mut(), "IUnknown::AddRef", this)?))
}

/// どのインターフェイスでも同じ Release — 手放した後の参照の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
/// - 後: 参照を一つ減らした後の数。0 ならオブジェクトは無い (装置の持つ面は残る) @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::d3d9) fn release(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(drop_reference(ctx, "IUnknown::Release", this)?))
}
