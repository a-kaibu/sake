//! ウィンドウの描画先 (ID2D1HwndRenderTarget) の作り方と、ウィンドウの描画先だけの方法。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;

use super::D2d1;
use super::bitmap::Bitmap;
use super::cases::D2d1Case;
use super::device::Device;
use super::factory::{DPI, E_INVALIDARG, reals, refuse};
use super::form::{self, LARGEST, TOO_LARGE};
use super::image::Image;
use super::object::{Object, Thing, create, given, release, stranger};
use super::scene::WRONG_STATE;
use super::target::{Place, Target, change, render_properties, renew, target};

/// HRESULT_FROM_WIN32(ERROR_INVALID_WINDOW_HANDLE)。
const INVALID_WINDOW: u32 = 0x8007_0578;

/// ID2D1Factory::CreateHwndRenderTarget。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地か、測っていない形式か、画素を持てない大きさなら `End`
/// - 後: 描画先を作って S_OK。ウィンドウが無い誤り (ERROR_INVALID_WINDOW_HANDLE)、記述の番号か一インチの点の数の誤り (E_INVALIDARG)、形式の誤り ([`form::window_format`])、大き過ぎる誤り (D2DERR_EXCEEDS_MAX_BITMAP_SIZE) の順に調べる で、どれも NULL を書く @kani(d2d_window_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_hwnd_render_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties, place, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateHwndRenderTarget";
    super::factory::factory(ctx.dll(), API, this.0)?;
    given(API, &[properties, place, out])?;
    let [kind, code, alpha, across, down, usage, level] = match render_properties(ctx, properties)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    let [hwnd, width, height, present] = match ctx.read_or_raise::<[u32; 4]>(place)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    if super::needs::client_size(ctx, hwnd).is_none() {
        return refuse(ctx, API, out, INVALID_WINDOW);
    }
    let Some(dots) = form::dots(reals([across, down]), [DPI; 2]).filter(|_| form::known_window(form::Window { kind, usage, level, present })) else {
        return refuse(ctx, API, out, E_INVALIDARG);
    };
    let format = match form::window_format(form::Requested { code, alpha }).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok(format) => format,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let pixels = [width, height];
    if pixels.iter().any(|side| *side > LARGEST) {
        return refuse(ctx, API, out, TOO_LARGE);
    }
    let image = Image::new(pixels, format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    let device = create(ctx, API, Object::Device(Device::new(this.0, None)))?;
    let bitmap = create(ctx, API, Object::Owned(device, Thing::Bitmap(Bitmap::plain(image, dots))))?;
    let target = Target::new(this.0, Place::Window { kind, hwnd, lost: false, bitmap, inline: Image::empty() }, (pixels, format), dots);
    let addr = create(ctx, API, Object::Owned(device, Thing::Target(Box::new(target))))?;
    release(ctx, (ComObject(bitmap),))?;
    release(ctx, (ComObject(device),))?;
    Ok(Reply::after(ctx.write_or_raise(out, &addr.to_le_bytes())?, Reply::Return(S_OK)))
}

/// ID2D1HwndRenderTarget::GetHwnd。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでなければ `End`
/// - 後: ウィンドウの番号 @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_hwnd(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1HwndRenderTarget::GetHwnd";
    match target(ctx.dll(), API, this.0)?.place {
        Place::Window { hwnd, .. } => Ok(Reply::Return(hwnd)),
        Place::Bitmap(_) | Place::Context | Place::Bound(_) | Place::Dc { .. } => Err(stranger(API)),
    }
}

/// ID2D1HwndRenderTarget::CheckWindowState。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでなければ `End`
/// - 後: D2D1_WINDOW_STATE_NONE (0)。見えないウィンドウの答えは測っていないので `HiddenWindow` @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn check_window_state(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1HwndRenderTarget::CheckWindowState";
    let Place::Window { hwnd, .. } = target(ctx.dll(), API, this.0)?.place else { return Err(stranger(API)) };
    if super::needs::window_shown(ctx, hwnd) { Ok(Reply::Return(0)) } else { Err(unsupported(API, D2d1Case::HiddenWindow)) }
}

/// ID2D1HwndRenderTarget::Resize。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでないか、NULL の番地か、画素を持てない大きさなら `End`
/// - 後: 画素の大きさを変えて S_OK。描いている間は D2DERR_WRONG_STATE。大き過ぎれば D2DERR_EXCEEDS_MAX_BITMAP_SIZE で、大きさは変わらず、次に大きさを変えられるまで EndDraw が D2DERR_RECREATE_TARGET を返す @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn resize(ctx: &mut Ctx<'_, '_, D2d1>, (this, size): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1HwndRenderTarget::Resize";
    given(API, &[size])?;
    let held = target(ctx.dll(), API, this.0)?;
    let (format, pixels, dots) = (held.format, held.pixels, held.dots);
    let drawing = held.scene.drawing();
    let asked = match ctx.read_or_raise::<[u32; 2]>(size)? {
        Ok(asked) => asked,
        Err(raised) => return Ok(raised),
    };
    let target = change(ctx, API, this.0)?;
    let Place::Window { lost, .. } = &mut target.place else { return Err(stranger(API)) };
    if drawing {
        return Ok(Reply::Return(WRONG_STATE));
    }
    if asked.iter().any(|side| *side > LARGEST) {
        *lost = true;
        return Ok(Reply::Return(TOO_LARGE));
    }
    *lost = false;
    if asked != pixels {
        let image = Image::new(asked, format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
        target.pixels = asked;
        renew(ctx, API, this.0, Bitmap::plain(image, dots))?;
    }
    Ok(Reply::Return(S_OK))
}
