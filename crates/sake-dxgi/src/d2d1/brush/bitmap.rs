//! ビットマップのブラシの生成と、ビットマップの付け替えと、塗る色。値を読み書きする方法は [`sake_d2d1_core::bbrush`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_d2d1_core::bbrush::{BitmapBrush, BitmapBrushes, Modes, Sampling, State};
use sake_vector::paint::{Canvas, Placed, Source};
use sake_vector::picture::{Drawing, Extend};

use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::factory::E_INVALIDARG;
use crate::d2d1::object::{Object, Thing, release, stranger, thing};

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

/// ビットマップ `this` の属する装置。
///
/// # 契約
/// - 拒む: ビットマップのポインタでなければ `NotObject`
/// - 後: 装置のポインタ @test(sake::guests d2dbbrush::the_default_host_matches_windows)
fn device_of(dll: &D2d1, api: &'static str, this: u32) -> Result<u32, End> {
    match thing(dll, api, this)? {
        (device, Thing::Bitmap(_) | Thing::Shared(_)) => Ok(device),
        _ => Err(stranger(api)),
    }
}

/// ブラシ `this` でビットマップのブラシとして描くと覚える誤り。`bound` は描く先のビットマップ。
///
/// # 契約
/// - 拒む: Direct2D の物のポインタでなければ `NotObject`
/// - 後: ビットマップの無いブラシは E_INVALIDARG、色の無い形式のビットマップは WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。他の物と描けるブラシは `None` @test(sake::guests d2dbbrush::the_default_host_matches_windows) @test(sake::guests d2dbbrushfill::the_default_host_matches_windows)
pub(in crate::d2d1) fn fault(dll: &D2d1, api: &'static str, this: u32) -> Result<Option<u32>, End> {
    let Thing::BitmapBrush(brush) = thing(dll, api, this)?.1 else { return Ok(None) };
    if brush.bitmap == 0 {
        return Ok(Some(E_INVALIDARG));
    }
    Ok(match thing(dll, api, brush.bitmap)?.1 {
        Thing::Bitmap(held) if held.image.format().order().is_none() => Some(UNSUPPORTED_FORMAT),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Layer(_) => None,
    })
}

/// ビットマップのブラシ `brush` で、`canvas` の `placed` を塗る色。
///
/// # 契約
/// - 拒む: 面のビットマップは `SurfacePixels`、知らない番号の塗り方か引き方と、逆の行列の無い変換は `UnmeasuredOptions`
/// - 後: ビットマップをブラシと描画先の変換で引く色 @test(sake::guests d2dbbrushfill::the_default_host_matches_windows)
pub(in crate::d2d1) fn ink(dll: &D2d1, api: &'static str, brush: &BitmapBrush, (canvas, placed): (&Canvas, &Placed)) -> Result<Source, End> {
    let unmeasured = || unsupported(api, D2d1Case::UnmeasuredOptions);
    let held = crate::d2d1::bitmap::source(dll, api, brush.bitmap)?;
    let Modes { across, down, sampling } = brush.modes;
    let (Some(across), Some(down), true) = (Extend::of(across), Extend::of(down), brush.modes.acceptable(Sampling::Bitmap)) else { return Err(unmeasured()) };
    let drawing = Drawing { image: held.image.clone(), scale: held.scale, opacity: brush.look.opacity, linear: sampling == 1, opaque: false, extend: [across, down] };
    let picture = drawing.brushed(canvas, placed, brush.look.matrix).map_err(|case| unsupported(api, D2d1Case::from(case)))?;
    picture.map(Source::Picture).ok_or_else(unmeasured)
}

/// ID2D1BitmapBrush::SetBitmap。
///
/// # 契約
/// - 拒む: その物のポインタでないか、ビットマップでないポインタなら `End`。他の装置のビットマップは `UnmeasuredOptions`
/// - 後: 新しいビットマップの参照を一つ持ち、前のビットマップの参照を返す @test(sake::guests d2dbbrush::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, held): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1BitmapBrush::SetBitmap";
    let device = thing(ctx.dll(), API, this.0)?.0;
    if held.0 != 0 {
        if device_of(ctx.dll(), API, held.0)? != device {
            return Err(unsupported(API, D2d1Case::UnmeasuredOptions));
        }
        ctx.dll_mut().objects.add_ref(held.0, stranger(API))?;
    }
    let brush = ctx.dll_mut().bitmap_brush_mut(this.0).ok_or_else(|| stranger(API))?;
    let old = core::mem::replace(&mut brush.bitmap, held.0);
    if old == 0 { Ok(Reply::Return(0)) } else { release(ctx, (ComObject(old),)) }
}
