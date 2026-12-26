//! 装置のマウスの印 (SetCursorProperties・SetCursorPosition・ShowCursor) と、画面の写し (GetFrontBuffer)。
//!
//! 実機 (guest/d3d8cursor.golden): 印は 32x32 の user32 のカーソルで、見せることは SetCursor で据えること、隠すことは SetCursor(NULL)。
//! 絵は一番近いテクセルで 32x32 に写し、アルファが 0xFF の画素だけが見える。

use sake::win::state;
use sake::win::args::{Pixel, Bool32, ComObject, Coord, Flags};
use super::screen::display_mode;
use super::image::{POOL_SYSTEMMEM, Shape, Spot, load, store};
use super::needs::{current_cursor, destroy_cursor, insert_cursor, point_at, screen, select_cursor};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_user32::cursor::{Cursor, Xor};

/// 印の一辺の画素の数。
const SIDE: u32 = 32;
/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;

/// 一辺 `from` の絵の `at` 番の画素の、一辺 `to` の絵での番号。
///
/// # 契約
/// - 拒む: 積が 32 ビットに収まらないか、`to` が 0 なら `None`
/// - 後: 小さい方へ丸めた番号。`at` が絵の中なら答えも中 @test(sake::guests d3d8cursor::the_default_host_matches_windows) @kani(d3d8_cursor_spots)
///
/// 篩型で絞らない: 番号と大きさはどの値でも (溢れれば拒む)
pub(super) const fn scaled(at: u32, to: u32, from: u32) -> Option<u32> {
    match at.checked_mul(to) {
        Some(product) => product.checked_div(from),
        None => None,
    }
}

/// 幅 `width`、高さ `height` の絵の画素の並び `texels` (0xAARRGGBB) から作る、`hot` を指す印。
///
/// # 契約
/// - 拒む: 大きさが 2 の冪でないか、指す所が絵の外なら `None`
/// - 後: 32x32 に写した印。アルファが 0xFF でない画素は、AND の面が 1 で色が 0 @test(sake::guests d3d8cursor::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (受けない大きさは拒む)
fn picture(texels: &[u32], (width, height): (u32, u32), (x, y): (u32, u32)) -> Option<Cursor> {
    if !width.is_power_of_two() || !height.is_power_of_two() || x >= width || y >= height {
        return None;
    }
    let (mut colors, mut and) = (Vec::new(), Vec::new());
    for row in 0..SIDE {
        let mut line = 0u32;
        for column in 0..SIDE {
            let at = scaled(row, height, SIDE)?.checked_mul(width)?.checked_add(scaled(column, width, SIDE)?)?;
            let texel = *texels.get(host_len(at))?;
            let is_solid = texel >> 24 == 0xFF;
            colors.push(if is_solid { texel } else { 0 });
            line = line << 1 | u32::from(!is_solid);
        }
        and.extend(line.to_be_bytes());
    }
    let hot = (scaled(x, SIDE, width)?.cast_signed(), scaled(y, SIDE, height)?.cast_signed());
    Some(Cursor { hot, size: (SIDE, SIDE), and, xor: Xor::Solid(colors), odd: false })
}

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
        let texels: Vec<u32> = load(ctx, API, Spot::Object(surface.0))?.as_chunks::<4>().0.iter().map(|texel| u32::from_le_bytes(*texel)).collect();
        picture(&texels, (shape.width, shape.height), (x.0, y.0))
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
    let rows = pixels.chunks_exact_mut(host_len(pitch).max(1)).zip(shown.chunks_exact(host_len(width.saturating_mul(4)).max(1)));
    for (to, from) in rows {
        for ([blue, green, red, alpha], [b, g, r, _]) in to.as_chunks_mut::<4>().0.iter_mut().zip(from.as_chunks::<4>().0) {
            (*blue, *green, *red, *alpha) = (*b, *g, *r, opaque);
        }
    }
    store(ctx, API, Spot::Object(surface.0), pixels)?;
    Ok(Reply::Return(D3D_OK))
}
