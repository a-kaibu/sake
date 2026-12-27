//! 装置のマウスの印 (SetCursorProperties・SetCursorPosition・ShowCursor) と、画面の写し (GetFrontBuffer)。
//!
//! 実機 (guest/d3d8cursor.golden): 印は 32x32 の user32 のカーソルで、見せることは SetCursor で据えること、隠すことは SetCursor(NULL)。
//! 絵は一番近いテクセルで 32x32 に写し、アルファが 0xFF の画素だけが見える。

use sake::win::state;
use sake_raster::geom::Point;
use sake::win::args::{Pixel, Bool32, ComObject, Coord, Flags};
use super::screen::display_mode;
use super::image::{POOL_SYSTEMMEM, Shape, Spot, load, store};
use super::needs::{current_cursor, destroy_cursor, insert_cursor, point_at, screen, select_cursor};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake_d3d9_core::d3d8::cursor::{Copied, SIDE, Screen, Source, show};
use sake_d3d9_core::d3d8::feed::words;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_user32::cursor::{Cursor, Xor};

/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;

/// 装置 `this` に渡した面 `surface` の形。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、面でなければ `End`、NULL なら `None`
/// - 後: 面の形 @test(sake::guests d3d8cursor::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn named(ctx: &Ctx<'_, '_, D3d8>, api: &'static str, this: u32, surface: u32) -> Result<Option<Shape>, End> {
    ctx.dll().device(api, this)?;
    if surface == 0 { Ok(None) } else { Ok(Some(ctx.dll().image(api, surface)?.shape)) }
}

/// IDirect3DDevice8::SetCursorProperties。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、面でない、尽きたカーソルなら `End`
/// - 後: `surface` の絵の [`picture`] を装置の印にして D3D_OK。前の印を据えていれば新しい印に替わる。絵が NULL なら前の印のまま INVALIDCALL、A8R8G8B8 でないか [`picture`] の拒む絵なら前の印を消して INVALIDCALL @test(sake::guests d3d8cursor::the_default_host_matches_windows) @test(sake::guests d3d8curfail::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Pixel, Pixel, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_cursor_properties(ctx: &mut Ctx<'_, '_, D3d8>, (this, x, y, surface): (ComObject, Pixel, Pixel, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetCursorProperties";
    let Some(shape) = named(ctx, API, this.0, surface.0)? else { return Ok(Reply::Return(INVALIDCALL)) };
    let made = if shape.format == A8R8G8B8 {
        let texels: Vec<u32> = words(&load(ctx, API, Spot::Object(surface.0))?);
        Source { width: shape.width, height: shape.height, hot: Point { x: x.0, y: y.0 } }.picture(&texels).map(|made| Cursor { hot: (made.hot.x, made.hot.y), size: (SIDE, SIDE), and: made.and, xor: Xor::Solid(made.colors), odd: false })
    } else {
        None
    };
    let before = ctx.dll().device(API, this.0)?.cursor;
    let after = made.map(|cursor| insert_cursor(ctx, API, cursor)).transpose()?;
    if after.is_some() && before.is_some() && current_cursor(ctx) == before {
        select_cursor(ctx, after);
    }
    if let Some(before) = before {
        destroy_cursor(ctx, before);
    }
    ctx.dll_mut().device_mut(API, this.0)?.cursor = after;
    Ok(Reply::Return(if after.is_some() { D3D_OK } else { INVALIDCALL }))
}

/// IDirect3DDevice8::SetCursorPosition。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、user32 の拒む動きなら `End`
/// - 後: 装置の印があれば SetCursorPos と同じ動き、無ければ何もしない @test(sake::guests d3d8cursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — カーソルを動かす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Coord, Coord, Flags)) -> Result<Reply, End>)]
pub(super) fn set_cursor_position(ctx: &mut Ctx<'_, '_, D3d8>, (this, x, y, _flags): (ComObject, Coord, Coord, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetCursorPosition";
    if ctx.dll().device(API, this.0)?.cursor.is_some() {
        point_at(ctx, (x.0, y.0))?;
    }
    Ok(Reply::Return(0))
}

/// IDirect3DDevice8::ShowCursor。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 呼んだスレッドの今のカーソルが装置の印だったか。装置の印があれば、`show` なら据え、0 なら今のカーソルを無くす @test(sake::guests d3d8cursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(super) fn show_cursor(ctx: &mut Ctx<'_, '_, D3d8>, (this, show): (ComObject, Bool32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::ShowCursor";
    let cursor = ctx.dll().device(API, this.0)?.cursor;
    if cursor.is_none() {
        return Ok(Reply::Return(0));
    }
    let was = current_cursor(ctx) == cursor;
    select_cursor(ctx, cursor.filter(|_| show.0 != 0));
    Ok(Reply::Return(u32::from(was)))
}

/// IDirect3DDevice8::GetFrontBuffer。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、面でない、書けない画素なら `End`
/// - 後: `surface` の左上に、画面の全体をアルファ 0xFF で写して D3D_OK (外の画素は変わらない)。面が NULL か、D3DPOOL_DEFAULT か D3DPOOL_MANAGED か、A8R8G8B8 でないか、画面より小さければ INVALIDCALL @test(sake::guests d3d8cursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn get_front_buffer(ctx: &mut Ctx<'_, '_, D3d8>, (this, surface): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetFrontBuffer";
    let Some(shape) = named(ctx, API, this.0, surface.0)? else { return Ok(Reply::Return(INVALIDCALL)) };
    let [width, height, ..] = display_mode(ctx);
    if shape.pool < POOL_SYSTEMMEM || shape.format != A8R8G8B8 || shape.width < width || shape.height < height {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shown = screen(ctx, (width, height));
    // 全画面の装置の表の写しにはアルファが無い (guest/d3d8full.golden の front)。
    let opaque = if ctx.dll().full.contains_key(&this.0) { 0 } else { 0xFF };
    let mut pixels = load(ctx, API, Spot::Object(surface.0))?;
    let (pitch, _) = shape.rows().ok_or(state("面の行の幅"))?;
    show(Screen { pixels: &shown, width }, Copied { pixels: &mut pixels, pitch, alpha: opaque });
    store(ctx, API, Spot::Object(surface.0), pixels)?;
    Ok(Reply::Return(D3D_OK))
}
