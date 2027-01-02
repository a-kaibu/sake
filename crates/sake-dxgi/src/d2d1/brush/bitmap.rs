//! ビットマップのブラシの生成と、ビットマップの付け替えと、塗る色。値を読み書きする方法は [`sake_d2d1_core::bbrush`]。

use sake_d2d1_core::release::{Rebinding, Swapping};
use sake::win::step::Guest;
use sake::win::ctx::Ctx;
use sake_d2d1_core::bbrush::{BitmapBrush, BitmapBrushes, Modes, Sampling, Scale, Sourced, State};
use sake_vector::paint::{Canvas, Placed, Source};
use sake_vector::picture::{Drawing, Extend};

use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::factory::E_INVALIDARG;
use crate::d2d1::object::{Object, Thing, owned};

/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;

impl BitmapBrushes for D2d1 {
    fn bitmap_brush_mut(&mut self, at: u32) -> Option<&mut BitmapBrush> {
        if let Some(Object::Owned(_, Thing::BitmapBrush(brush))) = self.objects.kind_mut(at) { Some(brush) } else { None }
    }
}

/// 値を読み書きする方法の借りる状態。
#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> State)]
pub(in crate::d2d1) fn bitmap_brushes<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> State<'a> {
    State { brushes: ctx.dll_mut() }
}

/// 元の範囲を読み書きする方法の借りる状態。
#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Sourced)]
pub(in crate::d2d1) fn sources<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Sourced<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Sourced { brushes: dll, guest: Guest::new(env, process) }
}

/// ブラシ `this` でビットマップのブラシとして描くと覚える誤り。`bound` は描く先のビットマップ。
///
/// # 契約
/// - 拒む: Direct2D の物のポインタでなければ `NotObject`
/// - 後: ビットマップの無いブラシは E_INVALIDARG、色の無い形式のビットマップは WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。他の物と描けるブラシは `None` @test(sake::guests d2dbbrush::the_default_host_matches_windows) @test(sake::guests d2dbbrushfill::the_default_host_matches_windows)
pub(in crate::d2d1) fn fault(dll: &D2d1, this: u32) -> Result<Option<u32>, D2d1Case> {
    let Thing::BitmapBrush(brush) = owned(dll, this)?.1 else { return Ok(None) };
    if brush.bitmap == 0 {
        return Ok(Some(E_INVALIDARG));
    }
    Ok(match owned(dll, brush.bitmap)?.1 {
        Thing::Bitmap(held) if dll.shelf.image(&held.image).is_some_and(|image| image.format().read_order().is_none()) => Some(UNSUPPORTED_FORMAT),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => None,
    })
}

/// ビットマップのブラシ `brush` で、`canvas` の `placed` を塗る色。
///
/// # 契約
/// - 拒む: 面のビットマップは `SurfacePixels`、知らない番号の塗り方か引き方と、逆の行列の無い変換は `UnmeasuredOptions`
/// - 後: ビットマップをブラシと描画先の変換で引く色 @test(sake::guests d2dbbrushfill::the_default_host_matches_windows)
pub(in crate::d2d1) fn ink(dll: &D2d1, brush: &BitmapBrush, (canvas, placed): (&Canvas, &Placed)) -> Result<Source, D2d1Case> {
    let unmeasured = || D2d1Case::UnmeasuredOptions;
    let held = crate::d2d1::bitmap::drawn_from(dll, brush.bitmap)?;
    let Modes { across, down, sampling } = brush.modes;
    let (Some(across), Some(down), true) = (Extend::of(across), Extend::of(down), brush.modes.acceptable(Sampling::Bitmap)) else { return Err(unmeasured()) };
    let Some(image) = brush.repeated(crate::d2d1::bitmap::pixels_of(dll, held)?, Scale(held.scale))? else { return Ok(Source::Solid([0; 4])) };
    let drawing = Drawing { image, scale: held.scale, opacity: brush.look.opacity, linear: sampling == 1, opaque: false, extend: [across, down] };
    let picture = drawing.brushed(canvas, placed, brush.look.matrix).map_err(D2d1Case::from)?;
    picture.map(Source::Picture).ok_or_else(unmeasured)
}

impl Rebinding for D2d1 {
    fn owner(&self, at: u32) -> Option<u32> {
        owned(self, at).ok().map(|(device, _)| device)
    }

    fn bitmap_owner(&self, at: u32) -> Option<u32> {
        match owned(self, at) {
            Ok((device, Thing::Bitmap(_) | Thing::Shared(_))) => Some(device),
            _ => None,
        }
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Swapping)]
pub fn swapping<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Swapping<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Swapping { objects: dll, guest: Guest::new(env, process) }
}
