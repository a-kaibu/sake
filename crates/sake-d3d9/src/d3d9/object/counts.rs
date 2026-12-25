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
//! ブロックの覚える資源は、参照の数に現れない留め ([`pin`]) で残る。参照も留めも無くなると消える。数え方と消す順は
//! [`sake_d3d9_core::common::lives`] が決め、ここは表を渡して、消えたものをゲストに返す。

use sake::win::args::ComObject;
use kome::Resource;

use super::super::D3d9;
use super::super::image::Image;
use super::{Kind, Private, Surface};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_d3d9_core::common::lives::{self, Cleanup, Counts, Freed, Link, Objects, Refused, Remains};
use sake_d3d9_core::d3d9::state::objects_in;

impl Objects for D3d9 {
    type Memory = Va;

    fn life(&self, this: u32) -> Option<(Counts, Link)> {
        let object = self.objects.get(&this)?;
        Some((Counts { refs: object.refs, pins: object.pins }, object.kind.link()))
    }

    fn count(&mut self, this: u32, counts: Counts) {
        if let Some(object) = self.objects.get_mut(&this) {
            Counts { refs: object.refs, pins: object.pins } = counts;
        }
    }

    fn take(&mut self, this: u32) -> Result<Remains<Va>, Refused> {
        let object = self.objects.remove(&this).ok_or(Refused::Broken("消す Direct3D 9 のオブジェクトが無い"))?;
        let referenced = object.private.into_values().filter_map(Private::object).collect();
        let mut remains = Remains { pinned: Vec::new(), parts: Vec::new(), memory: None, referenced };
        match object.kind {
            Kind::Factory | Kind::Validator(_) | Kind::Surface(Surface::Level { .. }) | Kind::Declaration(_) | Kind::Shader(_) => {}
            Kind::Device(device) => remains.pinned = device.pinned(),
            Kind::StateBlock(block) => remains.pinned = objects_in(&block.values),
            Kind::Query(query) => forget_query(self, query.device, this)?,
            Kind::SwapChain(chain) => {
                remains.pinned = chain.backs.all();
                for back in &remains.pinned {
                    leave_chain(self, *back)?;
                }
            }
            Kind::Surface(Surface::Back { image, .. } | Surface::Own { image, .. }) => remains.memory = returned(image.memory(), Image::drawn_on(&image))?,
            Kind::Texture(texture) => {
                remains.memory = returned(texture.memory, texture.drawn_on())?;
                remains.parts = texture.surfaces();
            }
            Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => remains.memory = Some(buffer.base),
        }
        Ok(remains)
    }
}

/// 消える面の中身の領域 `memory`。DC を貸したまま (`lent`) なら消せない。
const fn returned(memory: Option<Va>, lent: bool) -> Result<Option<Va>, Refused> {
    if lent { Err(Refused::Lent) } else { Ok(memory) }
}

/// 装置 `device` の、画素を数えているクエリから、消える `query` を外す。
#[flux_rs::spec(fn(&mut D3d9, u32, u32) -> Result<(), Refused>)]
fn forget_query(d3d: &mut D3d9, device: u32, query: u32) -> Result<(), Refused> {
    match d3d.objects.get_mut(&device).map(|object| &mut object.kind) {
        Some(Kind::Device(device)) => {
            device.counting.remove(&query);
            Ok(())
        }
        _ => Err(Refused::Broken("クエリの装置が無い")),
    }
}

/// 裏の面 `back` から、消えるスワップチェーンの番地を外す。据えたままの面は残る。
#[flux_rs::spec(fn(&mut D3d9, u32) -> Result<(), Refused>)]
fn leave_chain(d3d: &mut D3d9, back: u32) -> Result<(), Refused> {
    match d3d.objects.get_mut(&back).map(|object| &mut object.kind) {
        Some(Kind::Surface(Surface::Back { chain, .. })) => {
            *chain = None;
            Ok(())
        }
        _ => Err(Refused::Broken("スワップチェーンの裏の面が面でない")),
    }
}

/// 数えられない訳 `refused` を、`api` の止まり方にする。
///
/// # 契約
/// - 後: 訳ごとの止まり方 @test(sake::guests d3d9init::the_default_host_matches_windows)
fn stopped(api: &'static str, refused: Refused) -> End {
    match refused {
        Refused::Missing => unsupported(api, D3d9Case::NotDirect3dObject),
        Refused::Full => End::Limit(Resource::Objects),
        Refused::NotPinned => state("留めていない Direct3D 9 のオブジェクト"),
        Refused::Lent => unsupported(api, D3d9Case::DcOutlivesSurface),
        Refused::Broken(why) => state(why),
    }
}

/// 消えたオブジェクトの領域と区画を、順にゲストへ返す。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, Cleanup<Va>) -> Result<(), End>)]
fn clean(ctx: &mut Ctx<'_, '_, D3d9>, cleanup: Cleanup<Va>) -> Result<(), End> {
    for freed in cleanup.into_order() {
        match freed {
            Freed::Memory(base) => ctx.free_surface_memory(base)?,
            Freed::Object(addr) => ctx.free_com_object(addr)?,
        }
    }
    Ok(())
}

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
pub(in crate::d3d9) fn retain(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<u32, End> {
    lives::retain(d3d, this).map_err(|refused| stopped(api, refused))
}

/// 在るオブジェクト `object` の参照を増やして `out` に書く。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<Reply, End>)]
pub(in crate::d3d9) fn give(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, object: u32, out: u32) -> Result<Reply, End> {
    retain(ctx.dll_mut(), api, object)?;
    crate::d3d9::image::put_words(ctx, api, out, &[object])?;
    Ok(Reply::Return(crate::d3d9::D3D_OK))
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
pub(in crate::d3d9) fn drop_reference(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<u32, End> {
    let (left, cleanup) = lives::release(ctx.dll_mut(), this).map_err(|refused| stopped(api, refused))?;
    clean(ctx, cleanup)?;
    Ok(left)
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
pub(in crate::d3d9) fn pin(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<(), End> {
    lives::pin(d3d, this).map_err(|refused| stopped(api, refused))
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
pub(in crate::d3d9) fn unpin(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<(), End> {
    let cleanup = lives::unpin(ctx.dll_mut(), this).map_err(|refused| stopped(api, refused))?;
    clean(ctx, cleanup)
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
pub(in crate::d3d9) fn release_private(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, given: Private) -> Result<(), End> {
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn add_ref(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(retain(ctx.dll_mut(), "IUnknown::AddRef", this.0)?))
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn release(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(drop_reference(ctx, "IUnknown::Release", this.0)?))
}
