//! レイヤー (ID2D1Layer) の作り方と、重ねる・外す方法 (guest/d2dlayer.golden)。

use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_d2d1_core::layer::{self as calls, Parameters};
use sake_num::{Absent, OrAbsent as _};
use sake_vector::image::Image;
use sake_vector::layer::Layer;
use sake_vector::paint::Canvas;
use sake_vector::queue::{Queue, Step};
use sake_vector::real::Real;
use sake_vector::scene::UNNAMED;
use super::factory::E_INVALIDARG;
use super::factory::reals;
use super::draw::{drawable_shape, ready};
use super::object::{Object, Thing, release, stranger, thing};
use super::state::structure;
use super::target::{change, keep, optional, target};

/// ID2D1RenderTarget::CreateLayer。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の出力先なら `End`
/// - 後: 大きさ (NULL なら 0 と 0) を持つレイヤーを作って S_OK @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_layer(ctx: &mut Ctx<'_, '_, D2d1>, (this, size, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateLayer";
    target(ctx.dll(), API, this.0)?;
    let size = match optional::<2>(ctx, size)? {
        Ok(size) => reals(size.absent(Absent::Omitted, [0; 2])),
        Err(raised) => return Ok(raised),
    };
    keep(ctx, API, this.0, Thing::Layer(size), out)
}

/// ID2D1Layer::GetSize。
///
/// # 契約
/// - 拒む: レイヤーのポインタでないか、NULL の番地なら `End`
/// - 後: 大きさを書いて、書いた番地 @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Layer::GetSize";
    let size = held(ctx.dll(), API, this.0)?;
    structure(ctx, API, out, &size.map(Real::bits))
}

/// レイヤー `this` の大きさ。
fn held(dll: &D2d1, api: &'static str, this: u32) -> Result<[Real; 2], End> {
    match thing(dll, api, this)?.1 {
        Thing::Layer(size) => Ok(*size),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) => Err(super::object::stranger(api)),
    }
}

/// ID2D1RenderTarget::PushLayer と ID2D1DeviceContext::PushLayer (D2D1_LAYER_PARAMETERS1 は同じ並び)。
///
/// # 契約
/// - 拒む: 描画先かレイヤーかブラシか図形のポインタでないか、NULL の引数か、測っていない使い方なら `End`
/// - 後: レイヤーを積む。同じレイヤーをもう積んでいれば D2DERR_LAYER_ALREADY_IN_USE を覚えて、溜めた命令を捨てる @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn push_layer(ctx: &mut Ctx<'_, '_, D2d1>, (this, parameters, layer): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    let layer = layer.0;
    const API: &str = "ID2D1RenderTarget::PushLayer";
    if layer != 0 {
        held(ctx.dll(), API, layer)?;
    }
    let words = match ctx.read_or_raise::<[u32; calls::WORDS]>(parameters)? {
        Ok(words) => Parameters::read(words),
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, API, this.0, (layer != 0).then_some(layer))? || (words.brush != 0 && !ready(ctx, API, this.0, Some(words.brush))?) {
        return Ok(Reply::Return(0));
    }
    if !words.known() {
        let held = change(ctx, API, this.0)?;
        held.scene.record(E_INVALIDARG, held.state.tags);
        return Ok(Reply::Return(0));
    }
    let brush = match words.brush {
        0 => None,
        brush => Some(match thing(ctx.dll(), API, brush)?.1 {
            Thing::Solid(solid) => [solid.color[3], solid.look.opacity],
            Thing::Target(_) | Thing::Bitmap(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) => return Err(unsupported(API, D2d1Case::UnmeasuredLayer)),
        }),
    };
    let mask = match words.mask {
        0 => None,
        geometry => match drawable_shape(ctx, API, (this.0, geometry))? {
            Some(figure) => Some(figure),
            None => return Ok(Reply::Return(0)),
        },
    };
    let bounds = words.content().map_err(|_| unsupported(API, D2d1Case::UnmeasuredLayer))?;
    let canvas = Canvas { smooth: words.antialias == 0, ..target(ctx.dll(), API, this.0)?.canvas() };
    let made: Layer = canvas.layer(bounds, mask.as_ref().map(|figure| (figure, words.place)), calls::opacity(words.opacity, brush)).map_err(|case| unsupported(API, D2d1Case::from(case)))?;
    let held = change(ctx, API, this.0)?;
    let name = if layer == 0 { UNNAMED } else { layer };
    let area = made.extent;
    if held.scene.push_layer(name, held.state.tags) {
        held.queue.add(Step::PushLayer(Box::new(made)));
    } else {
        held.queue.abandon();
    }
    // 二度積みで断る呼び出しも、参照は増える。
    if layer != 0 {
        ctx.dll_mut().objects.add_ref(layer, stranger(API))?;
        ctx.dll_mut().objects.add_ref(layer, stranger(API))?;
        let target = change(ctx, API, this.0)?;
        target.held.extend([layer; 2]);
        target.layers.push((layer, area));
    }
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::PopLayer。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 一番内側のレイヤーを外して重ねる。違う物か無ければ誤りを覚える @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn pop_layer(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::PopLayer";
    if ready(ctx, API, this.0, None)? {
        let held = change(ctx, API, this.0)?;
        if held.scene.pop_layer(held.state.tags) {
            held.queue.add(Step::PopLayer);
        }
    }
    Ok(Reply::Return(0))
}

/// 描き終えた描画先 `this` に残ったレイヤーを、重ねずに捨てる。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 描く先の画素の透けの扱いが積む前のまま、レイヤーが無い @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<(), End>)]
pub(super) fn close(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<(), End> {
    let Some(bitmap) = target(ctx.dll(), api, this)?.place.bitmap() else { return Ok(()) };
    let mut queue = core::mem::replace(&mut change(ctx, api, this)?.queue, Queue::new());
    match thing(ctx.dll(), api, bitmap)?.1 {
        // 面のビットマップの画素は、面の命令を走らせるときの写しにしか透けの扱いを持たない。
        Thing::Shared(_) => queue.close_layers(&mut Image::empty()),
        Thing::Bitmap(_) | Thing::Target(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Layer(_) => {
            queue.close_layers(&mut super::bitmap::change(ctx, api, bitmap)?.image);
        }
    }
    change(ctx, api, this)?.queue = queue;
    Ok(())
}

/// 描画先 `this` の使ったレイヤーの大きさを直し、`kept` でなければ持つ参照を返す。
///
/// # 契約
/// - 拒む: 描画先かレイヤーのポインタでなければ `End`
/// - 後: レイヤーの大きさは [`calls::grown`]。`kept` でなければ、参照は積むたびに足した二つを返し、描画先は何も持たない @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, bool) -> Result<(), End>)]
pub(super) fn give_back(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, kept: bool) -> Result<(), End> {
    let used = core::mem::take(&mut change(ctx, api, this)?.layers);
    for &(layer, area) in &used {
        match ctx.dll_mut().objects.kind_mut(layer) {
            Some(Object::Owned(_, Thing::Layer(size))) => *size = calls::grown(*size, area),
            _ => return Err(stranger(api)),
        }
    }
    if kept {
        change(ctx, api, this)?.layers = used;
        return Ok(());
    }
    for layer in core::mem::take(&mut change(ctx, api, this)?.held) {
        release(ctx, (ComObject(layer),))?;
    }
    Ok(())
}
