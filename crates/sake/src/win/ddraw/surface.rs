//! 面・色表・クリッパの方法: 記述、Lock と Unlock、色のキー、色表とクリッパを付けること、
//! 転送 (Blt・BltFast、塗りつぶし、主面への転送)、色表の色、クリッパのウィンドウ。

use crate::win::cases::DdrawCase;
use super::api::*;
use super::query::DescForm;
use super::search::{Walk, call_surface};
use super::refs::{core_of, drop_ref, lend, retain, surface_face, surface_version};
use super::plane::{Cell, Format, Plane, Rect};
use super::create::{DDSCAPS_EXECUTEBUFFER, DDSCAPS2_MIPMAPSUBLEVEL, DDSD_CKSRCBLT, DDSD_MIPMAPCOUNT, DDSD_TEXTURESTAGE, DDSD_ZBUFFERBITDEPTH};
use super::faces::SurfaceVersion;
use super::desc::{Caps2, ColorKey, Layout, SurfaceDesc};
use super::{Backing, Chain, ClipList, DDSCAPS_PRIMARYSURFACE, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY, DDSCAPS_ZBUFFER, Entries, Kind, Palette, Surface};
use crate::win::gdi32::surface::{Depth, Layout as GdiLayout, Quad};
use crate::win::gdi32::{Dib, Lent};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::guest::{Va, host_len};
use crate::win::api::unsupported;
use crate::win::ole32::com::{IID_IUNKNOWN, guid};
use crate::win::user32::Hwnd;

use crate::win::{Reply, state};

/// 画面の並び (実機: 1024×768 なら行の幅 4096)。
///
/// # 契約
/// - 拒む: 画面の大きさが面にできなければ `End` (内部の不変条件の違反)
/// - 後: 画面の大きさの 32 ビットの面の並び (行の幅は幅の 4 倍)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 大きさはどの値でも (負の値は断る)
#[flux_rs::spec(fn((i32, i32)) -> Result<Plane, End>)]
pub(super) fn screen(size: (i32, i32)) -> Result<Plane, End> {
    let width = u32::try_from(size.0).map_err(|_| state("画面の幅"))?;
    let height = u32::try_from(size.1).map_err(|_| state("画面の高さ"))?;
    Plane::surface(width, height, Format::Rgb32).ok_or(state("画面の大きさ"))
}

/// 面の記述。
///
/// # 契約
/// - 後: 面の大きさ・行の幅・形式・性質と、画素の番地 `pointer` を持つ、`form` の記述。旗は、値のある欄だけに立つ。DXT の面の行の幅の欄は全体のバイト数で (ビデオメモリのテクスチャだけは一行)、
///   DDSURFACEDESC の深度の面は形式の旗の代わりに深さを持つ。実行バッファは幅と行の幅だけを持つ。DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並び @test(sake::guests ddfaces::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Surface, u32, DescForm) -> SurfaceDesc)]
pub(super) fn describe(surface: &Surface, pointer: u32, form: DescForm) -> SurfaceDesc {
    let plane = surface.plane;
    let commands = surface.is(DDSCAPS_EXECUTEBUFFER);
    let blocks = matches!(plane.format(), Format::Raw(Cell::Block8 | Cell::Block16));
    let depth = (surface.is(DDSCAPS_ZBUFFER) && form == DescForm::First).then_some(surface.described.bits);
    // 実機: 連鎖の先頭は裏の面の数を報告する (裏の面は持たない)。
    let backs = match surface.chain {
        Chain::Front { backs, .. } => Some(backs),
        Chain::Back { .. } | Chain::None | Chain::Whole { .. } | Chain::Part { .. } => None,
    };
    let sized = if commands { DDSD_WIDTH } else { DDSD_HEIGHT | DDSD_WIDTH };
    let format = if commands || depth.is_some() { 0 } else { DDSD_PIXELFORMAT };
    let row = if blocks { DDSD_LINEARSIZE } else { DDSD_PITCH };
    let mut flags = DDSD_CAPS | sized | format | row | surface.kept;
    for (given, flag) in [(backs, DDSD_BACKBUFFERCOUNT), (surface.mipmaps, DDSD_MIPMAPCOUNT), (depth, DDSD_ZBUFFERBITDEPTH), (surface.key, DDSD_CKSRCBLT), (surface.stage, DDSD_TEXTURESTAGE)] {
        if given.is_some() {
            flags |= flag;
        }
    }
    let packed = blocks && !(surface.is(DDSCAPS_TEXTURE) && surface.is(DDSCAPS_VIDEOMEMORY));
    let key = surface.key.unwrap_or(0);
    SurfaceDesc {
        size: form.size(),
        flags,
        height: if commands { 0 } else { plane.height() },
        width: plane.width(),
        pitch: if packed { plane.bytes() } else { plane.pitch() },
        back_buffers: backs.unwrap_or(0),
        mipmaps: surface.mipmaps.or(depth).unwrap_or(0),
        surface: pointer,
        src_blt: ColorKey { low: key, high: key },
        format: surface.described,
        caps: surface.caps,
        texture_stage: surface.stage.unwrap_or(0),
        ..SurfaceDesc::default()
    }
}

/// 記述の大きさの欄 `size` が指す形。
///
/// # 契約
/// - 拒む: DDSURFACEDESC2 でも DDSURFACEDESC でもない大きさなら `None`
/// - 後: 大きさの形 @kani(ddraw_faces_join)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<DescForm>)]
pub(super) const fn form_of(size: u32) -> Option<DescForm> {
    if size == DescForm::Second.size() {
        Some(DescForm::Second)
    } else if size == DescForm::First.size() {
        Some(DescForm::First)
    } else {
        None
    }
}

/// # 契約
/// - 拒む: 面でないか、読み書きできない記述なら `End`
/// - 後: dwSize が呼んだ版の記述の大きさでなければ何も書かず E_INVALIDARG。ほかは画素の番地を 0 にした面の記述を書いて DD_OK @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_surface_desc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetSurfaceDesc";
    let form = surface_version(ctx.dll(), API, this)?.form();
    if read_word(ctx, API, desc)? != form.size() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = describe(surface(ctx.dll(), API, this)?, 0, form).bytes_of(form);
    write_out(ctx, API, desc, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面は失われないので DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn is_lost(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    surface(ctx.dll(), "IDirectDrawSurface7::IsLost", this)?;
    // 表示の形式を変えないので、面は失われない (実機: 主面・システムメモリ・ビデオメモリの面で 0)。
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 何もせず DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn restore(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    surface(ctx.dll(), "IDirectDrawSurface7::Restore", this)?;
    Ok(Reply::Return(DD_OK))
}

/// オフスクリーン面の画素の番地。
///
/// # 契約
/// - 拒む: 主面なら `End` (直のアクセスは扱わない)
/// - 後: オフスクリーン面の画素の番地
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Surface, &str) -> Result<u32, End>)]
pub(super) fn pixels_of(surface: &Surface, api: &'static str) -> Result<u32, End> {
    match surface.backing {
        Some(Backing { pixels, reserved: _ }) => Ok(pixels),
        None => Err(unsupported(api, DdrawCase::PrimaryDirectAccess)),
    }
}

/// 矩形が重なるか (左上を含み右下を含まない)。
///
/// # 契約
/// - 後: 共有する画素があれば真
/// - 失敗: 何も変えない
const fn overlaps(a: Rect, b: Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// 面いっぱいの矩形。
///
/// # 契約
/// - 拒む: 幅か高さが i32 に入らなければ `End`
/// - 後: 左上が原点で面いっぱいの矩形
/// - 失敗: 何も変えない
fn full_rect(plane: &super::plane::Plane) -> Result<Rect, End> {
    Ok(Rect { left: 0, top: 0, right: i32::try_from(plane.width()).map_err(|_| state("面の幅"))?, bottom: i32::try_from(plane.height()).map_err(|_| state("面の高さ"))? })
}

/// Lock できる矩形か。`full` は面いっぱいの矩形。
///
/// # 契約
/// - 後: 四辺が `full` の中にあり、裏返しでなければ真 (空は通る) @kani(ddraw_lock_rectangles)
///
/// 篩型で絞らない: 座標はどの値でも (全関数)
#[flux_rs::spec(fn(Rect, Rect) -> bool)]
pub(super) const fn lockable(area: Rect, full: Rect) -> bool {
    full.left <= area.left && area.left <= area.right && area.right <= full.right && full.top <= area.top && area.top <= area.bottom && area.bottom <= full.bottom
}

/// 面の矩形を Lock する。
///
/// # 契約
/// - 拒む: 面でない、主面、読めない矩形なら `End`
/// - 後: 面の外の矩形は DDERR_INVALIDPARAMS、開いている DC か重なる Lock があれば DDERR_SURFACEBUSY。ほかは面の Lock に矩形を足し、矩形の左上の画素の番地。重ならない矩形は同時に Lock できる @test(sake::guests ddlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を読むために借りる。Lock は足さない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Result<u32, u32>, End>)]
fn hold(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, rect: u32) -> Result<Result<u32, u32>, End> {
    let current = surface(ctx.dll(), api, this)?;
    let pixels = pixels_of(current, api)?;
    // 実機: GetDC が開いている面の Lock は DDERR_SURFACEBUSY (dddc.golden の dc-lock)。
    if current.dc.is_some() {
        return Ok(Err(DDERR_SURFACEBUSY));
    }
    let area = read_rect(ctx, api, rect)?;
    let current = surface(ctx.dll(), api, this)?;
    let full = full_rect(&current.plane)?;
    // 実機: 空 (左と右が同じ) は通るが、裏返し・負・面の外は DDERR_INVALIDPARAMS (ddlock.golden の rects-8)。
    let held = match area {
        None => full,
        Some(area) if lockable(area, full) => area,
        Some(_) => return Ok(Err(DDERR_INVALIDPARAMS)),
    };
    // 実機: 重なる Lock があれば DDERR_SURFACEBUSY、重ならなければ同時に Lock できる (tworects)。
    if current.locks.iter().any(|lock| overlaps(*lock, held)) {
        return Ok(Err(DDERR_SURFACEBUSY));
    }
    let x = u32::try_from(held.left).map_err(|_| state("矩形の左"))?;
    let y = u32::try_from(held.top).map_err(|_| state("矩形の上"))?;
    let first = current.plane.corner(x, y).ok_or(state("矩形の位置"))?;
    let pointer = pixels.checked_add(first).ok_or(state("画素の番地"))?;
    surface_mut(ctx.dll_mut(), api, this)?.locks.push(held);
    Ok(Ok(pointer))
}

/// Lock の旗を受けるか。
///
/// # 契約
/// - 後: DDLOCK_WAIT・READONLY・WRITEONLY・NOSYSLOCK・NOOVERWRITE・DISCARDCONTENTS・DONOTWAIT・HASVOLUMETEXTUREBOXRECT の組なら真 @kani(ddraw_lock_flags) @test(sake::guests ddflags::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (照らすだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn lock_flags(flags: u32) -> bool {
    const NOOVERWRITE: u32 = 0x1000;
    const DISCARDCONTENTS: u32 = 0x2000;
    const HASVOLUMETEXTUREBOXRECT: u32 = 0x1_0000;
    flags & !(DDLOCK_WAIT | DDLOCK_READONLY | DDLOCK_WRITEONLY | DDLOCK_NOSYSLOCK | NOOVERWRITE | DISCARDCONTENTS | DDLOCK_DONOTWAIT | HASVOLUMETEXTUREBOXRECT) == 0
}

/// # 契約
/// - 拒む: 面でない、主面、読み書きできない引数なら `End`。NULL かどちらの記述でもない大きさ、[`lock_flags`] の受けない旗と、空か面の外へ出る矩形は DDERR_INVALIDPARAMS。開いている DC か重なる Lock があれば DDERR_SURFACEBUSY
/// - 後: 矩形 (無ければ全体) の左上の画素の番地を持つ、渡された大きさの記述を書き、面の Lock に矩形を足して DD_OK。どの版の面もどちらの大きさの記述も受ける @test(sake::guests ddlock::the_default_host_matches_windows) @test(sake::guests ddver::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
/// - 順序: Lock を足してから記述を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn lock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, rect, desc, flags, _event): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Lock";
    surface(ctx.dll(), API, this)?;
    let form = if desc == 0 { None } else { form_of(read_word(ctx, API, desc)?) };
    let Some(form) = form else { return Ok(Reply::Return(DDERR_INVALIDPARAMS)) };
    if !lock_flags(flags) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let pointer = match hold(ctx, API, this, rect)? {
        Ok(pointer) => pointer,
        Err(error) => return Ok(Reply::Return(error)),
    };
    let bytes = describe(surface(ctx.dll(), API, this)?, pointer, form).bytes_of(form);
    write_out(ctx, API, desc, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、読めない矩形なら `End`。Lock していなければ DDERR_NOTLOCKED。Lock の後で開いた DC が残れば DDERR_INVALIDRECT。矩形がどの Lock にも合わなければ DDERR_NOTLOCKED
/// - 後: NULL なら最初の Lock、矩形ならその矩形の Lock を一つ外して DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を読むために借りる。Lock の印は外さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn unlock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Unlock";
    if surface(ctx.dll(), API, this)?.locks.is_empty() {
        return Ok(Reply::Return(DDERR_NOTLOCKED));
    }
    // 実機: Lock したまま開いた DC が残る面の Unlock は DDERR_INVALIDRECT で、Lock は残る (kikizake dddc の dc-locked)。
    if surface(ctx.dll(), API, this)?.dc.is_some() {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    let area = read_rect(ctx, API, rect)?;
    let locks = &mut surface_mut(ctx.dll_mut(), API, this)?.locks;
    // 実機: NULL は最初の Lock を外す (kikizake ddlock)。面いっぱいの矩形は NULL で Lock した全体にも合う (Lock が全体の矩形で覚える)。
    let held = match area {
        None => Some(0),
        Some(area) => locks.iter().position(|lock| *lock == area),
    };
    let Some(at) = held else { return Ok(Reply::Return(DDERR_NOTLOCKED)) };
    locks.remove(at);
    Ok(Reply::Return(DD_OK))
}

/// SetColorKey の旗 `flags` を拒むエラー。
///
/// # 契約
/// - 拒む: なし
/// - 後: 知らない旗があるか、転送と重ね合わせのどのキーも指さなければ DDERR_INVALIDPARAMS、転送元のキーのほかを指せば DDERR_NOCOLORKEYHW。
///   DDCKEY_SRCBLT と DDCKEY_COLORSPACE だけなら `None` @kani(ddraw_color_key_flags) @test(sake::guests ddflags::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn key_flags(flags: u32) -> Option<u32> {
    let others = DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY | DDCKEY_SRCOVERLAY;
    if flags & !(DDCKEY_COLORSPACE | DDCKEY_SRCBLT | others) != 0 || flags & !DDCKEY_COLORSPACE == 0 {
        Some(DDERR_INVALIDPARAMS)
    } else if flags & others != 0 {
        Some(DDERR_NOCOLORKEYHW)
    } else {
        None
    }
}

/// # 契約
/// - 拒む: 面でない、主面、読めないキーなら `End`。IDirectDrawSurface7 のミップマップの下の段は DDERR_NOTONMIPMAPSUBLEVEL @test(sake::guests ddparts::the_default_host_matches_windows)。
///   次に [`key_flags`] の誤りと、DDCKEY_COLORSPACE の低い値と高い値の違うキーは DDERR_NOCOLORKEYHW
/// - 後: 面の転送元の色のキーを、渡された低い値のままにして DD_OK。NULL ならキーを外す @test(sake::guests ddflags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キーを読むために借りる。面は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_color_key(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, key): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetColorKey";
    let current = surface(ctx.dll(), API, this)?;
    pixels_of(current, API)?;
    if current.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0 && surface_version(ctx.dll(), API, this)? == SurfaceVersion::Seventh {
        return Ok(Reply::Return(DDERR_NOTONMIPMAPSUBLEVEL));
    }
    // 実機: NULL はキーを外して DD_OK (ddraw.golden の keynone)。
    if let Some(error) = key_flags(flags) {
        return Ok(Reply::Return(error));
    }
    if key == 0 {
        surface_mut(ctx.dll_mut(), API, this)?.key = None;
        return Ok(Reply::Return(DD_OK));
    }
    let ColorKey { low, high } = ColorKey::read(&read_in(ctx, API, key, ColorKey::LEN)?)?;
    // 実機: DDCKEY_COLORSPACE の無いキーは high を見ない (ddflags.golden の setkey.range、d3d7ckey.golden の keyrange・keylow)。
    // 範囲のキーは、転送が範囲を扱えないので拒む。
    if flags & DDCKEY_COLORSPACE != 0 && low != high {
        return Ok(Reply::Return(DDERR_NOCOLORKEYHW));
    }
    surface_mut(ctx.dll_mut(), API, this)?.key = Some(low);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`。宛先のキーと、決めていない転送元のキーは DDERR_NOCOLORKEY、ほかの旗は DDERR_INVALIDPARAMS @test(sake::guests ddflags::the_default_host_matches_windows)
/// - 後: 低い値と高い値を共にキーにした DDCOLORKEY を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_color_key(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, key): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetColorKey";
    // 実機: 0 のフラグは DDERR_INVALIDPARAMS、キーを決めていなければ DDERR_NOCOLORKEY を返す (ddkey.golden)。
    let value = match flags {
        DDCKEY_SRCBLT => surface(ctx.dll(), API, this)?.key,
        DDCKEY_DESTOVERLAY | DDCKEY_DESTBLT => None,
        _ => return Ok(Reply::Return(DDERR_INVALIDPARAMS)),
    };
    let Some(value) = value else {
        return Ok(Reply::Return(DDERR_NOCOLORKEY));
    };
    write_out(ctx, API, key, &ColorKey { low: value, high: value }.bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、色表でないハンドルなら `End`。8 ビットの面と 256 色の色表の組でなければ DDERR_INVALIDPIXELFORMAT、
///   色表の無い面から外せば DDERR_NOPALETTEATTACHED、IDirectDrawSurface7 のミップマップの下の段は DDERR_NOTONMIPMAPSUBLEVEL @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 後: 色表の参照を一つ増やして面に付け (NULL なら外し)、前の色表の参照を一つ減らして DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で面が無いと分かる (内部の不変条件の違反)
/// - 順序: 参照を増やしてから面に付け、前の色表を手放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, palette): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetPalette";
    let current = surface(ctx.dll(), API, this)?;
    // 実機: IDirectDrawSurface7 だけが、ミップマップの下の段の色表を断る (ddmips.golden)。
    if current.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0 && surface_version(ctx.dll(), API, this)? == SurfaceVersion::Seventh {
        return Ok(Reply::Return(DDERR_NOTONMIPMAPSUBLEVEL));
    }
    let (format, previous) = (current.format(), current.palette);
    let attached = if palette == 0 {
        if previous.is_none() {
            return Ok(Reply::Return(DDERR_NOPALETTEATTACHED));
        }
        None
    } else {
        if !Palette::fits(palette_mut(ctx.dll_mut(), API, palette)?.caps, format) {
            return Ok(Reply::Return(DDERR_INVALIDPIXELFORMAT));
        }
        retain(ctx, API, palette)?;
        Some(palette)
    };
    surface_mut(ctx.dll_mut(), API, this)?.palette = attached;
    if let Some(previous) = previous {
        drop_ref(ctx, previous)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`。色表が無ければ DDERR_NOPALETTEATTACHED
/// - 後: 色表の参照を一つ増やしてそのハンドルを書き、DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
/// - 順序: 参照を増やしてからハンドルを書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPalette";
    let Some(palette) = surface(ctx.dll(), API, this)?.palette else { return Ok(Reply::Return(DDERR_NOPALETTEATTACHED)) };
    // 渡す色表は参照を一つ増やす (実機: 受け取った色表の Release が 2 を返す)。
    lend(ctx, API, out, palette)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、クリッパでないハンドルなら `End`
/// - 後: クリッパを付け (参照を一つ増やし) て DD_OK。NULL なら外す。外れた前のクリッパの参照は一つ減る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後に前の参照を減らすところで失敗しうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, clipper): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetClipper";
    surface(ctx.dll(), API, this)?;
    // 実機: オフスクリーン面にも付けられる。NULL は外し、付け直しもできる (ddclip.golden)。
    if clipper != 0 {
        clipper_mut(ctx.dll_mut(), API, clipper)?;
    }
    let previous = surface(ctx.dll(), API, this)?.clipper;
    if clipper != 0 {
        retain(ctx, API, clipper)?;
    }
    if let Some(previous) = previous {
        drop_ref(ctx, previous)?;
    }
    surface_mut(ctx.dll_mut(), API, this)?.clipper = if clipper == 0 { None } else { Some(clipper) };
    Ok(Reply::Return(DD_OK))
}

/// 色表 `this` の範囲 `first..first+count` の、PALETTEENTRY の位置。色数を超えるなら DDERR_INVALIDPARAMS を返す側に回す (実機の応答)。
///
/// # 契約
/// - 拒む: 色表でなければ `End`
/// - 後: 色数に収まる空でない範囲ならその範囲の位置、0 以外の旗か、空か超えるなら DDERR_INVALIDPARAMS @test(sake::guests ddflags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, u32, u32) -> Result<Result<core::ops::Range<usize>, u32>, End>)]
fn entry_range(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, flags: u32, first: u32, count: u32) -> Result<Result<core::ops::Range<usize>, u32>, End> {
    let colors = Palette::colors(palette_mut(ctx.dll_mut(), api, this)?.caps);
    if flags != 0 {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    Ok(Palette::span(colors, first, count).map(|span| host_len(span.start)..host_len(span.end)).ok_or(DDERR_INVALIDPARAMS))
}

/// # 契約
/// - 拒む: 色表でないか、書けない出力先なら `End`
/// - 後: 作ったときの DDPCAPS_* を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::GetCaps";
    let caps = palette_mut(ctx.dll_mut(), API, this)?.caps;
    write_out(ctx, API, out, &caps.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 色表でないか、`entry_range` の拒む範囲か、書けない出力先なら `End`
/// - 後: 範囲の PALETTEENTRY (DDPCAPS_8BITENTRIES なら項目ごとの 1 バイト) を書いて DD_OK。色数を超える範囲なら DDERR_INVALIDPARAMS
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_entries(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, base, count, entries): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::GetEntries";
    let range = match entry_range(ctx, API, this, flags, base, count)? {
        Ok(range) => range,
        Err(hr) => return Ok(Reply::Return(hr)),
    };
    let bytes = match &palette_mut(ctx.dll_mut(), API, this)?.entries {
        Entries::Colors(table) => table.get(range).ok_or(state("色表の範囲"))?.concat(),
        Entries::Indices(table) => table.get(range).ok_or(state("色表の範囲"))?.to_vec(),
    };
    write_out(ctx, API, entries, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 色表でないか、`entry_range` の拒む範囲か、読めない入力なら `End`
/// - 後: 範囲の PALETTEENTRY (DDPCAPS_8BITENTRIES なら項目ごとの 1 バイト) のうち [`Palette::writes`] の項目を入力の値にして DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入力を読むために借りる。色表は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_entries(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, start, count, entries): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::SetEntries";
    let range = match entry_range(ctx, API, this, flags, start, count)? {
        Ok(range) => range,
        Err(hr) => return Ok(Reply::Return(hr)),
    };
    let width = match palette_mut(ctx.dll_mut(), API, this)?.entries {
        Entries::Colors(_) => 4,
        Entries::Indices(_) => 1,
    };
    let bytes = read_in(ctx, API, entries, count.checked_mul(width).ok_or(state("色表の長さ"))?)?;
    let Palette { owner: _, caps, entries } = palette_mut(ctx.dll_mut(), API, this)?;
    match entries {
        Entries::Colors(table) => {
            let slots = table.get_mut(range).ok_or(state("色表の範囲"))?;
            for ((slot, color), index) in slots.iter_mut().zip(bytes.as_chunks::<4>().0).zip(start..) {
                if Palette::writes(*caps, index) {
                    *slot = *color;
                }
            }
        }
        Entries::Indices(table) => table.get_mut(range).ok_or(state("色表の範囲"))?.copy_from_slice(&bytes),
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: クリッパでないか、書けない出力先なら `End`
/// - 後: クリッパのウィンドウ (決めていなければ NULL) を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_hwnd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetHWnd";
    // 実機: ウィンドウを決めていなければ NULL を書いて DD_OK。
    let hwnd = clipper_mut(ctx.dll_mut(), API, this)?.hwnd.map_or(0, |hwnd| hwnd.0);
    write_out(ctx, API, out, &hwnd.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 0 以外のフラグ、ウィンドウでない hWnd、クリッパでないハンドルなら `End`
/// - 後: クリッパのウィンドウをそれにして DD_OK
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_hwnd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, hwnd): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::SetHWnd";
    if flags != 0 || super::needs::window_of(ctx, Hwnd(hwnd)).is_none() {
        return Err(unsupported(API, DdrawCase::OtherFlagsOrNotWindow));
    }
    clipper_mut(ctx.dll_mut(), API, this)?.hwnd = Some(Hwnd(hwnd));
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 0 以外のフラグ、RGNDATAHEADER でない大きさ・RECTANGLES でない種類、読めないリストなら `End`
/// - 後: クリッパの矩形をリストのものにして DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_clip_list(ctx: &mut Ctx<'_, '_, Ddraw>, (this, list, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::SetClipList";
    if flags != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlags));
    }
    // 実機: NULL のリストは DD_OK (ddobj.golden の clip-setlist) — リストを外す。
    if list == 0 {
        clipper_mut(ctx.dll_mut(), API, this)?.list = None;
        return Ok(Reply::Return(DD_OK));
    }
    let size = read_word(ctx, API, list)?;
    let kind = read_word(ctx, API, list.checked_add(4).ok_or(state("リストの番地"))?)?;
    let count = read_word(ctx, API, list.checked_add(8).ok_or(state("リストの番地"))?)?;
    if size != 32 || kind != 1 {
        return Err(unsupported(API, DdrawCase::RegionDataWrongHeaderOrType));
    }
    // RGNDATAHEADER の rcBound と、続く矩形の列。
    let length = count.checked_add(1).and_then(|rects| rects.checked_mul(16)).ok_or(state("リストの大きさ"))?;
    let bytes = read_in(ctx, API, list.checked_add(16).ok_or(state("リストの番地"))?, length)?;
    let (bound, rects) = bytes.as_chunks::<16>().0.split_first().ok_or(state("リストの頭"))?;
    let rects = rects.iter().map(|rect| Rect::from_bytes(*rect)).collect();
    clipper_mut(ctx.dll_mut(), API, this)?.list = Some(ClipList { bound: Rect::from_bytes(*bound), rects });
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: クリッパでない、読めない IID か書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。IDirectDrawClipper か IUnknown なら参照を増やして自らを返し DD_OK、
///   他は E_NOINTERFACE @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::QueryInterface";
    clipper_mut(ctx.dll_mut(), API, this)?;
    // 実機: NULL の出力先は E_INVALIDARG (ddobj.golden の clip-qi-null)。
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_in(ctx, API, iid, 16)?;
    if wanted != IID_CLIPPER && wanted != IID_IUNKNOWN {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    lend(ctx, API, out, this)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: クリッパでなければ `End`
/// - 後: 作ってあるクリッパなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn initialize_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _dd, _flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::Initialize";
    clipper_mut(ctx.dll_mut(), API, this)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の clip-init-null/dd)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: クリッパでない、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。1 を書いて DD_OK (実機: リストの無い新しいクリッパでも 1 — ddobj.golden) @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn is_clip_list_changed(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::IsClipListChanged";
    clipper_mut(ctx.dll_mut(), API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    write_out(ctx, API, out, &1u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: パレットでない、読めない IID か書けない出力先なら `End`
/// - 後: IDirectDrawPalette か IUnknown なら参照を増やして自らを返し DD_OK、他は E_FAIL
///   (実機の癖 — E_NOINTERFACE でない。正しい IID に NULL の出力先は実機でクラッシュするので測っていない) @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::QueryInterface";
    palette_mut(ctx.dll_mut(), API, this)?;
    let wanted = read_in(ctx, API, iid, 16)?;
    // 実機: 知らない IID は E_NOINTERFACE でなく E_FAIL (ddobj.golden の pal-qi-bogus)。
    if wanted != IID_PALETTE && wanted != IID_IUNKNOWN {
        return Ok(Reply::Return(E_FAIL));
    }
    lend(ctx, API, out, this)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: パレットでなければ `End`
/// - 後: 作ってあるパレットなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn initialize_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _dd, _flags, _entries): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::Initialize";
    palette_mut(ctx.dll_mut(), API, this)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の pal-init-null)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: 書けない出力先なら `End`。リストを決めていなければ DDERR_NOCLIPLIST
/// - 後: 出力が NULL なら大きさを、そうでなければ RGNDATA を書いて DD_OK。全体を囲む矩形も矩形も決めたとおり (実機: ddclip.golden の list)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_clip_list(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _rect, out, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetClipList";
    let Some(ClipList { bound, rects }) = clipper_mut(ctx.dll_mut(), API, this)?.list.clone() else {
        return Ok(Reply::Return(DDERR_NOCLIPLIST));
    };
    let needed = u32::try_from(rects.len()).map_err(|_| state("矩形の数"))?.checked_mul(16).and_then(|bytes| bytes.checked_add(32)).ok_or(state("リストの大きさ"))?;
    if out == 0 {
        write_out(ctx, API, size, &needed.to_le_bytes())?;
        return Ok(Reply::Return(DD_OK));
    }
    let count = u32::try_from(rects.len()).map_err(|_| state("矩形の数"))?;
    let mut bytes = crate::guest::le_bytes([32, 1, count, needed.checked_sub(32).ok_or(state("矩形の大きさ"))?].as_slice());
    for rect in std::iter::once(&bound).chain(&rects) {
        bytes.extend_from_slice(&rect.bytes());
    }
    write_out(ctx, API, out, &bytes)?;
    write_out(ctx, API, size, &needed.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか書けない出力先なら `End`。クリッパを付けていなければ DDERR_NOCLIPPERATTACHED
/// - 後: 付けたクリッパの番地を書き、参照を一つ増やして DD_OK @test(sake::guests ddclipfree::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中か、書いた後で参照を増やせずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetClipper";
    let Some(clipper) = surface(ctx.dll(), API, this)?.clipper else {
        return Ok(Reply::Return(DDERR_NOCLIPPERATTACHED));
    };
    lend(ctx, API, out, clipper)?;
    Ok(Reply::Return(DD_OK))
}

/// 連鎖の次の面 (連鎖でなければ `None`)。
///
/// # 契約
/// - 前: `this` は面
/// - 拒む: 面でなければ `End`
/// - 後: 連鎖の次の面の番地 (連鎖でなければ `None`)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32) -> Result<Option<u32>, End>)]
fn chain_next(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<Option<u32>, End> {
    match surface(ctx.dll(), api, this)?.chain {
        Chain::Front { next, backs: _ } | Chain::Back { next } => Ok(Some(next)),
        Chain::None | Chain::Whole { .. } | Chain::Part { .. } => Ok(None),
    }
}

/// 面 `this` に付いている面の本体。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 連鎖の次の面か、キューブマップのほかの面とミップマップの次の段 (作ったときの並び)、最後に付けた深度の面 @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<Vec<u32>, End>)]
fn attachments(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<Vec<u32>, End> {
    let current = surface(ddraw, api, this)?;
    let mut attached = match &current.chain {
        Chain::None => Vec::new(),
        Chain::Front { next, backs: _ } | Chain::Back { next } => vec![*next],
        Chain::Whole { parts } | Chain::Part { parts } => parts.clone(),
    };
    if let Some(depth) = current.zbuf {
        attached.push(core_of(ddraw, depth));
    }
    Ok(attached)
}

/// 連鎖の面を先頭から輪の順に集める。
///
/// # 契約
/// - 前: `front` は連鎖の先頭
/// - 拒む: 連鎖の面でないものがあれば `End`
/// - 後: 先頭と裏の面を輪の順に並べた列 (先頭が最初)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32) -> Result<Vec<u32>, End>)]
pub(super) fn chain_ring(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, front: u32) -> Result<Vec<u32>, End> {
    let mut ring = vec![front];
    let mut at = chain_next(ctx, api, front)?;
    while let Some(addr) = at {
        if addr == front || ring.len() >= 64 {
            break;
        }
        ring.push(addr);
        at = chain_next(ctx, api, addr)?;
    }
    Ok(ring)
}

/// AddAttachedSurface が面 `depth` を面 `target` に付けない理由。
///
/// # 契約
/// - 拒む: なし
/// - 後: もう付けた面なら DDERR_SURFACEALREADYATTACHED。深度でない面、深度の付いた面への二つ目、システムメモリの面へのビデオメモリの深度、テクスチャでない面と大きさの違う深度は DDERR_CANNOTATTACHSURFACE。付けられれば `None` @test(sake::guests dddepth::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態を見るだけ
#[flux_rs::spec(fn(&Surface, (u32, &Surface)) -> Option<u32>)]
fn unattachable(target: &Surface, (at, depth): (u32, &Surface)) -> Option<u32> {
    const DDERR_CANNOTATTACHSURFACE: u32 = 0x8876_000A;
    const DDERR_SURFACEALREADYATTACHED: u32 = 0x8876_019A;
    if target.zbuf == Some(at) {
        return Some(DDERR_SURFACEALREADYATTACHED);
    }
    let apart = depth.is(DDSCAPS_VIDEOMEMORY) && !target.is(DDSCAPS_VIDEOMEMORY);
    let size = |surface: &Surface| (surface.plane.width(), surface.plane.height());
    let uneven = !target.is(DDSCAPS_TEXTURE) && size(target) != size(depth);
    (!depth.is(DDSCAPS_ZBUFFER) || target.zbuf.is_some() || apart || uneven).then_some(DDERR_CANNOTATTACHSURFACE)
}

/// # 契約
/// - 拒む: 面でない引数なら `End`
/// - 後: NULL は DDERR_INVALIDPARAMS、付けられない面は [`unattachable`] のエラー。ほかは渡された版の番地を貼り付けてその参照を一つ増やし DD_OK @test(sake::guests ddowner::the_default_host_matches_windows) @test(sake::guests dddepth::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で止まる
/// - 順序: 付けられることを確かめてから参照を増やす
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn add_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, attached): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::AddAttachedSurface";
    let target = surface(ctx.dll(), API, this)?;
    if attached == 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    if let Some(error) = unattachable(target, (attached, surface(ctx.dll(), API, attached)?)) {
        return Ok(Reply::Return(error));
    }
    retain(ctx, API, attached)?;
    surface_mut(ctx.dll_mut(), API, this)?.zbuf = Some(attached);
    Ok(Reply::Return(DD_OK))
}

/// 面 `this` に付いている面のうち、求めた性質 `asked` の初めの面。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: [`attachments`] の順で、[`Caps2::answers`] の初めの面。無ければ `None` @test(sake::guests ddrefs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (照らすだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32, Caps2) -> Result<Option<u32>, End>)]
fn answering(ddraw: &Ddraw, api: &'static str, this: u32, asked: Caps2) -> Result<Option<u32>, End> {
    for at in attachments(ddraw, api, this)? {
        if surface(ddraw, api, at)?.caps.answers(asked) {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// # 契約
/// - 拒む: 面でない、読み書きできない引数なら `End`
/// - 後: [`attachments`] のうち、求めた性質の初めの面 ([`Caps2::answers`]) を、呼んだ版の
///   [`super::faces::SurfaceVersion::attached`] の番地で、参照を増やして書いて DD_OK。さもなければ 0 を書いて DDERR_NOTFOUND @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後や書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetAttachedSurface";
    let version = surface_version(ctx.dll(), API, this)?.attached();
    // 実機: 三つ目までの版は DDSCAPS を渡し、IDirectDrawSurface4 は DDSCAPS2 を渡すが最初の語だけを比べる。
    let asked = match surface_version(ctx.dll(), API, this)? {
        SurfaceVersion::Seventh => Caps2::read(&read_in(ctx, API, caps, Caps2::LEN)?)?,
        SurfaceVersion::First | SurfaceVersion::Second | SurfaceVersion::Third | SurfaceVersion::Fourth => Caps2 { caps: read_word(ctx, API, caps)?, ..Caps2::default() },
    };
    let Some(found) = answering(ctx.dll(), API, this, asked)? else {
        write_out(ctx, API, out, &0u32.to_le_bytes())?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let face = surface_face(ctx, API, found, version)?;
    lend(ctx, API, out, face)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でない、DDFLIP_* 以外のフラグなら `End`
/// - 後: 連鎖の先頭でなければ (連鎖でない面・裏の面) DDERR_NOTFLIPPABLE。目標は連鎖の裏の面でなければ
///   (先頭自身・連鎖の外でも) DDERR_NOTFLIPPABLE。主面の連鎖は排他レベルでなければ DDERR_NOEXCLUSIVEMODE。
///   さもなければ連鎖の面の画素の記憶を輪に沿って回し (目標があればその面まで)、DD_OK
/// - 変える: ctx
/// - 失敗: 何も変えない
/// - 順序: 連鎖とレベルを確かめてから画素の記憶を回す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn flip(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Flip";
    use super::api::{DDERR_NOEXCLUSIVEMODE, DDERR_NOTFLIPPABLE, DDFLIP_EVEN, DDFLIP_INTERVAL2, DDFLIP_NOVSYNC, DDFLIP_ODD, DDFLIP_WAIT};
    // 実機: DDFLIP_* の組み合わせは待ちや同期の制御で、描画の意味は変わらない。
    let known = DDFLIP_WAIT | DDFLIP_EVEN | DDFLIP_ODD | DDFLIP_NOVSYNC | DDFLIP_INTERVAL2;
    if flags & !known != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlipFlags));
    }
    // 実機: Flip は連鎖の先頭で呼ぶ。裏の面や連鎖でない面では DDERR_NOTFLIPPABLE。
    let (backs, owner, primary) = match surface(ctx.dll(), API, this)?.chain {
        Chain::Front { backs, .. } => {
            let surface = surface(ctx.dll(), API, this)?;
            (backs, surface.owner.face, surface.is(DDSCAPS_PRIMARYSURFACE))
        }
        Chain::Back { .. } | Chain::None | Chain::Whole { .. } | Chain::Part { .. } => return Ok(Reply::Return(DDERR_NOTFLIPPABLE)),
    };
    if primary && !device(ctx.dll(), API, owner)?.exclusive {
        return Ok(Reply::Return(DDERR_NOEXCLUSIVEMODE));
    }
    let ring = chain_ring(ctx, API, core_of(ctx.dll(), this))?;
    let target = core_of(ctx.dll(), target);
    let expected = usize::try_from(backs.checked_add(1).ok_or(state("連鎖の裏の面の数"))?).map_err(|_| state("連鎖の裏の面の数"))?;
    if ring.len() != expected {
        return Err(state("連鎖の輪が壊れている"));
    }
    // 進める数: 目標なしなら 1。目標は連鎖の裏の面でなければならない (先頭自身や連鎖の外も失敗)。
    let steps = if target == 0 {
        1
    } else {
        match ring.iter().position(|addr| *addr == target) {
            Some(position) if position != 0 => position,
            _ => return Ok(Reply::Return(DDERR_NOTFLIPPABLE)),
        }
    };
    // 画素の記憶を回転させる: 各面は `steps` 先の面の画素を受け取る (実機はページの対応付けの入れ換え)。
    // 先に全ての面を確かめてから変える (変え始めてから失敗で抜けない)。
    let mut backings = Vec::new();
    for addr in &ring {
        backings.push(surface(ctx.dll(), API, *addr)?.backing);
    }
    backings.rotate_left(steps);
    for (addr, backing) in ring.iter().zip(backings) {
        if let Some(object) = ctx.dll_mut().objects.get_mut(addr)
            && let Kind::Surface(surface) = &mut object.kind
        {
            surface.backing = backing;
        }
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: `flags` が 0 なら DDERR_INVALIDPARAMS (実機の応答)
/// - 後: DD_OK (Flip は即座に終わる。垂直同期を待つ実装ではない)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_flip_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetFlipStatus";
    surface(ctx.dll(), API, this)?;
    // 実機: flags が 0 だと DDERR_INVALIDPARAMS、1 だと DD_OK (ddflip.golden)。
    Ok(Reply::Return(if flags == 0 {
        DDERR_INVALIDPARAMS
    } else {
        DD_OK
    }))
}

/// PALETTEENTRY (赤・緑・青・フラグ) から GDI の Quad (青・緑・赤・予約) へ。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 同じ色の Quad
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Quad)]
const fn quad_of(entry: u32) -> Quad {
    let [red, green, blue, flags] = entry.to_le_bytes();
    Quad { blue, green, red, reserved: flags }
}

/// 赤・緑・青を上から並べた 24 ビットの色を、DIB の色へ。
///
/// # 契約
/// - 後: 青・緑・赤と 0 の色 @kani(ddraw_standard_colors_keep_their_channels) @test(sake::guests dddc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Quad)]
pub(super) const fn quad_of_rgb(color: u32) -> Quad {
    let [blue, green, red, _] = color.to_le_bytes();
    Quad { blue, green, red, reserved: 0 }
}

/// # 契約
/// - 拒む: 面でない、主面 (画素を持たない)、書けない出力先なら `End`。オブジェクトが尽きれば `Limit`。
///   DuplicateSurface の写しは DDERR_CANTCREATEDC、もう DC が開いていれば DDERR_DCALREADYCREATED @test(sake::guests ddcopies::the_default_host_matches_windows)
/// - 後: 面の画素のメモリを描く先にするメモリ DC (面の幅・高さ・行の幅・形式、8 ビットなら付けた色表か
///   標準のパレット) を作り、そのハンドルを書いて DD_OK。DC の描画は面のメモリに直に届く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC やビットマップを作った後で書けずに止まる
/// - 順序: DC を作ってから番地を書き、最後に面の印を付ける
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetDC";
    let current = surface(ctx.dll(), API, this)?;
    let pixels = pixels_of(current, API)?;
    // 実機: DuplicateSurface の写しは DC を開けない。
    if !current.owns_backing {
        return Ok(Reply::Return(DDERR_CANTCREATEDC));
    }
    // 実機: もう DC が開いていれば DDERR_DCALREADYCREATED (dddc.golden の dc-twice)。
    if current.dc.is_some() {
        return Ok(Reply::Return(DDERR_DCALREADYCREATED));
    }
    let plane = current.plane;
    let depth = match plane.format() {
        Format::Rgb32 | Format::Argb32 => Depth::Rgb32,
        Format::Rgb24 => Depth::Rgb24,
        Format::Rgb555 | Format::Argb1555 => Depth::Rgb555,
        Format::Rgb565 => Depth::Rgb565,
        Format::Indexed8 => Depth::Indexed8,
        // 実機: GDI の描かない形式は DC を開けない (guest/ddblocks.golden)。
        Format::Argb4444 | Format::Raw(_) => return Ok(Reply::Return(DDERR_CANTCREATEDC)),
    };
    let layout = GdiLayout::borrowed(plane.width(), plane.height(), depth, plane.pitch()).ok_or(state("面の並び"))?;
    // 8 ビット: 付けた色表か、付けていなければ標準の色を写す。
    let colors = match (depth, current.palette) {
        (Depth::Indexed8, Some(palette)) => {
            let Entries::Colors(table) = &palette_mut(ctx.dll_mut(), API, palette)?.entries else { return Err(state("256 色でない色表を付けた面")) };
            table.iter().map(|entry| quad_of(u32::from_le_bytes(*entry))).collect()
        }
        (Depth::Indexed8, None) => super::tables::DC_COLORS.iter().map(|color| quad_of_rgb(*color)).collect(),
        (Depth::Rgb32 | Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Indexed1 | Depth::Indexed4, _) => Vec::new(),
    };
    let dib = Dib { bits: Va::new(pixels), mapped: plane.bytes(), layout, palette: colors };
    let dc = super::needs::surface_dc(ctx, dib)?;
    write_out(ctx, API, out, &dc.handle().to_le_bytes())?;
    surface_mut(ctx.dll_mut(), API, this)?.dc = Some(dc);
    Ok(Reply::Return(DD_OK))
}

/// 面の貸した DC `lent` を、ハンドル `hdc` で返せるか (実機: dddc.golden)。
///
/// # 契約
/// - 拒む: DC を貸していなければ DDERR_NODC、貸していて違うハンドルなら DDERR_INVALIDPARAMS
/// - 後: `Ok` なら `hdc` は貸した DC @kani(ddraw_returnable_dc) @test(sake::guests dddc::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Option<u32>, u32) -> Result<(), u32>)]
pub(super) const fn returnable(lent: Option<u32>, hdc: u32) -> Result<(), u32> {
    match lent {
        None => Err(DDERR_NODC),
        Some(dc) if dc != hdc => Err(DDERR_INVALIDPARAMS),
        Some(_) => Ok(()),
    }
}

/// # 契約
/// - 拒む: 面でなければ `End`。DC を開いていなければ DDERR_NODC、開いていて違うハンドルなら DDERR_INVALIDPARAMS
/// - 後: DC を消して (画素のメモリは面のものなので解放しない) DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を消した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn release_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hdc): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::ReleaseDC";
    let lent = surface(ctx.dll(), API, this)?.dc.as_ref().map(Lent::handle);
    if let Err(error) = returnable(lent, hdc) {
        return Ok(Reply::Return(error));
    }
    if let Some(lent) = surface_mut(ctx.dll_mut(), API, this)?.dc.take() {
        super::needs::drop_surface_dc(ctx, &lent);
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: `flags` が 1 (DDWAITVB_BLOCKBEGIN) でも 2 (DDWAITVB_BLOCKEND) でもなければ DDERR_INVALIDPARAMS、2 なら E_NOTIMPL (実機の応答)
/// - 後: `flags` が 1 なら DD_OK (画面は進まないので待つことがない)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn wait_for_vertical_blank(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, _event): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::WaitForVerticalBlank";
    device(ctx.dll(), API, this)?;
    // 実機: 0 と 8 は DDERR_INVALIDPARAMS、1 (BLOCKBEGIN) は DD_OK、2 (BLOCKEND) は E_NOTIMPL (ddflip.golden)。
    Ok(Reply::Return(match flags {
        1 => DD_OK,
        2 => 0x8000_4001,
        _ => DDERR_INVALIDPARAMS,
    }))
}

const E_NOINTERFACE: u32 = 0x8000_4002;
pub(super) const E_FAIL: u32 = 0x8000_4005;
/// IDirectDrawClipper の IID。
const IID_CLIPPER: [u8; 16] = guid(0x6C14_DB85, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
/// IDirectDrawPalette の IID。
const IID_PALETTE: [u8; 16] = guid(0x6C14_DB84, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
pub(super) const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;
const DDERR_CANTCREATEDC: u32 = 0x8876_0249;
const DDERR_NOTONMIPMAPSUBLEVEL: u32 = 0x8876_025b;

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面の画素の形式を DDPIXELFORMAT に書いて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_pixel_format(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPixelFormat";
    // 実機: 32 ビットの面の旗は DDPF_RGB だけ (ddsurfq.golden)。
    let described = surface(ctx.dll(), API, this)?.described;
    write_out(ctx, API, out, &described.bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: GetSurfaceDesc と同じ性質 (種類・場所・連鎖の位置) を、呼んだ版の DDSCAPS2 (16 バイト) か DDSCAPS (4 バイト) で書いて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn surface_get_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetCaps";
    let words = surface_version(ctx.dll(), API, this)?.caps_words();
    let Caps2 { caps, caps2, caps3, caps4 } = surface(ctx.dll(), API, this)?.caps;
    let bytes: Vec<u8> = crate::guest::le_bytes([caps, caps2, caps3, caps4].get(..words).ok_or(state("GetCaps の語の数"))?);
    write_out(ctx, API, out, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 1 (DDBLT WAIT) か 2 なら DD_OK、0 なら E_INVALIDARG @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_blt_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetBltStatus";
    surface(ctx.dll(), API, this)?;
    // 転送は全部同期なので終わっている。実機: flags 0 は E_INVALIDARG (ddsurfq.golden の bltstat0)。
    Ok(Reply::Return(if flags == 0 { E_INVALIDARG } else { DD_OK }))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面の一意さの数 (1 から) を書いて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_uniqueness_value(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetUniquenessValue";
    let uniqueness = surface(ctx.dll(), API, this)?.uniqueness;
    write_out(ctx, API, out, &uniqueness.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 一意さの数をひとつ増やして DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn change_uniqueness_value(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::ChangeUniquenessValue";
    surface_mut(ctx.dll_mut(), API, this)?.uniqueness = surface(ctx.dll(), API, this)?.uniqueness.wrapping_add(1);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 0 なら DD_OK、他は E_INVALIDARG @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn page_lock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::PageLock";
    surface(ctx.dll(), API, this)?;
    Ok(Reply::Return(if flags == 0 { DD_OK } else { E_INVALIDARG }))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 0 なら DD_OK、他は E_INVALIDARG @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn page_unlock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::PageUnlock";
    surface(ctx.dll(), API, this)?;
    Ok(Reply::Return(if flags == 0 { DD_OK } else { E_INVALIDARG }))
}

/// LOD と Priority の共通 — テクスチャでなければ DDERR_INVALIDOBJECT、テクスチャでも実機は E_INVALIDARG。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおりのエラー @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32) -> Result<Reply, End>)]
fn lod_or_priority(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<Reply, End> {
    let surface = surface(ctx.dll(), api, this)?;
    // 実機: オフスクリーン面は DDERR_INVALIDOBJECT、システムメモリのテクスチャは E_INVALIDARG (ddsurfq.golden)。
    Ok(Reply::Return(if surface.is(DDSCAPS_TEXTURE) { E_INVALIDARG } else { DDERR_INVALIDOBJECT }))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_lod(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _out): (u32, u32)) -> Result<Reply, End> {
    lod_or_priority(ctx, "IDirectDrawSurface7::GetLOD", this)
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_lod(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _lod): (u32, u32)) -> Result<Reply, End> {
    lod_or_priority(ctx, "IDirectDrawSurface7::SetLOD", this)
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_priority(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _out): (u32, u32)) -> Result<Reply, End> {
    lod_or_priority(ctx, "IDirectDrawSurface7::GetPriority", this)
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり (オフスクリーンへの set は実機でクラッシュ — 測れないので同じエラーに寄せる)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_priority(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _priority): (u32, u32)) -> Result<Reply, End> {
    lod_or_priority(ctx, "IDirectDrawSurface7::SetPriority", this)
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面を作った DirectDraw のインターフェイスに参照を一つ足して書いて DD_OK @test(sake::guests ddfaces::the_default_host_matches_windows) @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_dd_interface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetDDInterface";
    let maker = surface(ctx.dll(), API, this)?.owner.face;
    lend(ctx, API, out, maker)?;
    Ok(Reply::Return(DD_OK))
}

/// GUID を読む。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 16 バイトの GUID を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<[u8; 16], End>)]
fn read_guid(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, key: u32) -> Result<[u8; 16], End> {
    read_in(ctx, api, key, 16)?.try_into().map_err(|_| crate::win::state("GUID の長さ"))
}

/// # 契約
/// - 拒む: 面でないか、持ち主や中身の寿命を変える旗なら `End`
/// - 後: ユーザーのデータを鍵に貼り付けて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。面は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_private_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, key, data, size, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetPrivateData";
    surface(ctx.dll(), API, this)?;
    if flags != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlags));
    }
    let key_bytes = read_guid(ctx, API, key)?;
    let bytes = read_in(ctx, API, data, size)?;
    surface_mut(ctx.dll_mut(), API, this)?.private_data.insert(key_bytes, bytes);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 鍵のデータと大きさを写して DD_OK。無ければ DDERR_NOTFOUND、渡された大きさが足りなければ要る大きさだけを書いて DDERR_MOREDATA @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddslots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_private_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, key, out, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPrivateData";
    surface(ctx.dll(), API, this)?;
    let key_bytes = read_guid(ctx, API, key)?;
    let Some(bytes) = surface(ctx.dll(), API, this)?.private_data.get(&key_bytes) else {
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let bytes = bytes.clone();
    let needed = u32::try_from(bytes.len()).map_err(|_| crate::win::state("面に付けたデータの大きさ"))?;
    let room = read_word(ctx, API, size)?;
    write_out(ctx, API, size, &needed.to_le_bytes())?;
    let result = private_room(needed, room);
    if result == DD_OK {
        write_out(ctx, API, out, &bytes)?;
    }
    Ok(Reply::Return(result))
}

/// 面に付けた `needed` バイトのデータを、`room` バイトの場所へ写すときの戻り値。
///
/// # 契約
/// - 後: 足りれば DD_OK、足りなければ DDERR_MOREDATA @kani(ddraw_private_data_needs_room) @test(sake::guests ddsurfq::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> u32)]
pub(super) const fn private_room(needed: u32, room: u32) -> u32 {
    if room < needed { DDERR_MOREDATA } else { DD_OK }
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 鍵のデータを外して DD_OK。無ければ 0x887600ff @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。面は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn free_private_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, key): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::FreePrivateData";
    surface(ctx.dll(), API, this)?;
    let key_bytes = read_guid(ctx, API, key)?;
    if surface_mut(ctx.dll_mut(), API, this)?.private_data.remove(&key_bytes).is_none() {
        return Ok(Reply::Return(DDERR_NOTFOUND));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: NULL なら付けた深度の面を (無くても) 外して DD_OK。付けたのと同じ番地 (版も同じ) なら外して DD_OK、違えば何もせず DDERR_SURFACENOTATTACHED。外した面の参照を一つ手放す @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で参照を手放せずに止まる
/// - 順序: 外してから参照を手放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn delete_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _flags, attached): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::DeleteAttachedSurface";
    const DDERR_SURFACENOTATTACHED: u32 = 0x8876_01CC;
    let current = surface_mut(ctx.dll_mut(), API, this)?;
    if attached != 0 && current.zbuf != Some(attached) {
        return Ok(Reply::Return(DDERR_SURFACENOTATTACHED));
    }
    if let Some(removed) = current.zbuf.take() {
        drop_ref(ctx, removed)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 呼び返しが NULL なら E_INVALIDARG。連鎖の次の面と付けた深度の面を、呼んだ版の [`super::faces::SurfaceVersion::attached`] の番地に参照を一つ足して呼び返す @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_attached_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this, context, target): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumAttachedSurfaces";
    let version = surface_version(ctx.dll(), API, this)?.attached();
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let attached = attachments(ctx.dll(), API, this)?;
    let walk = Box::new(Walk::new(ctx.dll(), target, context, version, &attached)?);
    call_surface(ctx, walk)
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 作ってある面なので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn initialize_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _dd, _desc): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Initialize";
    surface(ctx.dll(), API, this)?;
    // 実機: 引数に関わらず 0x88760005 (ddrest.golden)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 記述の差し替えは測っていない。NULL か flags のある引数は E_INVALIDARG @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_surface_desc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetSurfaceDesc";
    surface(ctx.dll(), API, this)?;
    if desc == 0 || flags != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Err(unsupported(API, DdrawCase::ReplaceDescription))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機は E_NOTIMPL (0x80004001) — 古い規格の名残 @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn blt_batch(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _batch, _count, _flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::BltBatch";
    surface(ctx.dll(), API, this)?;
    Ok(Reply::Return(0x8000_4001))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので E_INVALIDARG @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn add_overlay_dirty_rect(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::AddOverlayDirtyRect";
    surface(ctx.dll(), API, this)?;
    Ok(Reply::Return(E_INVALIDARG))
}

/// # 契約
/// - 拒む: 面でない、書けない出力先なら `End`
/// - 後: オーバレイでない面なので 0x88760244。x と y には 0 を書く @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_overlay_position(ctx: &mut Ctx<'_, '_, Ddraw>, (this, x, y): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetOverlayPosition";
    surface(ctx.dll(), API, this)?;
    // 実機: 失敗でも x と y に 0 を書く (ddrest.golden の gop-xy)。
    write_out(ctx, API, x, &0u32.to_le_bytes())?;
    write_out(ctx, API, y, &0u32.to_le_bytes())?;
    Ok(Reply::Return(0x8876_0244))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので 0x88760244 @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_overlay_position(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _x, _y): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetOverlayPosition";
    surface(ctx.dll(), API, this)?;
    Ok(Reply::Return(0x8876_0244))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 呼び返しが NULL か flags が 3 を超えれば E_INVALIDARG。オーバレイの無い列挙は一度も呼ばず DD_OK @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_overlay_z_orders(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, _context, callback): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumOverlayZOrders";
    surface(ctx.dll(), API, this)?;
    // 実機: flags 4 は E_INVALIDARG (ddrest.golden)。0 から 3 が正しい範囲。
    if callback == 0 || flags > 3 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // オーバレイの面はまだ無い — 一度も呼ばず DD_OK。
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 引数の NULL は E_INVALIDARG @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn update_overlay(ctx: &mut Ctx<'_, '_, Ddraw>, (this, src, dst, _dstsurf, flags, _fx): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlay";
    surface(ctx.dll(), API, this)?;
    if src == 0 || dst == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let _ = flags;
    Err(unsupported(API, DdrawCase::OverlayInUse))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: flags 0 なら DD_OK、他は E_INVALIDARG @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn update_overlay_display(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlayDisplay";
    surface(ctx.dll(), API, this)?;
    if flags != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので 0x88760244 @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn update_overlay_z_order(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _flags, _ref): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlayZOrder";
    surface(ctx.dll(), API, this)?;
    Ok(Reply::Return(0x8876_0244))
}
