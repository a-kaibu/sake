//! ID2D1DeviceContext::SetTarget。

use crate::held::Backing;
use sake_vector::form::BGRA;
use sake_vector::image::Area;
use sake_winapi::args::ComObject;
use sake_winapi::step::Operation;

use super::*;
use crate::canvases::Place;
use crate::surface::TARGET;

/// D2DERR_INVALID_TARGET。
pub(super) const INVALID_TARGET: u32 = 0x8899_0024;

/// ID2D1DeviceContext::SetTarget。
pub struct SetTarget;

impl Operation for SetTarget {
    type Args = (ComObject, ComObject);
    type State<'a> = Surfacing<'a>;
    type Ask = Wanting;
    type Next = Surfaced;

    /// # 契約
    /// - 拒む: 装置の文脈でないか、切り抜きを積んでいるか残しているか、NULL でも同じ装置の面のビットマップ (描く先にするなら BGRA) でもない描く先
    /// - 後: 切り抜きを積んだまま今の描く先を選び直すのは何も変えない @test(sake::guests d2dclipswap::the_default_host_matches_windows)。TARGET の選択肢の無いビットマップは描く先を変えずに D2DERR_INVALID_TARGET を覚える。他は溜めた命令を画素にする頼み @test(sake_d2d1_core::surfaces::tests::a_context_takes_a_new_target) @test(sake::guests d2dswitch::the_default_host_matches_windows)
    fn start(mut surfacing: Surfacing<'_>, (this, image): Self::Args) -> Stepped {
        let held = target(&mut surfacing, this.0)?;
        // 今の描く先を選び直すのは、切り抜きを積んだままでも何も変えない。
        if held.place == Place::Bound(image.0) && !held.queue.layered() && held.scene.depth() != 0 {
            return done(0);
        }
        let whole = Area::whole(held.pixels.into());
        if !matches!(held.place, Place::Context | Place::Bound(_) | Place::Recording(_)) || held.scene.depth() != 0 || held.queue.room(whole) != whole {
            return Err(refused(D2d1Case::UnmeasuredTarget));
        }
        if image.0 != 0 && surfacing.objects.list(image.0).is_some() {
            if surfacing.objects.maker(image.0) != surfacing.objects.maker(this.0) {
                return Err(refused(D2d1Case::UnmeasuredTarget));
            }
        } else if image.0 != 0 {
            let owner = surfacing.objects.maker(this.0);
            let device = surfacing.objects.maker(image.0);
            let made = surfacing.objects.bitmap_at(image.0).and_then(Backing::surface);
            let Some(made) = made.filter(|_| device == owner) else { return Err(refused(D2d1Case::UnmeasuredTarget)) };
            if made.options & TARGET == 0 {
                target(&mut surfacing, this.0)?.record(INVALID_TARGET);
                return done(0);
            }
            if made.format.code != BGRA {
                return Err(refused(D2d1Case::UnpaintedFormat));
            }
        }
        Ok(Step::Ask(Wanting::Settle(this.0), Surfaced::Settled { this: this.0, image: image.0 }))
    }

    /// # 契約
    /// - 後: 大きさと形式は描く先の物で、点の数は変わらない。文脈は描く先の参照を一つ持ち、元の描く先を返す。開いた記録を描く先にすると、
    ///   今の描く先の参照の他に、次の Flush か EndDraw まで持つ参照を一つ増やす @test(sake_d2d1_core::surfaces::tests::a_context_takes_a_new_target) @test(sake::guests d2dlist::the_default_host_matches_windows) @test(sake::guests d2dswitch::the_default_host_matches_windows)
    fn resume(mut surfacing: Surfacing<'_>, next: Surfaced, _: Replied) -> Stepped {
        match next {
            Surfaced::Settled { this, image } if image != 0 && retained(&mut surfacing, image) => Ok(Step::Ask(Wanting::Retain(image), Surfaced::Retained { this, image })),
            Surfaced::Settled { this, image } | Surfaced::Retained { this, image } => swap(&mut surfacing, this, image),
            Surfaced::Released => done(0),
            Surfaced::Sharing { .. } | Surfaced::Finding { .. } | Surfaced::Owning { .. } | Surfaced::Writing { .. } | Surfaced::Sourcing { .. } | Surfaced::Opening { .. } => Err(refused(D2d1Case::NotObject)),
        }
    }
}

/// 描く先にする `image` の参照を持つか。記録は、開いていて参照を持っていないときだけ持つ。
fn retained(surfacing: &mut Surfacing<'_>, image: u32) -> bool {
    match surfacing.objects.list(image) {
        Some(list) => {
            let keep = list.state == State::Open && !list.pinned;
            list.pinned |= keep;
            keep
        }
        None => true,
    }
}

/// 描画先 `this` の描く先を `image` (0 は無し) にし、元の描く先を返す。
fn swap(surfacing: &mut Surfacing<'_>, this: u32, image: u32) -> Stepped {
    let empty = Format { code: 0, alpha: 0 };
    let listed = surfacing.objects.list(image).is_some();
    let made = surfacing.objects.bitmap_at(image).and_then(Backing::surface);
    let (place, pixels, format) = match made {
        Some(made) => (Place::Bound(image), made.pixels, made.format),
        None if listed => (Place::Recording(image), [0, 0], empty),
        None => (Place::Context, [0, 0], empty),
    };
    let open = surfacing.objects.list(image).is_some_and(|list| list.state == State::Open);
    let held = target(surfacing, this)?;
    let batched = open && !held.held.contains(&image);
    if batched {
        held.held.push(image);
    }
    let old = core::mem::replace(&mut held.place, place);
    (held.pixels, held.format) = (pixels, format);
    if batched {
        surfacing.objects.add_ref(image)?;
    }
    let released = match old {
        Place::Bound(old) => Some(old),
        Place::Recording(old) if old != image && surfacing.objects.list(old).is_some_and(|list| core::mem::take(&mut list.pinned)) => Some(old),
        Place::Window { .. } | Place::Bitmap(_) | Place::Context | Place::Recording(_) | Place::Wic { .. } | Place::Dc { .. } => None,
    };
    match released {
        Some(old) => Ok(Step::Ask(Wanting::Release(old), Surfaced::Released)),
        None => done(0),
    }
}
