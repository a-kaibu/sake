//! 表示モードと、全画面の排他の主面の画面への見せ方、クリッパのウィンドウへ見せる主面への書き込み。
//!
//! 実機 (guest/ddfull.golden): 排他の協調レベルの主面と形式を指さない面は、表示モードの大きさと形式になる。主面に書いた画素 (塗り・Blt・BltFast・Unlock・ReleaseDC・Flip・色表の書き換え)
//! は、そのまま画面に出る。8 と 16 ビットの表示モードでは、主面の参照の答えが一つ多い。

use sake_ddraw_core::cover::{Change, Extent, moves};
use sake_ddraw_core::display::{self, Depth};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_raster::geom::{Point, Size};
use sake_raster::surface::blit;
use sake_raster::surface::plane::{Format, Plane, Rect};
use sake::end::End;
use sake::guest::host_len;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags, Hwnd, Number};
use sake::win::ctx::Ctx;
use sake::win::{Reply, WinError, state};

use super::cover::{self, Covering};
use super::api::{DD_OK, E_INVALIDARG, device, device_mut, kind, surface};
use super::desc::{PixelFormat, SurfaceDesc};
use super::create::{Body, Pixels, Plan};
use super::formats::{DDPF_RGB, DISPLAY, colors};
use super::modes::MODES;
use super::refs::{drop_ref, retain};
use super::transfer::read_surface_band;
use super::{Chain, Clipper, DDSCAPS_PRIMARYSURFACE, Entries, Kind};
use crate::ddraw::Ddraw;
use crate::ddraw::cases::DdrawCase;
use sake_raster::pixels::Masks;
use sake_ddraw_core::creation::DDSD_PIXELFORMAT;

const API_MODE: &str = "IDirectDraw7::SetDisplayMode";
const DDPF_PALETTEINDEXED8: u32 = 0x20;
/// 表示モードを決める前の画面の深さ。
pub(super) const HOME_BITS: u32 = 32;

/// 表示モードを決めていないときの GetDisplayMode の答え (幅・高さ・深さ。参照機の既定、ddcaps.golden)。
pub(super) const DEFAULT_MODE: (u32, u32, u32) = (2560, 1440, 32);

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の規則 — 列挙するモードにあれば決めて DD_OK (協調レベルは問わない)。
///   無いモードや幅・高さ・深さの 0 は E_NOTIMPL、知らない flags は E_INVALIDARG @test(sake::guests ddmode::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests ddmode::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number, Number, Number, Number, Flags)) -> Result<Reply, End>)]
pub(super) fn set_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, width, height, bpp, refresh, flags): (ComObject, Number, Number, Number, Number, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::SetDisplayMode";
    device(ctx.dll(), API, this.0)?;
    // 実機: flags は STANDARDVGAMODE (1) まで通り、未知のビットは E_INVALIDARG (ddmode.golden の sdm-flagx)。
    if flags.0 & !1 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if refresh.0 != 0 {
        return Err(unsupported(API, DdrawCase::RefreshRate));
    }
    // 実機: 列挙するモードに無い幅・高さ・深さは E_NOTIMPL (0x80004001 — sdm-w0/h0/bpp0/bpp12/huge/bogus)。列挙するのは 32 ビットだけでも、8 と 16 ビットは決まる (ddfull.golden)。
    if !MODES.contains(&(width.0, height.0, 32)) || !matches!(bpp.0, 8 | 16 | 32) {
        return Ok(Reply::Return(0x8000_4001));
    }
    unhold(ctx, this.0)?;
    let now = super::needs::screen_size(ctx);
    let device = device_mut(ctx.dll_mut(), API, this.0)?;
    device.display.mode = Some((width.0, height.0, bpp.0));
    device.display.before.get_or_insert(Extent { width: now.0.cast_unsigned(), height: now.1.cast_unsigned() });
    let (window, exclusive) = (device.level.map(|hwnd| hwnd.0), device.exclusive);
    // 実機: 16 ビットの表示モードは、最後のエラーを ERROR_ACCESS_DENIED にしてから知らせる (guest/ddwindow.golden)。
    ctx.set_last_error(if bpp.0 == 16 { WinError::ACCESS_DENIED } else { WinError::SUCCESS })?;
    let screen = Extent { width: width.0, height: height.0 };
    let change = Change::Mode { exclusive, screen, bits: bpp.0 };
    cover::step(ctx, Covering { window: window.filter(|_| exclusive), rest: if cover::screen_of(screen) { moves(change) } else { Vec::new() }, result: DD_OK, moved: false })
}

/// IDirectDraw の SetDisplayMode。リフレッシュレートと旗を受け取らない。
///
/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: リフレッシュレートと旗が 0 の [`set_display_mode`] @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests ddlegacy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_display_mode_first(ctx: &mut Ctx<'_, '_, Ddraw>, (this, width, height, bpp): (ComObject, Number, Number, Number)) -> Result<Reply, End> {
    set_display_mode(ctx, (this, width, height, bpp, Number(0), Flags(0)))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 表示モードを参照機の既定 (2560×1440・32) に戻して DD_OK @test(sake::guests ddmode::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn restore_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::RestoreDisplayMode";
    device(ctx.dll(), API, this.0)?;
    unhold(ctx, this.0)?;
    let device = device_mut(ctx.dll_mut(), API, this.0)?;
    device.display.mode = None;
    let (before, window, exclusive) = (device.display.before.take(), device.level.map(|hwnd| hwnd.0), device.exclusive);
    ctx.set_last_error(WinError::SUCCESS)?;
    let rest = before.map(|screen| moves(Change::Mode { exclusive, screen, bits: HOME_BITS })).absent(Absent::Unset, Vec::new());
    cover::step(ctx, Covering { window: window.filter(|_| exclusive), rest, result: DD_OK, moved: false })
}

/// 主面への書き込みが届く、見えているウィンドウの部分。
#[derive(Clone, Copy)]
pub(super) struct Shown {
    pub(super) hwnd: Hwnd,
    /// ウィンドウの面の並び (青・緑・赤・0)。
    pub(super) face: Plane,
    /// クライアントの左上の画面の位置。
    pub(super) corner: Point<i32>,
    /// 書いてよい矩形。左上はクライアントの左上から数える。
    pub(super) part: Rect,
}

/// 主面 `this` に付けたクリッパのウィンドウのうち、画面の矩形 `to` に重なる見える部分。
pub(super) fn shown(ctx: &Ctx<'_, '_, Ddraw>, this: u32, to: Rect) -> Result<Option<Shown>, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    let clipper = surface(ctx.dll(), API, this)?.clipper.ok_or(unsupported(API, DdrawCase::PrimaryWithoutClipper))?;
    let Kind::Clipper(Clipper { hwnd, owner: _, list: _, pending: _ }) = kind(ctx.dll(), API, clipper)? else { return Err(state("主面のクリッパが無い")) };
    let hwnd = hwnd.ok_or(unsupported(API, DdrawCase::ClipperWithoutWindowToPrimary))?;
    let window = super::needs::window_of(ctx, hwnd).ok_or(unsupported(API, DdrawCase::ClipperDestroyedWindowToPrimary))?;
    if !window.visible() {
        return Ok(None);
    }
    let client = window.client();
    let Some(part) = to.overlap(client) else { return Ok(None) };
    let (width, height) = client.size();
    let face = Plane::packed(Size { width, height }, Format::Rgb32).ok_or(state("ウィンドウの面の大きさ"))?;
    let corner = Point { x: client.left, y: client.top };
    let part = part.moved_back(corner).ok_or(state("クライアントの中の矩形"))?;
    Ok(Some(Shown { hwnd, face, corner, part }))
}

/// ウィンドウの部分 `shown` を `write` で書き換え、ホストへ見せる。`write` は、面の画素を受け取る。
#[flux_rs::spec(fn<F>(&mut Ctx<Ddraw>, Shown, F) -> Result<(), End>)]
pub(super) fn to_window<F: FnOnce(&mut [u8]) -> Option<()>>(ctx: &mut Ctx<'_, '_, Ddraw>, shown: Shown, write: F) -> Result<(), End> {
    let Shown { hwnd, face, corner: _, part } = shown;
    super::needs::draw_on_window(ctx, hwnd, |surface| {
        surface.resize(host_len(face.bytes()), 0);
        write(surface).ok_or(state("確かめた転送ができない"))?;
        blit::clear_high_bits(surface, face, part).ok_or(state("ウィンドウの面の画素"))
    })
}

/// 本体の表示モードと、表示の層が持つ参照。
#[derive(Debug, Default, Save)]
pub(crate) struct Display {
    /// SetDisplayMode で決めた表示モード (幅・高さ・深さ)。
    pub(crate) mode: Option<(u32, u32, u32)>,
    /// 8 と 16 ビットの表示モードで、表示の層が参照し続ける主面。
    pub(crate) held: Option<u32>,
    /// 表示モードを初めて替える前の画面の大きさ。戻すときと本体を放すときに戻す。
    pub(crate) before: Option<Extent>,
}

impl Display {
    /// 表示モードを決めていない。
    pub(crate) const UNSET: Display = Display { mode: None, held: None, before: None };
}

/// 本体 `this` の表示モードの深さ。
pub(super) fn depth_of(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<Depth, End> {
    let mode = device(ctx.dll(), api, this)?.display.mode;
    Ok(mode.map(|(_, _, bits)| Depth::of(bits)).absent(Absent::Unset, Depth::True))
}

/// 深さ `depth` の表示の画素の形式。
pub(super) const fn display_format(depth: Depth) -> PixelFormat {
    match depth {
        Depth::True => DISPLAY,
        Depth::High => PixelFormat { bits: 16, masks: colors(Masks::RGB565, 0), ..DISPLAY },
        Depth::Indexed => PixelFormat { flags: DDPF_RGB | DDPF_PALETTEINDEXED8, bits: 8, masks: [0; 4], ..DISPLAY },
    }
}

/// 形式を指さない面の形式を、表示の深さのものにした `plan`。
///
/// 実機 (guest/ddfull.golden): 主面と形式を指さない面は、表示モードの形式になる。
pub(super) fn shaded(plan: Plan, desc: &SurfaceDesc, depth: Depth) -> Plan {
    let body = match plan.body {
        Body::Pixels(pixels) if desc.flags & DDSD_PIXELFORMAT == 0 && pixels.format == Format::Rgb32 => Body::Pixels(Pixels { format: depth.format(), ..pixels }),
        Body::Screen | Body::Commands(_) | Body::Pixels(_) => plan.body,
    };
    let described = if plan.body == Body::Screen || body != plan.body { display_format(depth) } else { plan.described };
    Plan { body, described, ..plan }
}

/// 主面の並び: 表示モードを決めていればその大きさ、なければ画面の大きさで、表示の深さの形式。
pub(super) fn screen_plane(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<Plane, End> {
    let size = if let Some((width, height, _)) = device(ctx.dll(), api, this)?.display.mode {
        Size { width, height }
    } else {
        let (width, height) = super::needs::screen_size(ctx);
        Size { width: u32::try_from(width).map_err(|_| state("画面の幅"))?, height: u32::try_from(height).map_err(|_| state("画面の高さ"))? }
    };
    let format = depth_of(ctx, api, this)?.format();
    Plane::surface(size, format).ok_or(state("画面の大きさ"))
}

/// 表示の層が参照している主面の参照を手放す。
pub(super) fn unhold(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32) -> Result<(), End> {
    let held = device_mut(ctx.dll_mut(), API_MODE, this)?.display.held.take();
    if let Some(front) = held.filter(|front| ctx.dll().objects.contains_key(front)) {
        drop_ref(ctx, front)?;
    }
    Ok(())
}

/// 8 と 16 ビットの表示モードの主面の連鎖 `ring` を、表示の層が参照し続ける。
pub(super) fn hold(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, (front, ring): (u32, &[u32])) -> Result<(), End> {
    if depth_of(ctx, API_MODE, this)?.held() {
        for at in ring {
            retain(ctx, API_MODE, *at)?;
        }
        device_mut(ctx.dll_mut(), API_MODE, this)?.display.held = Some(front);
    }
    Ok(())
}

/// 面 `this` が排他の協調レベルの画素を持つ主面なら、その画素を協調レベルのウィンドウへ見せる。
pub(super) fn present(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32) -> Result<(), End> {
    let shown = surface(ctx.dll(), API_MODE, this)?;
    // 裏の面は、Flip で先頭になるまで画面に出ない。
    if !shown.is(DDSCAPS_PRIMARYSURFACE) || shown.backing.is_none() || matches!(shown.chain, Chain::Back { .. }) {
        return Ok(());
    }
    let (owner, plane, palette, ramp) = (shown.owner.face, shown.plane, shown.palette, shown.gamma.ramp.clone());
    let device = device(ctx.dll(), API_MODE, owner)?;
    let (true, Some(hwnd)) = (device.exclusive, device.level) else { return Ok(()) };
    let Some(client) = super::needs::window_of(ctx, hwnd).filter(|window| window.visible()).map(sake_user32::Window::client) else { return Ok(()) };
    let colours = match palette.map(|palette| kind(ctx.dll(), API_MODE, palette)).transpose()? {
        Some(Kind::Palette(palette)) => match &palette.entries {
            Entries::Colors(table) => table.clone(),
            Entries::Indices(_) => return Err(state("256 色でない色表を付けた主面")),
        },
        Some(_) => return Err(state("主面の色表が色表でない")),
        None => super::tables::DC_COLORS.iter().map(|color| { let [blue, green, red, _] = color.to_le_bytes(); [red, green, blue, 0] }).collect(),
    };
    let band = read_surface_band(ctx, API_MODE, this, plane.bounds())?;
    let (width, height) = client.size();
    let face = Plane::packed(Size { width, height }, Format::Rgb32).ok_or(state("ウィンドウの面の大きさ"))?;
    super::needs::draw_on_window(ctx, hwnd, |window| {
        window.resize(host_len(face.bytes()), 0);
        display::show(window, client, (band.plane, &band.bytes), display::Output { colors: &colours, ramp: ramp.as_deref() }).ok_or(state("主面の画素を画面へ写せない"))
    })
}

/// 色表 `palette` を付けた主面を見せ直す。
pub(super) fn repaint(ctx: &mut Ctx<'_, '_, Ddraw>, palette: u32) -> Result<(), End> {
    let mut primaries = Vec::new();
    for (at, object) in &ctx.dll().objects {
        if matches!(&object.kind, Kind::Surface(surface) if surface.palette == Some(palette) && surface.is(DDSCAPS_PRIMARYSURFACE)) {
            primaries.push(*at);
        }
    }
    for primary in primaries {
        present(ctx, primary)?;
    }
    Ok(())
}
