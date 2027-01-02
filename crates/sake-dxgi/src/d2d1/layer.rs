//! レイヤー (ID2D1Layer) の作り方と、重ねる・外す方法 (guest/d2dlayer.golden)。

use crate::d2d1::D2d1;
use sake::end::End;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_d2d1_core::layer as calls;
use sake_d2d1_core::lists::{Lists as _, State, recording, settled};
use sake_vector::image::Image;
use sake_vector::queue::Queue;
use super::object::{Object, Thing, release, stranger, thing};
use super::target::{change, target};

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
        Thing::Bitmap(_) | Thing::Target(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => {
            queue.close_layers(&mut super::bitmap::change(ctx, api, bitmap)?.image);
        }
    }
    change(ctx, api, this)?.queue = queue;
    Ok(())
}

/// 描画先 `this` の使ったレイヤーの大きさを直し、`kept` でなければ持つ参照を返す。今の描く先の開いた記録の参照は持ち続ける。
///
/// # 契約
/// - 拒む: 描画先かレイヤーのポインタでなければ `End`
/// - 後: レイヤーの大きさは [`calls::grown`]。`kept` でなければ、参照は積むたびに足した二つと記録の参照を返し、描画先は描いている開いた記録の他は何も持たない @test(sake::guests d2dlayer::the_default_host_matches_windows)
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
    let named = recording(target(ctx.dll(), api, this)?);
    let open = named.filter(|list| ctx.dll_mut().list(*list).is_some_and(|list| list.state == State::Open));
    let (held, released) = settled(core::mem::take(&mut change(ctx, api, this)?.held), open);
    change(ctx, api, this)?.held = held;
    for at in released {
        release(ctx, (ComObject(at),))?;
    }
    Ok(())
}
