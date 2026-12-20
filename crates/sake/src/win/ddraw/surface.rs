//! 面・色表・クリッパの方法: 記述、Lock と Unlock、色のキー、色表とクリッパを付けること、
//! 転送 (Blt・BltFast、塗りつぶし、主面への転送)、色表の色、クリッパのウィンドウ。

use crate::win::cases::DdrawCase;
use crate::win::abi::{self, Guest};
use super::api::*;
use super::blit::{self, Format, Plane, Rect, Transfer};
use super::desc::{BltFx, Caps2, ColorKey, Layout, PixelFormat, SurfaceDesc};
use super::{Chain, Clipper, Kind, Palette, Role, Surface};
use crate::win::gdi32::surface::{Depth, Layout as GdiLayout, Quad};
use crate::win::gdi32::{Dib, Hgdi};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::guest::{Va, host_len};
use crate::win::api::unsupported;
use crate::win::user32::{Hwnd, input::SCREEN};

use crate::win::{Env, Reply, state};
use kome::ProcessId;

/// 画面の並び (実機: 1024×768、行の幅 4096)。
///
/// # 契約
/// - 拒む: 画面の大きさが面にできなければ `End` (内部の不変条件の違反)
/// - 後: 画面の大きさの 32 ビットの面の並び (行の幅 4096)
/// - 失敗: 何も変えない
pub(super) fn screen() -> Result<Plane, End> {
    let width = u32::try_from(SCREEN.x).map_err(|_| state("画面の幅"))?;
    let height = u32::try_from(SCREEN.y).map_err(|_| state("画面の高さ"))?;
    Plane::surface(width, height, Format::Rgb32).ok_or(state("画面の大きさ"))
}

/// 面の DDSURFACEDESC2 (実機: フラグは DDSD_CAPS・HEIGHT・WIDTH・PITCH・PIXELFORMAT)。
///
/// # 契約
/// - 後: 面の大きさ・行の幅・形式・caps と、画素の番地 `pointer` を持つ DDSURFACEDESC2 のバイト列 (フラグは CAPS・HEIGHT・WIDTH・PITCH・PIXELFORMAT)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Surface, u32) -> Vec<u8>)]
pub(super) fn describe(surface: &Surface, pointer: u32) -> Vec<u8> {
    let plane = surface.plane;
    let format = plane.format();
    let flags = match format {
        Format::Rgb32 | Format::Rgb565 => DDPF_RGB,
        Format::Indexed8 => DDPF_RGB | DDPF_PALETTEINDEXED8,
    };
    let (bits, [red, green, blue]) = (format.bits(), format.mask_words());
    let masks = [red, green, blue, 0];
    // 実機: 連鎖の先頭は DDSD_BACKBUFFERCOUNT を持ち、裏の面の数を報告する (裏の面は持たない)。
    let (chain_flags, back_buffers) = match surface.chain {
        Chain::Front { backs, .. } => (DDSD_BACKBUFFERCOUNT, backs),
        Chain::Back { .. } | Chain::None => (0, 0),
    };
    SurfaceDesc {
        size: DESC_LEN,
        flags: DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PITCH | DDSD_PIXELFORMAT | chain_flags,
        height: plane.height(),
        width: plane.width(),
        pitch: plane.pitch(),
        back_buffers,
        surface: pointer,
        format: PixelFormat { size: FORMAT_LEN, flags, four_cc: 0, bits, masks },
        caps: Caps2 { caps: surface.caps(), ..Caps2::default() },
        ..SurfaceDesc::default()
    }
    .bytes()
}

/// # 契約
/// - 拒む: 面でないか、dwSize が DDSURFACEDESC2 でないか、読み書きできない記述なら `End`
/// - 後: 画素の番地を 0 にした面の記述を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_surface_desc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetSurfaceDesc";
    surface(ctx.dll(), API, this)?;
    // 実機: 記述は 0x6c (v1 型) でも 0x7c でも通る — Lock と同じ (ddver.golden の s-getdesc)。
    let size = read_word(ctx, API, desc)?;
    if size != DESC_LEN && size != 0x6c {
        return Err(unsupported(API, DdrawCase::SurfaceDescEitherWrongSize));
    }
    let bytes = describe(surface(ctx.dll(), API, this)?, 0);
    let len = usize::try_from(size).map_err(|_| state("記述の大きさ"))?;
    let part = bytes.get(..len).ok_or(state("記述の大きさ"))?;
    write_out(ctx, API, desc, part)?;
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
fn pixels_of(surface: &Surface, api: &'static str) -> Result<u32, End> {
    match surface.role {
        Role::PrimaryChain { pixels, reserved: _ } | Role::Offscreen { pixels, reserved: _, video: _ } => Ok(pixels),
        Role::Primary => Err(unsupported(api, DdrawCase::PrimaryDirectAccess)),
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
fn full_rect(plane: &super::blit::Plane) -> Result<Rect, End> {
    Ok(Rect { left: 0, top: 0, right: i32::try_from(plane.width()).map_err(|_| state("面の幅"))?, bottom: i32::try_from(plane.height()).map_err(|_| state("面の高さ"))? })
}

/// Lock の結果 — 失敗のエラーか、ロックできた記述 (v2 の並び)。
pub(super) enum LockResult {
    /// 検証に失敗したエラーの値。
    Error(u32),
    /// ロックできた — v2 の並びの記述。
    Locked(Vec<u8>),
}

/// Lock の本体 — 大きさの検査と記述の書き込みは呼び出し側 (v1 は小さい記述)。
///
/// # 契約
/// - 拒む: 面でない、読めない矩形なら `End`。DDLOCK_WAIT・READONLY・WRITEONLY 以外のフラグか hEvent は `End`
/// - 後: 重なりや開いている DC があれば Error、ロックできれば記述を返し Lock の印を残す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を読むために借りる。Lock の印は失敗では残さない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, u32, u32) -> Result<LockResult, End>)]
pub(super) fn lock_core(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, rect: u32, flags: u32, event: u32) -> Result<LockResult, End> {
    let current = surface(ctx.dll(), api, this)?;
    let pixels = pixels_of(current, api)?;
    if event != 0 || flags & !(DDLOCK_WAIT | DDLOCK_READONLY | DDLOCK_WRITEONLY) != 0 {
        return Err(unsupported(api, DdrawCase::OtherLockFlagsOrEvent));
    }
    // 実機: GetDC が開いている面の Lock は DDERR_SURFACEBUSY (dddc.golden の dc-lock)。
    if current.dc.is_some() {
        return Ok(LockResult::Error(DDERR_SURFACEBUSY));
    }
    let area = read_rect(ctx, api, rect)?;
    let current = surface(ctx.dll(), api, this)?;
    let full = full_rect(&current.plane)?;
    // 実機: 空か面の外へ出る矩形は DDERR_INVALIDPARAMS (ddlock.golden の rects-8)。
    // 実機: 空 (左と右が同じ) は通るが、裏返し・負・面の外は DDERR_INVALIDPARAMS (ddlock.golden の rects-8)。
    let valid = |area: Rect| {
        area.left >= 0
            && area.top >= 0
            && area.left <= area.right
            && area.top <= area.bottom
            && u32::try_from(area.right).is_ok_and(|right| right <= current.plane.width())
            && u32::try_from(area.bottom).is_ok_and(|bottom| bottom <= current.plane.height())
    };
    let held = match area {
        None => full,
        Some(area) if valid(area) => area,
        Some(_) => return Ok(LockResult::Error(DDERR_INVALIDPARAMS)),
    };
    // 実機: 重なる Lock があれば DDERR_SURFACEBUSY、重ならなければ同時に Lock できる (tworects)。
    if current.locks.iter().any(|lock| overlaps(*lock, held)) {
        return Ok(LockResult::Error(DDERR_SURFACEBUSY));
    }
    let x = u32::try_from(held.left).map_err(|_| state("矩形の左"))?;
    let y = u32::try_from(held.top).map_err(|_| state("矩形の上"))?;
    let first = current.plane.offset(x, y).ok_or(state("矩形の位置"))?;
    let bytes = describe(current, pixels.checked_add(first).ok_or(state("画素の番地"))?);
    surface_mut(ctx.dll_mut(), api, this)?.locks.push(held);
    Ok(LockResult::Locked(bytes))
}

/// # 契約
/// - 拒む: 面でない、主面、WAIT・READONLY・WRITEONLY 以外のフラグか hEvent、DDSURFACEDESC2 でない大きさ、読み書きできない引数なら `End`。空か面の外へ出る矩形は DDERR_INVALIDPARAMS。開いている DC か重なる Lock があれば DDERR_SURFACEBUSY
/// - 後: 矩形 (無ければ全体) の左上の画素の番地を持つ記述を書き、面の Lock に矩形を足して DD_OK。重ならない矩形は同時に Lock できる (ddlock.golden の tworects) @test(sake::guests ddlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる。Lock は足さない
/// - 順序: 記述を書いてから Lock を足す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn lock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, rect, desc, flags, event): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Lock";
    // 実機: 記述は 0x6c (v1 型) でも 0x7c でも通る — どちらの界面から呼んでも同じ
    // (ddver.golden の s-lock/s-lockother/s1-lock7c/s7-lock6c)。書き戻す大きさは入力に合わせる。
    let size = read_word(ctx, API, desc)?;
    if size != DESC_LEN && size != 0x6c {
        return Err(unsupported(API, DdrawCase::SurfaceDescEitherWrongSize));
    }
    match lock_core(ctx, API, this, rect, flags, event)? {
        LockResult::Error(hr) => Ok(Reply::Return(hr)),
        LockResult::Locked(bytes) => {
            let len = usize::try_from(size).map_err(|_| state("記述の大きさ"))?;
            let part = bytes.get(..len).ok_or(state("記述の大きさ"))?;
            write_out(ctx, API, desc, part)?;
            Ok(Reply::Return(DD_OK))
        }
    }
}

/// # 契約
/// - 拒む: 面でないか、読めない矩形なら `End`。Lock していなければ DDERR_NOTLOCKED。矩形がどの Lock にも合わなければ DDERR_NOTLOCKED
/// - 後: Lock の印を外して DD_OK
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
    let area = read_rect(ctx, API, rect)?;
    let current = surface(ctx.dll(), API, this)?;
    match area {
        // 実機: NULL はどの Lock でも外す (ddlock.golden の unlockall)。全部外す。
        None => {
            surface_mut(ctx.dll_mut(), API, this)?.locks.clear();
        }
        Some(area) => {
            // 面いっぱいの矩形は NULL で Lock した全体にも合う (unlockrectall)。
            let full = full_rect(&current.plane)?;
            let held = if area == full { full } else { area };
            let Some(at) = current.locks.iter().position(|lock| *lock == held) else {
                return Ok(Reply::Return(DDERR_NOTLOCKED));
            };
            surface_mut(ctx.dll_mut(), API, this)?.locks.remove(at);
        }
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でない、主面、DDCKEY_SRCBLT 以外か NULL のキー、範囲のキー、色に使わないビット (32 ビットなら上の 8 ビット) のあるキー、読めないキーなら `End`
/// - 後: 面の転送元の色のキーをその値にして DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キーを読むために借りる。面は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_color_key(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, key): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetColorKey";
    let current = surface(ctx.dll(), API, this)?;
    pixels_of(current, API)?;
    // 実機: DDCKEY_DESTBLT は 0x887600dc を返す (ddkey.golden)。キーに NULL はキーを外して DD_OK (ddraw.golden の keynone)。
    if flags & DDCKEY_DESTBLT != 0 {
        return Ok(Reply::Return(DDERR_NOBLTHW));
    }
    if flags != DDCKEY_SRCBLT {
        return Err(unsupported(API, DdrawCase::OtherColorKey));
    }
    if key == 0 {
        surface_mut(ctx.dll_mut(), API, this)?.key = None;
        return Ok(Reply::Return(DD_OK));
    }
    let mask = current.format().mask();
    let ColorKey { low, high } = ColorKey::read(&read_in(ctx, API, key, ColorKey::LEN)?)?;
    // 実機: 範囲のキー (low ≠ high) も DD_OK で受理される — テクスチャでは high を見ず
    // low との完全一致でだけ透ける (d3d7ckey.golden の keyrange・keylow)
    if low & !mask != 0 || (mask == u32::MAX && low >> 24 != 0) {
        return Err(unsupported(API, DdrawCase::ColorKeyUnusedBits));
    }
    let _ = high;
    surface_mut(ctx.dll_mut(), API, this)?.key = Some(low);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DDCKEY_SRCBLT 以外か、面でないか、キーを決めていない面か、書けない出力先なら `End`
/// - 後: 低い値と高い値を共にキーにした DDCOLORKEY を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_color_key(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, key): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetColorKey";
    // 実機: 0 のフラグは DDERR_INVALIDPARAMS、キーを決めていなければ DDERR_NOCOLORKEY を返す (ddkey.golden)。
    if flags != DDCKEY_SRCBLT {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let Some(value) = surface(ctx.dll(), API, this)?.key else {
        return Ok(Reply::Return(DDERR_NOCOLORKEY));
    };
    write_out(ctx, API, key, &ColorKey { low: value, high: value }.bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でない、8 ビットでない、もう色表を付けた面、NULL か色表でないハンドルなら `End`
/// - 後: 色表の参照を一つ増やして面に付け、DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で面が無いと分かる (内部の不変条件の違反)
/// - 順序: 参照を増やしてから面に付ける
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, palette): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetPalette";
    let current = surface(ctx.dll(), API, this)?;
    if current.format() != Format::Indexed8 || current.palette.is_some() || palette == 0 {
        return Err(unsupported(API, DdrawCase::Not8BitOrPaletteAttachedOrDetach));
    }
    palette_mut(ctx.dll_mut(), API, palette)?;
    retain(ctx, API, palette)?;
    surface_mut(ctx.dll_mut(), API, this)?.palette = Some(palette);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でない、8 ビットでない面、書けない出力先なら `End`。色表が無ければ DDERR_NOPALETTEATTACHED
/// - 後: 色表の参照を一つ増やしてそのハンドルを書き、DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
/// - 順序: 参照を増やしてからハンドルを書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPalette";
    let current = surface(ctx.dll(), API, this)?;
    if current.format() != Format::Indexed8 {
        return Err(unsupported(API, DdrawCase::PaletteNot8Bit));
    }
    let Some(palette) = current.palette else { return Ok(Reply::Return(DDERR_NOPALETTEATTACHED)) };
    // 渡す色表は参照を一つ増やす (実機: 受け取った色表の Release が 2 を返す)。
    retain(ctx, API, palette)?;
    write_out(ctx, API, out, &palette.to_le_bytes())?;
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

/// 面の矩形の行の帯をゲストのメモリから読む: 帯の先頭の番地、帯の並び、帯の中の矩形、内容。
pub(super) struct Band {
    addr: u32,
    pub(super) plane: Plane,
    pub(super) rect: Rect,
    pub(super) bytes: Vec<u8>,
}

/// # 契約
/// - 拒む: 主面、面の外の行、読めない画素なら `End`
/// - 後: 矩形の行の帯の番地・並び・帯の中へ動かした矩形と、その画素のバイト列
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_band(process: ProcessId, env: &mut Env<'_>, api: &'static str, surface: &Surface, rect: Rect) -> Result<Band, End> {
    let pixels = pixels_of(surface, api)?;
    let top = u32::try_from(rect.top).map_err(|_| state("帯の上"))?;
    let bottom = u32::try_from(rect.bottom).map_err(|_| state("帯の下"))?;
    let (offset, plane) = surface.plane.band(top, bottom).ok_or(state("面の外の帯"))?;
    let addr = pixels.checked_add(offset).ok_or(state("帯の番地"))?;
    let mut bytes = vec![0u8; host_len(plane.bytes())];
    if abi::read_into(process, env, Va::new(addr), &mut bytes).or_fault()?.is_err() {
        return Err(state("面の画素を読めない"));
    }
    let shift = rect.top.checked_neg().ok_or(state("帯の上"))?;
    Ok(Band { addr, plane, rect: rect.moved(0, shift).ok_or(state("帯の中の矩形"))?, bytes })
}

/// 面 `id` の矩形の行の帯を読む ([`read_band`] を自分の状態とゲストのメモリを同時に借りて呼ぶ)。
///
/// # 契約
/// - 拒む: 面でない、主面、面の外の行、読めない画素なら `End`
/// - 後: [`read_band`] と同じ帯
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Rect) -> Result<Band, End>)]
pub(super) fn read_surface_band(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, id: u32, rect: Rect) -> Result<Band, End> {
    let (ddraw, core, env) = ctx.parts();
    read_band(core.process, env, api, surface(ddraw, api, id)?, rect)
}

/// # 契約
/// - 拒む: 書けない画素なら `End`
/// - 後: 帯のバイト列をその番地へ書いた
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
pub(super) fn write_band(ctx: &mut Ctx<'_, '_, Ddraw>, band: &Band) -> Result<(), End> {
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(band.addr), &band.bytes).or_fault()?.is_err() {
        return Err(state("面の画素へ書けない"));
    }
    Ok(())
}

/// 転送元と転送先の面の、Lock していないことと形式の確かめ。
///
/// # 契約
/// - 拒む: どちらかが面でないか Lock しているなら `End`
/// - 後: 転送先と転送元の面 (同じ面もある。重なっても転送元は先に全て読むので正しく写る。実機: ddover.golden)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32, u32) -> Result<(&Surface, &Surface), End>)]
fn pair<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32, source: u32) -> Result<(&'a Surface, &'a Surface), End> {
    let target = surface(ddraw, api, this)?;
    let from = surface(ddraw, api, source)?;
    if !target.locks.is_empty() || !from.locks.is_empty() {
        return Err(unsupported(api, DdrawCase::BltLockedSurface));
    }
    Ok((target, from))
}

/// # 契約
/// - 拒む: WAIT・COLORFILL 以外のフラグ、DDBLTFX を伴う転送、Lock した面、32 ビットから 8 ビット、空か面の外の矩形、読めない引数なら `End`。8 ビットから 32 ビットは E_NOTIMPL。塗りつぶしは `color_fill` に従う
/// - 後: 主面ならクリッパのウィンドウへ、オフスクリーンなら面へ、転送元の矩形を `scale_index` の規則で写して DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借りるか、書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn blt(ctx: &mut Ctx<'_, '_, Ddraw>, (this, dest, source, from, flags, fx): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    if flags & !(DDBLT_WAIT | DDBLT_COLORFILL | DDBLT_KEYSRC | DDBLT_KEYDEST) != 0 {
        return Err(unsupported(API, DdrawCase::OtherBltFlags));
    }
    // 実機: 宛先のキーは SetColorKey が 0x887600dc で拒むので決まらず、転送は DDERR_INVALIDPARAMS (ddkey.golden)。
    if flags & DDBLT_KEYDEST != 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let to = read_rect(ctx, API, dest)?;
    if flags & DDBLT_COLORFILL != 0 {
        return color_fill(ctx, this, to, source, fx);
    }
    if fx != 0 {
        return Err(unsupported(API, DdrawCase::BltWithFx));
    }
    let from = read_rect(ctx, API, from)?;
    let (target, origin) = pair(ctx.dll(), API, this, source)?;
    // 実機: GetDC が開いている面の Blt は転送元でも転送先でも DDERR_SURFACEBUSY (dddc.golden の dc-blt)。
    if target.dc.is_some() || origin.dc.is_some() {
        return Ok(Reply::Return(DDERR_SURFACEBUSY));
    }
    match (target.format(), origin.format()) {
        (Format::Rgb32, Format::Rgb32) | (Format::Rgb565, Format::Rgb565) | (Format::Indexed8, Format::Indexed8) => {}
        // 実機: 8 ビットの面から 32 ビットの面への Blt は E_NOTIMPL。
        (Format::Rgb32, Format::Indexed8) => return Ok(Reply::Return(E_NOTIMPL)),
        (Format::Indexed8, Format::Rgb32) => return Err(unsupported(API, DdrawCase::Blt32To8)),
        _other => return Err(unsupported(API, DdrawCase::Blt16BitMixedFormat)),
    }
    let from = from.unwrap_or(origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Err(unsupported(API, DdrawCase::SourceRectEmptyOrOutside));
    }
    let to = to.unwrap_or(target.plane.bounds());
    if !target.plane.contains(to) {
        return Err(unsupported(API, DdrawCase::DestRectEmptyOrOutside));
    }
    // 実機: DDBLT_KEYSRC は転送元の面のキーで透かす。キーを決めていなければ DDERR_INVALIDPARAMS (edge-key-unset)。
    let key = if flags & DDBLT_KEYSRC != 0 {
        match origin.key {
            Some(key) => Some(key),
            None => return Ok(Reply::Return(DDERR_INVALIDPARAMS)),
        }
    } else {
        None
    };
    let transfer = Transfer { from, to, key };
    match target.role {
        Role::Primary => to_primary(ctx, this, source, transfer)?,
        Role::PrimaryChain { .. } | Role::Offscreen { .. } => return Ok(Reply::Return(copy(ctx, API, this, source, transfer)?)),
    }
    Ok(Reply::Return(DD_OK))
}

/// オフスクリーン面からオフスクリーン面への転送。
///
/// # 契約
/// - 拒む: 面でない、主面、読み書きできない画素、上の 8 ビットが 0 でない画素の色のキーでの転送なら `End`
/// - 後: 転送先の帯を読み、転送元の帯を色のキーを除いて写して書き戻した
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を読むために借りるか、書く途中で止まる
/// - 順序: 両方の帯を読んでから写し、最後に書き戻す
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, Transfer) -> Result<u32, End>)]
pub(super) fn copy(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, source: u32, transfer: Transfer) -> Result<u32, End> {
    // 実機: クリッパを付けた面への転送は矩形の中だけを写す。リストを決めていなければ DDERR_NOCLIPLIST (ddclip.golden の empty)。
    let clip = match surface(ctx.dll(), api, this)?.clipper {
        None => None,
        Some(clipper) => match &clipper_mut(ctx.dll_mut(), api, clipper)?.rects {
            None => return Ok(DDERR_NOCLIPLIST),
            Some(rects) => Some(rects.clone()),
        },
    };
    let origin = read_surface_band(ctx, api, source, transfer.from)?;
    let mut target = read_surface_band(ctx, api, this, transfer.to)?;
    if transfer.key.is_some() && blit::has_high_bits(&origin.bytes, origin.plane, origin.rect) {
        return Err(unsupported(api, DdrawCase::ColorKeyHighByte));
    }
    let moved = Transfer { from: origin.rect, to: target.rect, key: transfer.key };
    blit::copy(&mut target.bytes, target.plane, &origin.bytes, origin.plane, moved, clip.as_deref()).ok_or(state("確かめた転送ができない"))?;
    write_band(ctx, &target)?;
    Ok(DD_OK)
}

/// 主面への転送: 付けたクリッパのウィンドウのクライアントの面へ書き、ホストへ見せる。ウィンドウが
/// 見えていなければ、見える部分が無いので何も書かない。
///
/// # 契約
/// - 拒む: クリッパの無い主面、ウィンドウを決めていないか壊したウィンドウのクリッパ、枠のあるウィンドウ、読めない転送元なら `End`
/// - 後: ウィンドウが見えていなければ何もしない。キーの画素は元の色を保つ。見えていれば、転送先の大きさへ写して 4 バイト目を 0 にし、クライアントに重なる部分をウィンドウの面へ書いて、描いた印を付けホストへ見せる
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、ウィンドウを書き換えられる形で借りた後で止まる
/// - 順序: 写してからウィンドウの面へ書き、描いた印を付けてからホストへ見せる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, u32, Transfer) -> Result<(), End>)]
fn to_primary(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, source: u32, transfer: Transfer) -> Result<(), End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    let target = surface(ctx.dll(), API, this)?;
    let clipper = target.clipper.ok_or(unsupported(API, DdrawCase::PrimaryWithoutClipper))?;
    let Kind::Clipper(Clipper { hwnd, device: _, rects: _ }) = kind(ctx.dll(), API, clipper)? else { return Err(state("主面のクリッパが無い")) };
    let hwnd = hwnd.ok_or(unsupported(API, DdrawCase::ClipperWithoutWindowToPrimary))?;
    let window = super::needs::window_of(ctx, hwnd).ok_or(unsupported(API, DdrawCase::ClipperDestroyedWindowToPrimary))?;
    if !window.visible {
        return Ok(());
    }
    if window.window != window.client {
        return Err(unsupported(API, DdrawCase::FramedWindowClipperToPrimary));
    }
    let client = window.client;
    let layout = window.layout().ok_or(state("ウィンドウの面の大きさ"))?;
    let (width, height) = (transfer.to.width().ok_or(state("転送先の幅"))?, transfer.to.height().ok_or(state("転送先の高さ"))?);
    let whole = Plane::packed(width, height, Format::Rgb32).ok_or(state("転送先の大きさ"))?;
    let origin = read_surface_band(ctx, API, source, transfer.from)?;
    let Some(part) = transfer.to.overlap(client) else { return Ok(()) };
    let face = Plane::packed(layout.width(), layout.height(), Format::Rgb32).ok_or(state("ウィンドウの面の大きさ"))?;
    super::needs::draw_on_window(ctx, hwnd, |surface| {
        // クライアント全体なら中間面への拡大と再転送を一回にまとめる。
        let direct = transfer.to == client && whole == face;
        surface.resize(host_len(face.bytes()), 0);
        let mut scratch = Vec::new();
        let region = if direct {
            None
        } else {
            let from = part.moved(transfer.to.left.checked_neg().ok_or(state("転送先の左"))?, transfer.to.top.checked_neg().ok_or(state("転送先の上"))?).ok_or(state("転送先の中の矩形"))?;
            let to = part.moved(client.left.checked_neg().ok_or(state("クライアントの左"))?, client.top.checked_neg().ok_or(state("クライアントの上"))?).ok_or(state("クライアントの中の矩形"))?;
            scratch.resize(host_len(whole.bytes()), 0);
            // キーで透ける画素には、今のウィンドウの色を残す。
            if transfer.key.is_some() {
                blit::copy(&mut scratch, whole, surface, face, Transfer { from: to, to: from, key: None }, None).ok_or(state("透過前の画素が読めない"))?;
            }
            Some(Transfer { from, to, key: None })
        };
        let scaled = if direct { &mut *surface } else { &mut scratch };
        let scale = Transfer { from: origin.rect, to: whole.bounds(), key: transfer.key };
        blit::copy(scaled, whole, &origin.bytes, origin.plane, scale, None).ok_or(state("確かめた転送ができない"))?;
        // ウィンドウの面は青・緑・赤・0 の並び。
        for pixel in scaled.as_chunks_mut::<4>().0 {
            let [_, _, _, unused] = pixel;
            *unused = 0;
        }
        if let Some(region) = region {
            blit::copy(surface, face, &scratch, whole, region, None).ok_or(state("確かめた転送ができない"))?;
        }
        Ok(())
    })
}

/// DDBLT_COLORFILL: 矩形を DDBLTFX の dwFillColor の生の値で塗る。
///
/// # 契約
/// - 拒む: 転送元がある、DDBLTFX が無いか違う大きさ、Lock した面、主面、面の画素に収まらない色、読み書きできない引数か画素なら `End`。空か面の外へ出る矩形は DDERR_INVALIDRECT
/// - 後: 矩形 (無ければ全体) を色の生の値で塗って DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数か帯を読むために借りるか、書く途中で止まる
/// - 順序: 帯を読んでから塗り、書き戻す
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, Option<Rect>, u32, u32) -> Result<Reply, End>)]
fn color_fill(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, to: Option<Rect>, source: u32, fx: u32) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    let target = surface(ctx.dll(), API, this)?;
    if source != 0 || fx == 0 {
        return Err(unsupported(API, DdrawCase::FillWithSourceOrWithoutFx));
    }
    if !target.locks.is_empty() {
        return Err(unsupported(API, DdrawCase::BltLockedSurface));
    }
    pixels_of(target, API)?;
    let mask = target.format().mask();
    let plane = target.plane;
    let BltFx { size, fill_color: color, .. } = BltFx::read(&read_in(ctx, API, fx, FX_LEN)?)?;
    if size != FX_LEN {
        return Err(unsupported(API, DdrawCase::BltFxWrongSize));
    }
    if color & !mask != 0 {
        return Err(unsupported(API, DdrawCase::FillColorOutsidePixel));
    }
    let to = to.unwrap_or(plane.bounds());
    // 実機: 面の外へ出る矩形と空の矩形は DDERR_INVALIDRECT (切り詰めない)。
    if !plane.contains(to) {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    let mut band = read_surface_band(ctx, API, this, to)?;
    blit::fill(&mut band.bytes, band.plane, band.rect, color).ok_or(state("確かめた塗りつぶしができない"))?;
    write_band(ctx, &band)?;
    Ok(Reply::Return(DD_OK))
}

/// Windows 実機 (CI 49718657378 の ddkey): 両方の旗が立つと DD_OK で、キーに一致する画素も写す。
/// kikizake の edge-fast-bothkeys はキー 0 と一致する元の画素を含まず、この違いを判別できない。
///
/// # 契約
/// - 前: 対応する旗だけ
/// - 拒む: 転送元だけを指定したがキーが無い、または宛先だけを指定したら DDERR_INVALIDPARAMS
/// - 後: 転送元だけを指定すればそのキー、無指定か両指定なら `None`
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, Option<u32>) -> Result<Option<u32>, u32>)]
pub(super) fn fast_key(flags: u32, source: Option<u32>) -> Result<Option<u32>, u32> {
    match flags & (DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) {
        DDBLTFAST_SRCCOLORKEY => source.map(Some).ok_or(DDERR_INVALIDPARAMS),
        DDBLTFAST_DESTCOLORKEY => Err(DDERR_INVALIDPARAMS),
        _ => Ok(None),
    }
}

/// # 契約
/// - 拒む: WAIT・SRCCOLORKEY・DESTCOLORKEY 以外のフラグ、Lock した面、主面、形式の違う面、読めない引数なら `End`。矩形が空か面の外なら DDERR_INVALIDRECT。次に `fast_key` に従い、キーが妥当でも宛先にクリッパがあれば DDERR_BLTFASTCANTCLIP
/// - 後: 転送元の矩形を (x, y) へ等倍で、キーを指せば色のキーを除いて写し、DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数か帯を読むために借りるか、書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn blt_fast(ctx: &mut Ctx<'_, '_, Ddraw>, (this, x, y, source, from, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::BltFast";
    if flags & !(DDBLTFAST_WAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) != 0 {
        return Err(unsupported(API, DdrawCase::OtherBltFastFlags));
    }
    let from = read_rect(ctx, API, from)?;
    let (target, origin) = pair(ctx.dll(), API, this, source)?;
    pixels_of(target, API)?;
    let clipped = target.clipper.is_some();
    if target.format() != origin.format() {
        // 異形式とクリッパの組み合わせには従来の戻り値を保つ。
        return if clipped { Ok(Reply::Return(DDERR_BLTFASTCANTCLIP)) } else { Err(unsupported(API, DdrawCase::BltFastMixedFormats)) };
    }
    // 同じ形式のシステムメモリ面では、矩形 → 色のキー → クリッパ (kikizake #669 の Windows 実測)。
    let from = from.unwrap_or(origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    let to = Rect::at(x, y, from.width().ok_or(state("転送元の幅"))?, from.height().ok_or(state("転送元の高さ"))?);
    // 実機: 面の外へ出る位置は DDERR_INVALIDRECT (切り詰めない)。
    let Some(to) = to.filter(|to| target.plane.contains(*to)) else { return Ok(Reply::Return(DDERR_INVALIDRECT)) };
    let key = match fast_key(flags, origin.key) {
        Ok(key) => key,
        Err(hr) => return Ok(Reply::Return(hr)),
    };
    if clipped {
        return Ok(Reply::Return(DDERR_BLTFASTCANTCLIP));
    }
    Ok(Reply::Return(copy(ctx, API, this, source, Transfer { from, to, key })?))
}

/// 色表の範囲 `first..first+count` の、PALETTEENTRY の位置。色数を超えるなら DDERR_INVALIDPARAMS を返す側に回す (実機の応答)。
///
/// # 契約
/// - 拒む: 0 以外のフラグか、空の範囲なら `End`
/// - 後: 色数に収まる範囲ならその範囲の位置、超えるなら DDERR_INVALIDPARAMS
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32, u32, u32, u32) -> Result<Result<core::ops::Range<usize>, u32>, End>)]
fn entry_range(api: &'static str, flags: u32, first: u32, count: u32, colors: u32) -> Result<Result<core::ops::Range<usize>, u32>, End> {
    if flags != 0 || count == 0 {
        return Err(unsupported(api, DdrawCase::OtherFlagsOrEmptyRange));
    }
    if first.checked_add(count).is_none_or(|end| end > colors) {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    let start = host_len(first);
    Ok(Ok(start..start.checked_add(host_len(count)).ok_or(state("色表の範囲"))?))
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
/// - 後: 範囲の PALETTEENTRY を書いて DD_OK。色数を超える範囲なら DDERR_INVALIDPARAMS
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_entries(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, base, count, entries): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::GetEntries";
    let count_colors = Palette::colors(palette_mut(ctx.dll_mut(), API, this)?.caps);
    let range = match entry_range(API, flags, base, count, count_colors)? {
        Ok(range) => range,
        Err(hr) => return Ok(Reply::Return(hr)),
    };
    let colors = palette_mut(ctx.dll_mut(), API, this)?.entries.get(range).ok_or(state("色表の範囲"))?.concat();
    write_out(ctx, API, entries, &colors)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 色表でないか、`entry_range` の拒む範囲か、読めない入力なら `End`
/// - 後: 範囲の PALETTEENTRY を入力の値にして DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入力を読むために借りる。色表は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_entries(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, start, count, entries): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::SetEntries";
    let count_colors = Palette::colors(palette_mut(ctx.dll_mut(), API, this)?.caps);
    let range = match entry_range(API, flags, start, count, count_colors)? {
        Ok(range) => range,
        Err(hr) => return Ok(Reply::Return(hr)),
    };
    palette_mut(ctx.dll_mut(), API, this)?;
    let bytes = read_in(ctx, API, entries, count.checked_mul(4).ok_or(state("色表の長さ"))?)?;
    let colors = bytes.as_chunks::<4>().0;
    palette_mut(ctx.dll_mut(), API, this)?.entries.get_mut(range).ok_or(state("色表の範囲"))?.copy_from_slice(colors);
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
        clipper_mut(ctx.dll_mut(), API, this)?.rects = None;
        return Ok(Reply::Return(DD_OK));
    }
    let size = read_word(ctx, API, list)?;
    let kind = read_word(ctx, API, list.checked_add(4).ok_or(state("リストの番地"))?)?;
    let count = read_word(ctx, API, list.checked_add(8).ok_or(state("リストの番地"))?)?;
    if size != 32 || kind != 1 {
        return Err(unsupported(API, DdrawCase::RegionDataWrongHeaderOrType));
    }
    let count = usize::try_from(count).map_err(|_| state("リストの矩形の数"))?;
    let mut rects = Vec::with_capacity(count);
    let mut at = list.checked_add(32).ok_or(state("リストの番地"))?;
    for _ in 0..count {
        let mut rect_word = || -> Result<i32, End> {
            let value = read_word(ctx, API, at)?.cast_signed();
            at = at.checked_add(4).ok_or(state("リストの番地"))?;
            Ok(value)
        };
        rects.push(Rect { left: rect_word()?, top: rect_word()?, right: rect_word()?, bottom: rect_word()? });
    }
    clipper_mut(ctx.dll_mut(), API, this)?.rects = Some(rects);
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
    retain(ctx, API, this)?;
    write_out(ctx, API, out, &this.to_le_bytes())?;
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
    retain(ctx, API, this)?;
    write_out(ctx, API, out, &this.to_le_bytes())?;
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
/// - 後: 出力が NULL なら大きさを、そうでなければ RGNDATA (頭の全体を囲む矩形は 0) を書いて DD_OK。矩形は決めたとおりの並び (実機: ddclip.golden の list)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_clip_list(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _rect, out, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetClipList";
    let Some(rects) = clipper_mut(ctx.dll_mut(), API, this)?.rects.clone() else {
        return Ok(Reply::Return(DDERR_NOCLIPLIST));
    };
    let needed = u32::try_from(rects.len()).map_err(|_| state("矩形の数"))?.checked_mul(16).and_then(|bytes| bytes.checked_add(32)).ok_or(state("リストの大きさ"))?;
    if out == 0 {
        write_out(ctx, API, size, &needed.to_le_bytes())?;
        return Ok(Reply::Return(DD_OK));
    }
    // 実機: 全体を囲む矩形には 0 を書く (ddclip.golden)。
    let bound = Rect { left: 0, top: 0, right: 0, bottom: 0 };
    let mut bytes = Vec::with_capacity(usize::try_from(needed).map_err(|_| state("リストの大きさ"))?);
    let push32 = |bytes: &mut Vec<u8>, value: u32| bytes.extend_from_slice(&value.to_le_bytes());
    let pushi = |bytes: &mut Vec<u8>, value: i32| bytes.extend_from_slice(&value.to_le_bytes());
    push32(&mut bytes, 32);
    push32(&mut bytes, 1);
    push32(&mut bytes, u32::try_from(rects.len()).map_err(|_| state("矩形の数"))?);
    push32(&mut bytes, needed.checked_sub(32).ok_or(state("矩形の大きさ"))?);
    pushi(&mut bytes, bound.left);
    pushi(&mut bytes, bound.top);
    pushi(&mut bytes, bound.right);
    pushi(&mut bytes, bound.bottom);
    for rect in &rects {
        pushi(&mut bytes, rect.left);
        pushi(&mut bytes, rect.top);
        pushi(&mut bytes, rect.right);
        pushi(&mut bytes, rect.bottom);
    }
    write_out(ctx, API, out, &bytes)?;
    write_out(ctx, API, size, &needed.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか書けない出力先なら `End`。クリッパを付けていなければ DDERR_NOCLIPPERATTACHED
/// - 後: 付けたクリッパの番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetClipper";
    let Some(clipper) = surface(ctx.dll(), API, this)?.clipper else {
        return Ok(Reply::Return(DDERR_NOCLIPPERATTACHED));
    };
    write_out(ctx, API, out, &clipper.to_le_bytes())?;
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
        Chain::None => Ok(None),
    }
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

/// # 契約
/// - 拒む: 面でない引数なら `End`
/// - 後: 深度の面を貼り付けられる面なら貼り付けて DD_OK (実機: d3d7zbuf.golden の attach)。
///   深度でない面を貼り付ける引数は拒む
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn add_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, attached): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::AddAttachedSurface";
    let is_z = surface(ctx.dll(), API, attached)?.zbuffer;
    if !is_z {
        return Err(unsupported(API, DdrawCase::AttachNonDepth));
    }
    // 深度の面の参照を増やせることと貼り付ける先が面であることを確かめてから、貼り付けて参照を増やす (拒むときは何も変えない)。
    let refs = retained(ctx.dll(), API, attached)?;
    surface_mut(ctx.dll_mut(), API, this)?.zbuf = Some(attached);
    set_refs(ctx.dll_mut(), attached, refs);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でない、読み書きできない引数なら `End`
/// - 後: 連鎖の面で DDSCAPS_FLIP を指定すれば、連鎖の次の面 (参照を増やす) を書いて DD_OK。
///   さもなければ 0 を書いて DDERR_NOTFOUND
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後や書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetAttachedSurface";
    let bytes = read_in(ctx, API, caps, 4)?;
    let wanted = u32::from_le_bytes(*bytes.first_chunk::<4>().ok_or(state("DDSCAPS の読み出し"))?);
    // 深度の面 — 貼り付けられた zbuffer を返す (d3d7zbuf)
    const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
    if wanted == DDSCAPS_ZBUFFER {
        if let Some(zbuf) = surface(ctx.dll(), API, this)?.zbuf {
            retain(ctx, API, zbuf)?;
            write_out(ctx, API, out, &zbuf.to_le_bytes())?;
            return Ok(Reply::Return(DD_OK));
        }
        write_out(ctx, API, out, &0u32.to_le_bytes())?;
        return Ok(Reply::Return(super::api::DDERR_NOTFOUND));
    }
    // 実機: 連鎖の面は DDSCAPS_FLIP で次の面を返す (先頭は最初の裏の面、最後の裏の面は先頭)。
    if wanted == super::DDSCAPS_FLIP && let Some(next) = chain_next(ctx, API, this)? {
        retain(ctx, API, next)?;
        write_out(ctx, API, out, &next.to_le_bytes())?;
        return Ok(Reply::Return(DD_OK));
    }
    write_out(ctx, API, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(super::api::DDERR_NOTFOUND))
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
            (backs, surface.device, surface.caps() & super::DDSCAPS_PRIMARYSURFACE != 0)
        }
        Chain::Back { .. } | Chain::None => return Ok(Reply::Return(DDERR_NOTFLIPPABLE)),
    };
    if primary && !device(ctx.dll(), API, owner)?.exclusive {
        return Ok(Reply::Return(DDERR_NOEXCLUSIVEMODE));
    }
    let ring = chain_ring(ctx, API, this)?;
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
        backings.push(surface(ctx.dll(), API, *addr)?.backing());
    }
    backings.rotate_left(steps);
    for (addr, backing) in ring.iter().zip(backings) {
        if let Some(object) = ctx.dll_mut().objects.get_mut(addr)
            && let Kind::Surface(surface) = &mut object.kind
        {
            surface.take_backing(backing);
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

/// # 契約
/// - 拒む: 面でない、主面 (画素を持たない)、書けない出力先なら `End`。オブジェクトが尽きれば `Limit`。
///   もう DC が開いていれば DDERR_DCALREADYCREATED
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
    // 実機: もう DC が開いていれば DDERR_DCALREADYCREATED (dddc.golden の dc-twice)。
    if current.dc.is_some() {
        return Ok(Reply::Return(DDERR_DCALREADYCREATED));
    }
    let plane = current.plane;
    let depth = match plane.format() {
        Format::Rgb32 => Depth::Rgb32,
        Format::Indexed8 => Depth::Indexed8,
        Format::Rgb565 => return Err(unsupported(API, DdrawCase::Dc16BitSurface)),
    };
    let layout = GdiLayout::borrowed(plane.width(), plane.height(), depth, plane.pitch()).ok_or(state("面の並び"))?;
    // 8 ビット: 付けた色表を写す。付けていない面の色の立方体は Windows の実機で測っていない。
    let colors = match (depth, current.palette) {
        (Depth::Indexed8, Some(palette)) => {
            let entries = &palette_mut(ctx.dll_mut(), API, palette)?.entries;
            entries.iter().map(|entry| quad_of(u32::from_le_bytes(*entry))).collect()
        }
        (Depth::Indexed8, None) => return Err(unsupported(API, DdrawCase::DcPaletteless8Bit)),
        (Depth::Rgb32 | Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Indexed1 | Depth::Indexed4, _) => Vec::new(),
    };
    let dib = Dib { bits: Va::new(pixels), mapped: plane.bytes(), layout, palette: colors };
    let dc = super::needs::surface_dc(ctx, dib)?;
    write_out(ctx, API, out, &dc.0.to_le_bytes())?;
    surface_mut(ctx.dll_mut(), API, this)?.dc = Some(dc.0);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`。DC を開いていなければ DDERR_NODC、開いていて違うハンドルなら DDERR_INVALIDPARAMS
/// - 後: DC を消して (画素のメモリは面のものなので解放しない) DD_OK
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn release_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hdc): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::ReleaseDC";
    let current = surface(ctx.dll(), API, this)?;
    // 実機 (dddc.golden): DC を開いていなければ DDERR_NODC、開いていて違うハンドルなら DDERR_INVALIDPARAMS。
    match current.dc {
        None => return Ok(Reply::Return(DDERR_NODC)),
        Some(dc) if dc != hdc => return Ok(Reply::Return(DDERR_INVALIDPARAMS)),
        Some(_) => {}
    }
    let Some(bitmap) = super::needs::dc_bitmap(ctx, Hgdi(hdc)) else {
        return Err(unsupported(API, DdrawCase::NotSurfaceDc));
    };
    surface_mut(ctx.dll_mut(), API, this)?;
    // ここから先は失敗しない (面と DC とビットマップは全て確かめた)。
    super::needs::drop_surface_dc(ctx, Hgdi(hdc), bitmap);
    if let Some(object) = ctx.dll_mut().objects.get_mut(&this)
        && let Kind::Surface(surface) = &mut object.kind
    {
        surface.dc = None;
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
const E_FAIL: u32 = 0x8000_4005;
/// IDirectDrawClipper の IID。
const IID_CLIPPER: [u8; 16] = super::api::guid(0x6C14_DB85, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
/// IDirectDrawPalette の IID。
const IID_PALETTE: [u8; 16] = super::api::guid(0x6C14_DB84, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
/// IUnknown の IID。
const IID_IUNKNOWN: [u8; 16] = super::api::guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;
const DDERR_NOTFOUND: u32 = 0x8876_00ff;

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
    let surface = surface(ctx.dll(), API, this)?;
    let format = surface.plane.format();
    let (bits, [red, green, blue]) = (format.bits(), format.mask_words());
    let mut pf = [0u8; 0x20];
    pf[0..4].copy_from_slice(&0x20u32.to_le_bytes());
    // 実機: 32 ビットの面でも flags は 0x40 (DDPF_RGB) だけ (ddsurfq.golden)。
    pf[4..8].copy_from_slice(&0x40u32.to_le_bytes());
    pf[0xc..0x10].copy_from_slice(&bits.to_le_bytes());
    pf[0x10..0x14].copy_from_slice(&red.to_le_bytes());
    pf[0x14..0x18].copy_from_slice(&green.to_le_bytes());
    pf[0x18..0x1c].copy_from_slice(&blue.to_le_bytes());
    write_out(ctx, API, out, &pf)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面の caps を書いて DD_OK — オフスクリーンのシステムメモリの面は 0x10004040 @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn surface_get_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetCaps";
    let surface = surface(ctx.dll(), API, this)?;
    // 実機: 作ったときの caps にビデオメモリ等の実態のビットが足される (ddsurfq.golden — 0x40 で作って 0x10004040)。
    let caps = if surface.texture { 0x1000u32 } else { 0x1000_4040u32 };
    write_out(ctx, API, out, &caps.to_le_bytes())?;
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
    Ok(Reply::Return(if surface.texture { E_INVALIDARG } else { DDERR_INVALIDOBJECT }))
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
/// - 後: 面を作った DirectDraw のオブジェクトを書いて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_dd_interface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetDDInterface";
    let device = surface(ctx.dll(), API, this)?.device;
    write_out(ctx, API, out, &device.to_le_bytes())?;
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
/// - 拒む: 面でなければ `End`
/// - 後: ユーザーのデータを鍵に貼り付けて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。面は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_private_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, key, data, size, _flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetPrivateData";
    surface(ctx.dll(), API, this)?;
    let key_bytes = read_guid(ctx, API, key)?;
    let bytes = read_in(ctx, API, data, size)?;
    surface_mut(ctx.dll_mut(), API, this)?.private_data.insert(key_bytes, bytes);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 鍵のデータを写して DD_OK。無ければ 0x887600ff @test(sake::guests ddsurfq::the_default_host_matches_windows)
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
    write_out(ctx, API, out, &bytes)?;
    write_out(ctx, API, size, &u32::try_from(bytes.len()).unwrap_or(0).to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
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
/// - 後: 実機どおり付けた面の無い面 (NULL 指定) でも DD_OK。深度の面があれば外す @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn delete_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _flags, attached): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::DeleteAttachedSurface";
    surface(ctx.dll(), API, this)?;
    if attached != 0 && surface(ctx.dll(), API, this)?.zbuf == Some(attached) {
        surface_mut(ctx.dll_mut(), API, this)?.zbuf = None;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり呼び返しが NULL なら E_INVALIDARG。付けた面が無ければ DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_attached_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _ctx, target): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumAttachedSurfaces";
    surface(ctx.dll(), API, this)?;
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if surface(ctx.dll(), API, this)?.zbuf.is_some() {
        return Err(unsupported(API, DdrawCase::EnumAttached));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: IID_IDirectDrawSurface7 なら自身の参照を増やして返し DD_OK、他は E_NOINTERFACE @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::QueryInterface";
    surface(ctx.dll(), API, this)?;
    // 実機: v7・v1 の面の IID なら自身を返す (ddver.golden の s-qi1/s-qi7 — 版をまたいでも同じ振る舞い)。
    // v2・v3・v4 の面の IID や未知なら E_NOINTERFACE (ddver.golden の s-qi2/3/4/qibog)。
    let wanted = read_in(ctx, API, iid, 16)?;
    const IID_IDIRECTDRAWSURFACE7: [u8; 16] = [0x80, 0x5a, 0x67, 0x06, 0x9b, 0x3b, 0xd2, 0x11, 0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b];
    const IID_IDIRECTDRAWSURFACE1: [u8; 16] = [0x81, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60];
    if wanted != IID_IDIRECTDRAWSURFACE7 && wanted != IID_IDIRECTDRAWSURFACE1 {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    retain(ctx, API, this)?;
    write_out(ctx, API, out, &this.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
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
