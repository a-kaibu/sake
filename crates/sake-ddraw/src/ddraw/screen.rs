//! 表示モードと、全画面の排他の主面の画面への見せ方、クリッパのウィンドウへ見せる主面への書き込み。
//!
//! 実機 (guest/ddfull.golden): 排他の協調レベルの主面と形式を指さない面は、表示モードの大きさと形式になる。主面に書いた画素 (塗り・Blt・BltFast・Unlock・ReleaseDC・Flip・色表の書き換え)
//! は、そのまま画面に出る。8 と 16 ビットの表示モードでは、主面の参照の答えが一つ多い。

use sake_ddraw_core::display;
use sake_raster::geom::Size;
use sake_raster::surface::plane::{Format, Plane};
use sake::end::End;
use sake::guest::host_len;
use sake::win::ctx::Ctx;
use sake::win::state;

use super::api::{device, kind, surface};
use super::transfer::read_surface_band;
use super::{Chain, DDSCAPS_PRIMARYSURFACE, Entries, Kind};
use crate::ddraw::Ddraw;

const API_MODE: &str = "IDirectDraw7::SetDisplayMode";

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
        None => sake_ddraw_core::palette::dc::DC_COLORS.iter().map(|color| { let [blue, green, red, _] = color.to_le_bytes(); [red, green, blue, 0] }).collect(),
    };
    let band = read_surface_band(ctx, API_MODE, this, plane.bounds())?;
    let (width, height) = client.size();
    let face = Plane::packed(Size { width, height }, Format::Rgb32).ok_or(state("ウィンドウの面の大きさ"))?;
    super::needs::draw_on_window(ctx, hwnd, |window| {
        window.resize(host_len(face.bytes()), 0);
        display::show(window, client, (band.plane, &band.bytes), display::Output { colors: &colours, ramp: ramp.as_deref() }).ok_or(state("主面の画素を画面へ写せない"))
    })
}

