//! 面・色表・クリッパの方法: 記述、Lock と Unlock、色のキー、色表とクリッパを付けること、
//! 転送 (Blt・BltFast、塗りつぶし、主面への転送)、色表の色、クリッパのウィンドウ。

use super::api::*;
use super::blit::{self, Format, Plane, Rect, Transfer};
use super::desc::{BltFx, Caps2, ColorKey, Layout, PixelFormat, SurfaceDesc};
use super::{Chain, Clipper, Kind, Palette, Role, Surface};
use crate::win::gdi::surface::{Depth, Layout as GdiLayout, Quad};
use crate::win::gdi::{Bitmap as GdiBitmap, Dib, Hgdi, Object as GdiObject, Surface as GdiSurface};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::api::{At, unsupported};
use crate::win::user::{Hwnd, input::SCREEN};
use kome::Resource;

use crate::win::{Env, Reply, Windows, state};

/// 画面の並び (実機: 1024×768、行の幅 4096)。
///
/// # 契約
/// - 前: なし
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
/// - 前: なし
/// - 後: 面の大きさ・行の幅・形式・caps と、画素の番地 `pointer` を持つ DDSURFACEDESC2 のバイト列 (フラグは CAPS・HEIGHT・WIDTH・PITCH・PIXELFORMAT)
pub(super) fn describe(surface: &Surface, pointer: u32) -> Vec<u8> {
    let plane = surface.plane;
    let (flags, bits, masks) = match plane.format() {
        Format::Rgb32 => (DDPF_RGB, 32, [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0]),
        Format::Rgb565 => (DDPF_RGB, 16, [0xF800, 0x7E0, 0x1F, 0]),
        Format::Indexed8 => (DDPF_RGB | DDPF_PALETTEINDEXED8, 8, [0; 4]),
    };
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
/// - 前: なし
/// - 拒む: 面でないか、dwSize が DDSURFACEDESC2 でないか、読み書きできない記述なら `End`
/// - 後: 画素の番地を 0 にした面の記述を書いて DD_OK
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_surface_desc(win: &mut Windows, env: &mut Env<'_>, at: At, [this, desc]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetSurfaceDesc";
    surface(win, API, this)?;
    // 実機: 記述は 0x6c (v1 型) でも 0x7c でも通る — Lock と同じ (ddver.golden の s-getdesc)。
    let size = match read_word(win, env, at, API, desc)? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    if size != DESC_LEN && size != 0x6c {
        return Err(unsupported(API, "DDSURFACEDESC2・DDSURFACEDESC でない大きさ"));
    }
    let bytes = describe(surface(win, API, this)?, 0);
    let len = usize::try_from(size).map_err(|_| state("記述の大きさ"))?;
    let part = bytes.get(..len).ok_or(state("記述の大きさ"))?;
    if !write_out(win, env, API, desc, part)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: DirectDraw のオブジェクトなら (面でなくても) 失われないので DD_OK。他の DLL のオブジェクトはゴミが失われたと読めて DDERR_SURFACELOST
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn is_lost(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    // 実機 (membad プローブの comkind): 面でない DirectDraw のオブジェクト (本体など) を渡しても
    // 中身のゴミが失われていないと読めて 0。DirectSound のオブジェクトではゴミが失われたと読めて
    // DDERR_SURFACELOST (0x887601c2)。表示の形式を変えないので、面自体は失われない。
    match win.ddraw.objects.get(&this) {
        Some(_) => Ok(Reply::Return(DD_OK)),
        None => Ok(Reply::Return(0x8876_01c2)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 何もせず DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn restore(win: &mut Windows, _: &mut Env<'_>, _at: At, [this]: [u32; 1]) -> Result<Reply, End> {
    surface(win, "IDirectDrawSurface7::Restore", this)?;
    Ok(Reply::Return(DD_OK))
}

/// オフスクリーン面の画素の番地。
///
/// # 契約
/// - 前: なし
/// - 拒む: 主面なら `End` (直のアクセスは扱わない)
/// - 後: オフスクリーン面の画素の番地
/// - 失敗: 何も変えない
fn pixels_of(surface: &Surface, api: &'static str) -> Result<u32, End> {
    match surface.role {
        Role::PrimaryChain { pixels, reserved: _ } | Role::Offscreen { pixels, reserved: _, video: _ } => Ok(pixels),
        Role::Primary => Err(unsupported(api, "主面の画素への直のアクセス")),
    }
}

/// 矩形が重なるか (左上を含み右下を含まない)。
///
/// # 契約
/// - 前: なし
/// - 後: 共有する画素があれば真
/// - 失敗: 何も変えない
fn overlaps(a: Rect, b: Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// 面いっぱいの矩形。
///
/// # 契約
/// - 前: なし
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
    /// 読めない引数の例外の答え。
    Raise(Reply),
    /// ロックできた — v2 の並びの記述。
    Locked(Vec<u8>),
}

/// Lock の本体 — 大きさの検査と記述の書き込みは呼び出し側 (v1 は小さい記述)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 面でない、読めない矩形なら `End`。DDLOCK_WAIT・READONLY・WRITEONLY 以外のフラグか hEvent は `End`
/// - 後: 重なりや開いている DC があれば Error、ロックできれば記述を返し Lock の印を残す
/// - 変える: env, win
/// - 失敗: 変えうる env — 矩形を読むために借りる。Lock の印は失敗では残さない
pub(super) fn lock_core(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, this: u32, request: (u32, u32, u32)) -> Result<LockResult, End> {
    let (rect, flags, event) = request;
    let current = surface(win, api, this)?;
    let pixels = pixels_of(current, api)?;
    if event != 0 || flags & !(DDLOCK_WAIT | DDLOCK_READONLY | DDLOCK_WRITEONLY) != 0 {
        return Err(unsupported(api, "DDLOCK_WAIT・READONLY・WRITEONLY 以外のフラグか hEvent"));
    }
    // 実機: GetDC が開いている面の Lock は DDERR_SURFACEBUSY (dddc.golden の dc-lock)。
    if current.dc.is_some() {
        return Ok(LockResult::Error(DDERR_SURFACEBUSY));
    }
    let area = match read_rect(win, env, at, api, rect)? {
        Ok(area) => area,
        Err(reply) => return Ok(LockResult::Raise(reply)),
    };
    let current = surface(win, api, this)?;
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
    surface_mut(win, api, this)?.locks.push(held);
    Ok(LockResult::Locked(bytes))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない、主面、WAIT・READONLY・WRITEONLY 以外のフラグか hEvent、DDSURFACEDESC2 でない大きさ、読み書きできない引数なら `End`。空か面の外へ出る矩形は DDERR_INVALIDPARAMS。開いている DC か重なる Lock があれば DDERR_SURFACEBUSY
/// - 後: 矩形 (無ければ全体) の左上の画素の番地を持つ記述を書き、面の Lock に矩形を足して DD_OK。重ならない矩形は同時に Lock できる (ddlock.golden の tworects) @test(sake::ddlock ddlock::the_ddlock_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる。Lock は足さない
/// - 順序: 記述を書いてから Lock を足す
pub(super) fn lock(win: &mut Windows, env: &mut Env<'_>, at: At, [this, rect, desc, flags, event]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Lock";
    // 実機: 記述は 0x6c (v1 型) でも 0x7c でも通る — どちらの界面から呼んでも同じ
    // (ddver.golden の s-lock/s-lockother/s1-lock7c/s7-lock6c)。書き戻す大きさは入力に合わせる。
    let size = match read_word(win, env, at, API, desc)? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    if size != DESC_LEN && size != 0x6c {
        return Err(unsupported(API, "DDSURFACEDESC2・DDSURFACEDESC でない大きさ"));
    }
    match lock_core(win, env, at, API, this, (rect, flags, event))? {
        LockResult::Error(hr) => Ok(Reply::Return(hr)),
        LockResult::Raise(reply) => Ok(reply),
        LockResult::Locked(bytes) => {
            let len = usize::try_from(size).map_err(|_| state("記述の大きさ"))?;
            let part = bytes.get(..len).ok_or(state("記述の大きさ"))?;
            if !write_out(win, env, API, desc, part)? {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            Ok(Reply::Return(DD_OK))
        }
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でないか、読めない矩形なら `End`。Lock していなければ DDERR_NOTLOCKED。矩形がどの Lock にも合わなければ DDERR_NOTLOCKED
/// - 後: Lock の印を外して DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env — 矩形を読むために借りる。Lock の印は外さない
pub(super) fn unlock(win: &mut Windows, env: &mut Env<'_>, at: At, [this, rect]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Unlock";
    if surface(win, API, this)?.locks.is_empty() {
        return Ok(Reply::Return(DDERR_NOTLOCKED));
    }
    let area = match read_rect(win, env, at, API, rect)? {
        Ok(area) => area,
        Err(reply) => return Ok(reply),
    };
    let current = surface(win, API, this)?;
    match area {
        // 実機: NULL はどの Lock でも外す (ddlock.golden の unlockall)。全部外す。
        None => {
            surface_mut(win, API, this)?.locks.clear();
        }
        Some(area) => {
            // 面いっぱいの矩形は NULL で Lock した全体にも合う (unlockrectall)。
            let full = full_rect(&current.plane)?;
            let held = if area == full { full } else { area };
            let Some(at) = current.locks.iter().position(|lock| *lock == held) else {
                return Ok(Reply::Return(DDERR_NOTLOCKED));
            };
            surface_mut(win, API, this)?.locks.remove(at);
        }
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない、主面、DDCKEY_SRCBLT 以外か NULL のキー、範囲のキー、色に使わないビット (32 ビットなら上の 8 ビット) のあるキー、読めないキーなら `End`
/// - 後: 面の転送元の色のキーをその値にして DD_OK
/// - 変える: env, win.ddraw
/// - 失敗: 変えうる env — キーを読むために借りる。面は変えない
pub(super) fn set_color_key(win: &mut Windows, env: &mut Env<'_>, at: At, [this, flags, key]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetColorKey";
    let current = surface(win, API, this)?;
    pixels_of(current, API)?;
    // 実機: DDCKEY_DESTBLT は 0x887600dc を返す (ddkey.golden)。キーに NULL はキーを外して DD_OK (ddraw.golden の keynone)。
    if flags & DDCKEY_DESTBLT != 0 {
        return Ok(Reply::Return(DDERR_NOBLTHW));
    }
    if flags != DDCKEY_SRCBLT {
        return Err(unsupported(API, "DDCKEY_SRCBLT 以外の色のキー"));
    }
    if key == 0 {
        surface_mut(win, API, this)?.key = None;
        return Ok(Reply::Return(DD_OK));
    }
    let mask = current.format().mask();
    let key_bytes = match read_in(win, env, at, API, key, ColorKey::LEN)? {
        Ok(key_bytes) => key_bytes,
        Err(reply) => return Ok(reply),
    };
    let ColorKey { low, high } = ColorKey::read(&key_bytes)?;
    // 実機: 範囲のキー (low ≠ high) も DD_OK で受理される — テクスチャでは high を見ず
    // low との完全一致でだけ透ける (d3d7ckey.golden の keyrange・keylow)
    if low & !mask != 0 || (mask == u32::MAX && low >> 24 != 0) {
        return Err(unsupported(API, "色に使わないビットのある色のキー"));
    }
    let _ = high;
    surface_mut(win, API, this)?.key = Some(low);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DDCKEY_SRCBLT 以外か、面でないか、キーを決めていない面か、書けない出力先なら `End`
/// - 後: 低い値と高い値を共にキーにした DDCOLORKEY を書いて DD_OK
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_color_key(win: &mut Windows, env: &mut Env<'_>, _: At, [this, flags, key]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetColorKey";
    // 実機: 0 のフラグは DDERR_INVALIDPARAMS、キーを決めていなければ DDERR_NOCOLORKEY を返す (ddkey.golden)。
    if flags != DDCKEY_SRCBLT {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let Some(value) = surface(win, API, this)?.key else {
        return Ok(Reply::Return(DDERR_NOCOLORKEY));
    };
    if !write_out(win, env, API, key, &ColorKey { low: value, high: value }.bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない、8 ビットでない、もう色表を付けた面、NULL か色表でないハンドルなら `End`
/// - 後: 色表の参照を一つ増やして面に付け、DD_OK
/// - 変える: win.ddraw
/// - 失敗: 変えうる win.ddraw — 参照を増やした後で面が無いと分かる (内部の不変条件の違反)
/// - 順序: 参照を増やしてから面に付ける
pub(super) fn set_palette(win: &mut Windows, _: &mut Env<'_>, _: At, [this, palette]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetPalette";
    let current = surface(win, API, this)?;
    // 実機: 登録されていて色表でない引数は、面の形式に関わらず E_INVALIDARG (membad プローブの comarg.setpalette_dd)。
    if win.ddraw.objects.get(&palette).is_some_and(|object| !matches!(object.kind, Kind::Palette(_))) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if current.format() != Format::Indexed8 || current.palette.is_some() || palette == 0 {
        return Err(unsupported(API, "8 ビットの面でないか、色表を付けた面か、色表を外す呼び出し"));
    }
    palette_mut(win, API, palette)?;
    retain(win, API, palette)?;
    surface_mut(win, API, this)?.palette = Some(palette);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない、8 ビットでない面、書けない出力先なら `End`。色表が無ければ DDERR_NOPALETTEATTACHED
/// - 後: 色表の参照を一つ増やしてそのハンドルを書き、DD_OK
/// - 変える: env, win.ddraw
/// - 失敗: 変えうる env, win.ddraw — 参照を増やした後で書けずに止まる
/// - 順序: 参照を増やしてからハンドルを書く
pub(super) fn get_palette(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPalette";
    let current = surface(win, API, this)?;
    if current.format() != Format::Indexed8 {
        return Err(unsupported(API, "8 ビットでない面の色表"));
    }
    let Some(palette) = current.palette else { return Ok(Reply::Return(DDERR_NOPALETTEATTACHED)) };
    // 渡す色表は参照を一つ増やす (実機: 受け取った色表の Release が 2 を返す)。
    retain(win, API, palette)?;
    if !write_out(win, env, API, out, &palette.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でないか、クリッパでないハンドルなら `End`
/// - 後: クリッパを付け (参照を一つ増やし) て DD_OK。NULL なら外す。外れた前のクリッパの参照は一つ減る
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 参照を増やした後に前の参照を減らすところで失敗しうる
pub(super) fn set_clipper(win: &mut Windows, env: &mut Env<'_>, _at: At, [this, clipper]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetClipper";
    surface(win, API, this)?;
    // 実機: オフスクリーン面にも付けられる。NULL は外し、付け直しもできる (ddclip.golden)。
    // 種類の違うオブジェクト (DirectDraw 本体など) でも受け付けて DD_OK (membad プローブの comarg.setclipper_dd) —
    // 付けた後で使うときの挙動は測っていない。
    if clipper != 0
        && !win.ddraw.objects.contains_key(&clipper) {
            return Err(unsupported(API, "登録されていないクリッパ"));
        }
    let previous = surface(win, API, this)?.clipper;
    if clipper != 0 {
        retain(win, API, clipper)?;
    }
    if let Some(previous) = previous {
        drop_ref(win, env, previous)?;
    }
    surface_mut(win, API, this)?.clipper = if clipper == 0 { None } else { Some(clipper) };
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
/// - 前: なし
/// - 拒む: 主面、面の外の行、読めない画素なら `End`
/// - 後: 矩形の行の帯の番地・並び・帯の中へ動かした矩形と、その画素のバイト列
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_band(win: &Windows, env: &mut Env<'_>, api: &'static str, surface: &Surface, rect: Rect) -> Result<Band, End> {
    let pixels = pixels_of(surface, api)?;
    let top = u32::try_from(rect.top).map_err(|_| state("帯の上"))?;
    let bottom = u32::try_from(rect.bottom).map_err(|_| state("帯の下"))?;
    let (offset, plane) = surface.plane.band(top, bottom).ok_or(state("面の外の帯"))?;
    let addr = pixels.checked_add(offset).ok_or(state("帯の番地"))?;
    let mut bytes = vec![0u8; host_len(plane.bytes())];
    if env.mem(win.process, |mem| mem.read(Va::new(addr), &mut bytes))?.is_err() {
        return Err(state("面の画素を読めない"));
    }
    let shift = rect.top.checked_neg().ok_or(state("帯の上"))?;
    Ok(Band { addr, plane, rect: rect.moved(0, shift).ok_or(state("帯の中の矩形"))?, bytes })
}

/// # 契約
/// - 前: なし
/// - 拒む: 書けない画素なら `End`
/// - 後: 帯のバイト列をその番地へ書いた
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn write_band(win: &Windows, env: &mut Env<'_>, band: &Band) -> Result<(), End> {
    if env.mem(win.process, |mem| mem.write(Va::new(band.addr), &band.bytes))?.is_err() {
        return Err(state("面の画素へ書けない"));
    }
    Ok(())
}

/// 転送元と転送先の面の、Lock していないことと形式の確かめ。
///
/// # 契約
/// - 前: なし
/// - 拒む: どちらかが面でないか Lock しているなら `End`
/// - 後: 転送先と転送元の面 (同じ面もある。重なっても転送元は先に全て読むので正しく写る。実機: ddover.golden)
/// - 失敗: 何も変えない
fn pair<'a>(win: &'a Windows, api: &'static str, this: u32, source: u32) -> Result<(&'a Surface, &'a Surface), End> {
    let target = surface(win, api, this)?;
    let from = surface(win, api, source)?;
    if !target.locks.is_empty() || !from.locks.is_empty() {
        return Err(unsupported(api, "Lock した面への転送か、Lock した面からの転送"));
    }
    Ok((target, from))
}

/// # 契約
/// - 前: なし
/// - 拒む: WAIT・COLORFILL 以外のフラグ、DDBLTFX を伴う転送、Lock した面、32 ビットから 8 ビット、空か面の外の矩形、読めない引数なら `End`。8 ビットから 32 ビットは E_NOTIMPL。塗りつぶしは `color_fill` に従う
/// - 後: 主面ならクリッパのウィンドウへ、オフスクリーンなら面へ、転送元の矩形を `scale_index` の規則で写して DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 引数を読むために借りるか、書く途中で止まる
pub(super) fn blt(win: &mut Windows, env: &mut Env<'_>, at: At, [this, dest, source, from, flags, fx]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    if flags & !(DDBLT_WAIT | DDBLT_COLORFILL | DDBLT_KEYSRC | DDBLT_KEYDEST) != 0 {
        return Err(unsupported(API, "DDBLT_WAIT・COLORFILL・KEYSRC・KEYDEST 以外のフラグ"));
    }
    // 実機: 宛先のキーは SetColorKey が 0x887600dc で拒むので決まらず、転送は DDERR_INVALIDPARAMS (ddkey.golden)。
    if flags & DDBLT_KEYDEST != 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let to = match read_rect(win, env, at, API, dest)? {
        Ok(to) => to,
        Err(reply) => return Ok(reply),
    };
    if flags & DDBLT_COLORFILL != 0 {
        return color_fill(win, env, at, this, to, source, fx);
    }
    if fx != 0 {
        return Err(unsupported(API, "DDBLTFX を伴う転送"));
    }
    let from = match read_rect(win, env, at, API, from)? {
        Ok(from) => from,
        Err(reply) => return Ok(reply),
    };
    // 実機: 面でない転送元 (NULL でも DirectDraw のオブジェクトでも) は E_INVALIDARG (membad プローブの comarg.blt_null/blt_dd)。
    if !matches!(win.ddraw.objects.get(&source).map(|object| &object.kind), Some(Kind::Surface(_))) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let (target, origin) = pair(win, API, this, source)?;
    // 実機: GetDC が開いている面の Blt は転送元でも転送先でも DDERR_SURFACEBUSY (dddc.golden の dc-blt)。
    if target.dc.is_some() || origin.dc.is_some() {
        return Ok(Reply::Return(DDERR_SURFACEBUSY));
    }
    match (target.format(), origin.format()) {
        (Format::Rgb32, Format::Rgb32) | (Format::Rgb565, Format::Rgb565) | (Format::Indexed8, Format::Indexed8) => {}
        // 実機: 8 ビットの面から 32 ビットの面への Blt は E_NOTIMPL。
        (Format::Rgb32, Format::Indexed8) => return Ok(Reply::Return(E_NOTIMPL)),
        (Format::Indexed8, Format::Rgb32) => return Err(unsupported(API, "32 ビットの面から 8 ビットの面への転送")),
        _other => return Err(unsupported(API, "16 ビットの面と違う形式の面の間の転送")),
    }
    let from = from.unwrap_or(origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Err(unsupported(API, "空か面の外へ出る転送元の矩形"));
    }
    let to = to.unwrap_or(target.plane.bounds());
    if !target.plane.contains(to) {
        return Err(unsupported(API, "空か面の外へ出る転送先の矩形"));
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
        Role::Primary => to_primary(win, env, this, source, transfer)?,
        Role::PrimaryChain { .. } | Role::Offscreen { .. } => return Ok(Reply::Return(copy(win, env, API, this, source, transfer)?)),
    }
    Ok(Reply::Return(DD_OK))
}

/// オフスクリーン面からオフスクリーン面への転送。
///
/// # 契約
/// - 前: なし
/// - 拒む: 面でない、主面、読み書きできない画素、上の 8 ビットが 0 でない画素の色のキーでの転送なら `End`
/// - 後: 転送先の帯を読み、転送元の帯を色のキーを除いて写して書き戻した
/// - 変える: env
/// - 失敗: 変えうる env — 帯を読むために借りるか、書く途中で止まる
/// - 順序: 両方の帯を読んでから写し、最後に書き戻す
pub(super) fn copy(win: &mut Windows, env: &mut Env<'_>, api: &'static str, this: u32, source: u32, transfer: Transfer) -> Result<u32, End> {
    // 実機: クリッパを付けた面への転送は矩形の中だけを写す。リストを決めていなければ DDERR_NOCLIPLIST (ddclip.golden の empty)。
    let clip = match surface(win, api, this)?.clipper {
        None => None,
        Some(clipper) => match &clipper_mut(win, api, clipper)?.rects {
            None => return Ok(DDERR_NOCLIPLIST),
            Some(rects) => Some(rects.clone()),
        },
    };
    let origin = read_band(win, env, api, surface(win, api, source)?, transfer.from)?;
    let mut target = read_band(win, env, api, surface(win, api, this)?, transfer.to)?;
    if transfer.key.is_some() && blit::has_high_bits(&origin.bytes, origin.plane, origin.rect) {
        return Err(unsupported(api, "上の 8 ビットが 0 でない画素の色のキーでの転送"));
    }
    let moved = Transfer { from: origin.rect, to: target.rect, key: transfer.key };
    blit::copy(&mut target.bytes, target.plane, &origin.bytes, origin.plane, moved, clip.as_deref()).ok_or(state("確かめた転送ができない"))?;
    write_band(win, env, &target)?;
    Ok(DD_OK)
}

/// 主面への転送: 付けたクリッパのウィンドウのクライアントの面へ書き、ホストへ見せる。ウィンドウが
/// 見えていなければ、見える部分が無いので何も書かない。
///
/// # 契約
/// - 前: なし
/// - 拒む: クリッパの無い主面、ウィンドウを決めていないか壊したウィンドウのクリッパ、枠のあるウィンドウ、読めない転送元なら `End`
/// - 後: ウィンドウが見えていなければ何もしない。キーの画素は元の色を保つ。見えていれば、転送先の大きさへ写して 4 バイト目を 0 にし、クライアントに重なる部分をウィンドウの面へ書いて、描いた印を付けホストへ見せる
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 転送元を読むために借りるか、ウィンドウを書き換えられる形で借りた後で止まる
/// - 順序: 写してからウィンドウの面へ書き、描いた印を付けてからホストへ見せる
fn to_primary(win: &mut Windows, env: &mut Env<'_>, this: u32, source: u32, transfer: Transfer) -> Result<(), End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    let target = surface(win, API, this)?;
    let clipper = target.clipper.ok_or(unsupported(API, "クリッパの無い主面への転送"))?;
    let Kind::Clipper(Clipper { hwnd, device: _, rects: _ }) = kind(win, API, clipper)? else { return Err(state("主面のクリッパが無い")) };
    let hwnd = hwnd.ok_or(unsupported(API, "ウィンドウを決めていないクリッパの主面への転送"))?;
    let window = win.user.window(hwnd.0).ok_or(unsupported(API, "壊したウィンドウのクリッパの主面への転送"))?;
    if !window.visible {
        return Ok(());
    }
    if window.window != window.client {
        return Err(unsupported(API, "枠のあるウィンドウのクリッパの主面への転送"));
    }
    let client = window.client;
    let client = Rect { left: client.left, top: client.top, right: client.right, bottom: client.bottom };
    let (width, height) = (transfer.to.width().ok_or(state("転送先の幅"))?, transfer.to.height().ok_or(state("転送先の高さ"))?);
    let whole = Plane::packed(width, height, Format::Rgb32).ok_or(state("転送先の大きさ"))?;
    let origin = read_band(win, env, API, surface(win, API, source)?, transfer.from)?;
    let Some(part) = transfer.to.intersect(client) else { return Ok(()) };
    let layout = window.layout().ok_or(state("ウィンドウの面の大きさ"))?;
    let face = Plane::packed(layout.width(), layout.height(), Format::Rgb32).ok_or(state("ウィンドウの面の大きさ"))?;
    let window = win.user.windows.get_mut(&hwnd).ok_or(state("クリッパのウィンドウが無い"))?;
    // クライアント全体なら中間面への拡大と再転送を一回にまとめる。
    let direct = transfer.to == client && whole == face;
    window.surface.resize(host_len(face.bytes()), 0);
    let mut scratch = Vec::new();
    let region = if direct {
        None
    } else {
        let from = part.moved(transfer.to.left.checked_neg().ok_or(state("転送先の左"))?, transfer.to.top.checked_neg().ok_or(state("転送先の上"))?).ok_or(state("転送先の中の矩形"))?;
        let to = part.moved(client.left.checked_neg().ok_or(state("クライアントの左"))?, client.top.checked_neg().ok_or(state("クライアントの上"))?).ok_or(state("クライアントの中の矩形"))?;
        scratch.resize(host_len(whole.bytes()), 0);
        // キーで透ける画素には、今のウィンドウの色を残す。
        if transfer.key.is_some() {
            blit::copy(&mut scratch, whole, &window.surface, face, Transfer { from: to, to: from, key: None }, None).ok_or(state("透過前の画素が読めない"))?;
        }
        Some(Transfer { from, to, key: None })
    };
    let scaled = if direct { &mut window.surface } else { &mut scratch };
    let scale = Transfer { from: origin.rect, to: whole.bounds(), key: transfer.key };
    blit::copy(scaled, whole, &origin.bytes, origin.plane, scale, None).ok_or(state("確かめた転送ができない"))?;
    // ウィンドウの面は青・緑・赤・0 の並び。
    for pixel in scaled.as_chunks_mut::<4>().0 {
        let [_, _, _, unused] = pixel;
        *unused = 0;
    }
    if let Some(region) = region {
        blit::copy(&mut window.surface, face, &scratch, whole, region, None).ok_or(state("確かめた転送ができない"))?;
    }
    window.drawn = true;
    crate::win::user::paint::present(win, env, hwnd);
    Ok(())
}

/// DDBLT_COLORFILL: 矩形を DDBLTFX の dwFillColor の生の値で塗る。
///
/// # 契約
/// - 前: なし
/// - 拒む: 転送元がある、DDBLTFX が無いか違う大きさ、Lock した面、主面、面の画素に収まらない色、読み書きできない引数か画素なら `End`。空か面の外へ出る矩形は DDERR_INVALIDRECT
/// - 後: 矩形 (無ければ全体) を色の生の値で塗って DD_OK
/// - 変える: env
/// - 失敗: 変えうる env — 引数か帯を読むために借りるか、書く途中で止まる
/// - 順序: 帯を読んでから塗り、書き戻す
fn color_fill(win: &mut Windows, env: &mut Env<'_>, at: At, this: u32, to: Option<Rect>, source: u32, fx: u32) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    let target = surface(win, API, this)?;
    if source != 0 || fx == 0 {
        return Err(unsupported(API, "転送元のある塗りつぶしか、DDBLTFX の無い塗りつぶし"));
    }
    if !target.locks.is_empty() {
        return Err(unsupported(API, "Lock した面への転送か、Lock した面からの転送"));
    }
    pixels_of(target, API)?;
    let mask = target.format().mask();
    let plane = target.plane;
    let fx_bytes = match read_in(win, env, at, API, fx, FX_LEN)? {
        Ok(fx_bytes) => fx_bytes,
        Err(reply) => return Ok(reply),
    };
    let BltFx { size, fill_color: color, .. } = BltFx::read(&fx_bytes)?;
    if size != FX_LEN {
        return Err(unsupported(API, "DDBLTFX でない大きさ"));
    }
    if color & !mask != 0 {
        return Err(unsupported(API, "面の画素に収まらない塗りの色"));
    }
    let to = to.unwrap_or(plane.bounds());
    // 実機: 面の外へ出る矩形と空の矩形は DDERR_INVALIDRECT (切り詰めない)。
    if !plane.contains(to) {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    let mut band = read_band(win, env, API, surface(win, API, this)?, to)?;
    blit::fill(&mut band.bytes, band.plane, band.rect, color).ok_or(state("確かめた塗りつぶしができない"))?;
    write_band(win, env, &band)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: WAIT・SRCCOLORKEY 以外のフラグ、同じ面か Lock した面、主面、形式の違う面、空か面の外の転送元、キーを決めていない転送元、読めない引数なら `End`。転送先が面の外へ出れば DDERR_INVALIDRECT
/// - 後: 転送元の矩形を (x, y) へ等倍で、キーを指せば色のキーを除いて写し、DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env — 引数か帯を読むために借りるか、書く途中で止まる
pub(super) fn blt_fast(win: &mut Windows, env: &mut Env<'_>, at: At, [this, x, y, source, from, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::BltFast";
    // 実機: 面でない this は確かめずに内部の欄を読もうとして access violation (membad プローブの
    // comsurf.s07_null — NULL の this でも潰れる)。読み出しそのものを真似れば読めない番地は自然に同じ例外になる。
    if !win.ddraw.objects.contains_key(&this) || !matches!(win.ddraw.objects.get(&this).map(|object| &object.kind), Some(Kind::Surface(_))) {
        return chain_crash(win, env, at, API, this.wrapping_add(4));
    }
    if flags & !(DDBLTFAST_WAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) != 0 {
        return Err(unsupported(API, "DDBLTFAST_WAIT・SRCCOLORKEY・DESTCOLORKEY 以外のフラグ"));
    }
    // 実機: 宛先のキーは決められないので、DDBLTFAST_DESTCOLORKEY は DDERR_INVALIDPARAMS (ddraw.golden の fastdestkey)。
    if flags & DDBLTFAST_DESTCOLORKEY != 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let from = match read_rect(win, env, at, API, from)? {
        Ok(from) => from,
        Err(reply) => return Ok(reply),
    };
    // 実機: NULL の転送元は面の内部 (NULL+4) を読もうとして access violation (membad プローブの comarg.bltfast_null)。
    // 読み出しそのものを真似れば、読めない番地は自然に同じ例外になる。
    if source == 0 {
        match read_in(win, env, at, API, 4, 4)? {
            Ok(_) => return Err(unsupported(API, "NULL+4 の読める転送元")),
            Err(reply) => return Ok(reply),
        }
    }
    // 実機: 面でないオブジェクトの転送元は、面の内部の欄を指し子として辿って access violation
    // (membad プローブの comarg.bltfast_dd)。欄を読んでその先を読む連鎖を真似る — 中身が違うので辿った先で潰れる。
    if win.ddraw.objects.contains_key(&source)
        && !matches!(win.ddraw.objects.get(&source).map(|object| &object.kind), Some(Kind::Surface(_)))
    {
        match read_in(win, env, at, API, source.wrapping_add(4), 4)? {
            Ok(field) => {
                let next = u32::from_le_bytes(*field.first_chunk::<4>().ok_or(crate::win::state("面の内部の欄の読み出し"))?);
                match read_in(win, env, at, API, next, 4)? {
                    Ok(_) => return Err(unsupported(API, "種類の違う DirectDraw のオブジェクト")),
                    Err(reply) => return Ok(reply),
                }
            }
            Err(reply) => return Ok(reply),
        }
    }
    let (target, origin) = pair(win, API, this, source)?;
    pixels_of(target, API)?;
    // 実機: クリッパを付けた面への BltFast は DDERR_BLTFASTCANTCLIP で失敗し何も書かない (ddclip.golden の fast.clipped)。
    if target.clipper.is_some() {
        return Ok(Reply::Return(DDERR_BLTFASTCANTCLIP));
    }
    if target.format() != origin.format() {
        return Err(unsupported(API, "形式の違う面の間の BltFast"));
    }
    let from = from.unwrap_or(origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Err(unsupported(API, "空か面の外へ出る転送元の矩形"));
    }
    let key = if flags & DDBLTFAST_SRCCOLORKEY == 0 {
        None
    } else {
        Some(origin.key.ok_or(unsupported(API, "色のキーを決めていない転送元"))?)
    };
    let to = Rect::at(x, y, from.width().ok_or(state("転送元の幅"))?, from.height().ok_or(state("転送元の高さ"))?);
    // 実機: 面の外へ出る位置は DDERR_INVALIDRECT (切り詰めない)。
    let Some(to) = to.filter(|to| target.plane.contains(*to)) else { return Ok(Reply::Return(DDERR_INVALIDRECT)) };
    Ok(Reply::Return(copy(win, env, API, this, source, Transfer { from, to, key })?))
}

/// 色表の範囲 `first..first+count` の、PALETTEENTRY の位置。色数を超えるなら DDERR_INVALIDPARAMS を返す側に回す (実機の応答)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 0 以外のフラグか、空の範囲なら `End`
/// - 後: 色数に収まる範囲ならその範囲の位置、超えるなら DDERR_INVALIDPARAMS
/// - 失敗: 何も変えない
fn entry_range(api: &'static str, flags: u32, first: u32, count: u32, colors: u32) -> Result<Result<core::ops::Range<usize>, u32>, End> {
    if flags != 0 || count == 0 {
        return Err(unsupported(api, "0 以外のフラグか、空の範囲"));
    }
    if first.checked_add(count).is_none_or(|end| end > colors) {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    let start = host_len(first);
    Ok(Ok(start..start.checked_add(host_len(count)).ok_or(state("色表の範囲"))?))
}

/// # 契約
/// - 前: なし
/// - 拒む: 色表でないか、書けない出力先なら `End`
/// - 後: 作ったときの DDPCAPS_* を書いて DD_OK
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_caps(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::GetCaps";
    let caps = palette_mut(win, API, this)?.caps;
    if !write_out(win, env, API, out, &caps.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 色表でないか、`entry_range` の拒む範囲か、書けない出力先なら `End`
/// - 後: 範囲の PALETTEENTRY を書いて DD_OK。色数を超える範囲なら DDERR_INVALIDPARAMS
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_entries(win: &mut Windows, env: &mut Env<'_>, _: At, [this, flags, base, count, entries]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::GetEntries";
    let count_colors = Palette::colors(palette_mut(win, API, this)?.caps);
    let range = match entry_range(API, flags, base, count, count_colors)? {
        Ok(range) => range,
        Err(hr) => return Ok(Reply::Return(hr)),
    };
    let colors = palette_mut(win, API, this)?.entries.get(range).ok_or(state("色表の範囲"))?.concat();
    if !write_out(win, env, API, entries, &colors)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 色表でないか、`entry_range` の拒む範囲か、読めない入力なら `End`
/// - 後: 範囲の PALETTEENTRY を入力の値にして DD_OK
/// - 変える: env, win.ddraw
/// - 失敗: 変えうる env — 入力を読むために借りる。色表は変えない
pub(super) fn set_entries(win: &mut Windows, env: &mut Env<'_>, at: At, [this, flags, start, count, entries]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::SetEntries";
    let count_colors = Palette::colors(palette_mut(win, API, this)?.caps);
    let range = match entry_range(API, flags, start, count, count_colors)? {
        Ok(range) => range,
        Err(hr) => return Ok(Reply::Return(hr)),
    };
    palette_mut(win, API, this)?;
    let bytes = match read_in(win, env, at, API, entries, count.checked_mul(4).ok_or(state("色表の長さ"))?)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let colors = bytes.as_chunks::<4>().0;
    palette_mut(win, API, this)?.entries.get_mut(range).ok_or(state("色表の範囲"))?.copy_from_slice(colors);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: クリッパでないか、書けない出力先なら `End`
/// - 後: クリッパのウィンドウ (決めていなければ NULL) を書いて DD_OK
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_hwnd(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetHWnd";
    // 実機: ウィンドウを決めていなければ NULL を書いて DD_OK。
    let hwnd = clipper_mut(win, API, this)?.hwnd.map_or(0, |hwnd| hwnd.0);
    if !write_out(win, env, API, out, &hwnd.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 0 以外のフラグ、ウィンドウでない hWnd、クリッパでないハンドルなら `End`
/// - 後: クリッパのウィンドウをそれにして DD_OK
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn set_hwnd(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags, hwnd]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::SetHWnd";
    if flags != 0 || win.user.window(hwnd).is_none() {
        return Err(unsupported(API, "0 以外のフラグか、ウィンドウでない hWnd"));
    }
    clipper_mut(win, API, this)?.hwnd = Some(Hwnd(hwnd));
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 0 以外のフラグ、RGNDATAHEADER でない大きさ・RECTANGLES でない種類、読めないリストなら `End`
/// - 後: クリッパの矩形をリストのものにして DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
pub(super) fn set_clip_list(win: &mut Windows, env: &mut Env<'_>, at: At, [this, list, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::SetClipList";
    if flags != 0 {
        return Err(unsupported(API, "0 以外のフラグ"));
    }
    // 実機: NULL のリストは DD_OK (ddobj.golden の clip-setlist) — リストを外す。
    if list == 0 {
        clipper_mut(win, API, this)?.rects = None;
        return Ok(Reply::Return(DD_OK));
    }
    let size = match read_word(win, env, at, API, list)? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    let kind = match read_word(win, env, at, API, list.checked_add(4).ok_or(state("リストの番地"))?)? {
        Ok(kind) => kind,
        Err(reply) => return Ok(reply),
    };
    let count = match read_word(win, env, at, API, list.checked_add(8).ok_or(state("リストの番地"))?)? {
        Ok(count) => count,
        Err(reply) => return Ok(reply),
    };
    if size != 32 || kind != 1 {
        return Err(unsupported(API, "RGNDATAHEADER でない大きさか RECTANGLES でない種類のリスト"));
    }
    let count = usize::try_from(count).map_err(|_| state("リストの矩形の数"))?;
    let mut rects = Vec::with_capacity(count);
    let mut addr = list.checked_add(32).ok_or(state("リストの番地"))?;
    for _ in 0..count {
        let mut rect_word = |win: &Windows, env: &mut Env<'_>, at: At| -> Result<Result<i32, Reply>, End> {
            let value = match read_word(win, env, at, API, addr)? {
                Ok(value) => value,
                Err(reply) => return Ok(Err(reply)),
            };
            addr = addr.checked_add(4).ok_or(state("リストの番地"))?;
            Ok(Ok(value.cast_signed()))
        };
        let (left, top, right, bottom) = (rect_word(win, env, at)?, rect_word(win, env, at)?, rect_word(win, env, at)?, rect_word(win, env, at)?);
        let (left, top, right, bottom) = match (left, top, right, bottom) {
            (Ok(left), Ok(top), Ok(right), Ok(bottom)) => (left, top, right, bottom),
            (Err(reply), _, _, _) | (_, Err(reply), _, _) | (_, _, Err(reply), _) | (_, _, _, Err(reply)) => return Ok(reply),
        };
        rects.push(Rect { left, top, right, bottom });
    }
    clipper_mut(win, API, this)?.rects = Some(rects);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: クリッパでない、読めない IID か書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。IDirectDrawClipper か IUnknown なら参照を増やして自らを返し DD_OK、
///   他は E_NOINTERFACE @test(sake::ddobj ddobj::the_ddobj_scenario_matches_windows)
/// - 変える: win.ddraw, env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn query_interface_clipper(win: &mut Windows, env: &mut Env<'_>, at: At, [this, iid, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::QueryInterface";
    clipper_mut(win, API, this)?;
    // 実機: NULL の出力先は E_INVALIDARG (ddobj.golden の clip-qi-null)。
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = match read_in(win, env, at, API, iid, 16)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    if wanted != IID_CLIPPER && wanted != IID_IUNKNOWN {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    retain(win, API, this)?;
    if !write_out(win, env, API, out, &this.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: クリッパでなければ `End`
/// - 後: 作ってあるクリッパなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::ddobj ddobj::the_ddobj_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn initialize_clipper(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _dd, _flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::Initialize";
    clipper_mut(win, API, this)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の clip-init-null/dd)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 前: なし
/// - 拒む: クリッパでない、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。1 を書いて DD_OK (実機: リストの無い新しいクリッパでも 1 — ddobj.golden) @test(sake::ddobj ddobj::the_ddobj_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書くために借りる
pub(super) fn is_clip_list_changed(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::IsClipListChanged";
    clipper_mut(win, API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !write_out(win, env, API, out, &1u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: パレットでない、読めない IID か書けない出力先なら `End`
/// - 後: IDirectDrawPalette か IUnknown なら参照を増やして自らを返し DD_OK、他は E_FAIL
///   (実機の癖 — E_NOINTERFACE でない。正しい IID に NULL の出力先は実機でクラッシュするので測っていない) @test(sake::ddobj ddobj::the_ddobj_scenario_matches_windows)
/// - 変える: win.ddraw, env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn query_interface_palette(win: &mut Windows, env: &mut Env<'_>, at: At, [this, iid, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::QueryInterface";
    palette_mut(win, API, this)?;
    let wanted = match read_in(win, env, at, API, iid, 16)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    // 実機: 知らない IID は E_NOINTERFACE でなく E_FAIL (ddobj.golden の pal-qi-bogus)。
    if wanted != IID_PALETTE && wanted != IID_IUNKNOWN {
        return Ok(Reply::Return(E_FAIL));
    }
    retain(win, API, this)?;
    if !write_out(win, env, API, out, &this.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: パレットでなければ `End`
/// - 後: 作ってあるパレットなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::ddobj ddobj::the_ddobj_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn initialize_palette(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _dd, _flags, _entries]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::Initialize";
    palette_mut(win, API, this)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の pal-init-null)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 前: なし
/// - 拒む: 書けない出力先なら `End`。リストを決めていなければ DDERR_NOCLIPLIST
/// - 後: 出力が NULL なら大きさを、そうでなければ RGNDATA (頭の全体を囲む矩形は 0) を書いて DD_OK。矩形は決めたとおりの並び (実機: ddclip.golden の list)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_clip_list(win: &mut Windows, env: &mut Env<'_>, _: At, [this, _rect, out, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetClipList";
    let Some(rects) = clipper_mut(win, API, this)?.rects.clone() else {
        return Ok(Reply::Return(DDERR_NOCLIPLIST));
    };
    let needed = u32::try_from(rects.len()).map_err(|_| state("矩形の数"))?.checked_mul(16).and_then(|bytes| bytes.checked_add(32)).ok_or(state("リストの大きさ"))?;
    if out == 0 {
        if !write_out(win, env, API, size, &needed.to_le_bytes())? {
            return Ok(Reply::Return(E_INVALIDARG));
        }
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
    if !write_out(win, env, API, out, &bytes)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !write_out(win, env, API, size, &needed.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でないか書けない出力先なら `End`。クリッパを付けていなければ DDERR_NOCLIPPERATTACHED
/// - 後: 付けたクリッパの番地を書いて DD_OK
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_clipper(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetClipper";
    let Some(clipper) = surface(win, API, this)?.clipper else {
        return Ok(Reply::Return(DDERR_NOCLIPPERATTACHED));
    };
    if !write_out(win, env, API, out, &clipper.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// 連鎖の次の面 (連鎖でなければ `None`)。
///
/// # 契約
/// - 前: `this` は面
/// - 拒む: 面でなければ `End`
/// - 後: 連鎖の次の面の番地 (連鎖でなければ `None`)
/// - 失敗: 何も変えない
fn chain_next(win: &Windows, api: &'static str, this: u32) -> Result<Option<u32>, End> {
    match surface(win, api, this)?.chain {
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
pub(super) fn chain_ring(win: &Windows, api: &'static str, front: u32) -> Result<Vec<u32>, End> {
    let mut ring = vec![front];
    let mut at = chain_next(win, api, front)?;
    while let Some(addr) = at {
        if addr == front || ring.len() >= 64 {
            break;
        }
        ring.push(addr);
        at = chain_next(win, api, addr)?;
    }
    Ok(ring)
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない引数なら `End`
/// - 後: 深度の面を貼り付けられる面なら貼り付けて DD_OK (実機: d3d7zbuf.golden の attach)。
///   深度でない面を貼り付ける引数は拒む
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn add_attached_surface(win: &mut Windows, _: &mut Env<'_>, _: At, [this, attached]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::AddAttachedSurface";
    // 実機 (membad プローブの comarg): NULL の引数は E_INVALIDARG。0 でない登録の無い引数は
    // 面でないものとして 0x8876000a (attach_zeros — 読める空のメモリでも面として読めない)。
    if attached == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !win.ddraw.objects.contains_key(&attached) {
        return Ok(Reply::Return(0x8876_000a));
    }
    // 実機: 登録されていて面でない引数は 0x8876000a (membad プローブの comarg.attach_dd)。
    if win.ddraw.objects.get(&attached).is_some_and(|object| !matches!(object.kind, Kind::Surface(_))) {
        return Ok(Reply::Return(0x8876_000a));
    }
    // 実機: 深度でない面の貼り付けは DDERR_CANNOTATTACHSURFACE (0x8876000a) で graceful に失敗する
    // (membad プローブの comsig.attach_control — 有効な面同士でも)。
    let is_z = surface(win, API, attached)?.zbuffer;
    if !is_z {
        return Ok(Reply::Return(0x8876_000a));
    }
    surface_mut(win, API, this)?.zbuf = Some(attached);
    let _ = retain(win, API, attached);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない、読み書きできない引数なら `End`
/// - 後: 連鎖の面で DDSCAPS_FLIP を指定すれば、連鎖の次の面 (参照を増やす) を書いて DD_OK。
///   さもなければ 0 を書いて DDERR_NOTFOUND
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 参照を増やした後や書く途中で止まる
pub(super) fn get_attached_surface(win: &mut Windows, env: &mut Env<'_>, at: At, [this, caps, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetAttachedSurface";
    let bytes = match read_in(win, env, at, API, caps, 4)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let wanted = u32::from_le_bytes(*bytes.first_chunk::<4>().ok_or(state("DDSCAPS の読み出し"))?);
    // 深度の面 — 貼り付けられた zbuffer を返す (d3d7zbuf)
    const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
    if wanted == DDSCAPS_ZBUFFER {
        if let Some(zbuf) = surface(win, API, this)?.zbuf {
            retain(win, API, zbuf)?;
            if !write_out(win, env, API, out, &zbuf.to_le_bytes())? {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            return Ok(Reply::Return(DD_OK));
        }
        if !write_out(win, env, API, out, &0u32.to_le_bytes())? {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        return Ok(Reply::Return(super::api::DDERR_NOTFOUND));
    }
    // 実機: 連鎖の面は DDSCAPS_FLIP で次の面を返す (先頭は最初の裏の面、最後の裏の面は先頭)。
    if wanted == super::DDSCAPS_FLIP && let Some(next) = chain_next(win, API, this)? {
        retain(win, API, next)?;
        if !write_out(win, env, API, out, &next.to_le_bytes())? {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        return Ok(Reply::Return(DD_OK));
    }
    if !write_out(win, env, API, out, &0u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(super::api::DDERR_NOTFOUND))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない、DDFLIP_* 以外のフラグなら `End`
/// - 後: 連鎖の先頭でなければ (連鎖でない面・裏の面) DDERR_NOTFLIPPABLE。目標は連鎖の裏の面でなければ
///   (先頭自身・連鎖の外でも) DDERR_NOTFLIPPABLE。主面の連鎖は排他レベルでなければ DDERR_NOEXCLUSIVEMODE。
///   さもなければ連鎖の面の画素の記憶を輪に沿って回し (目標があればその面まで)、DD_OK
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
/// - 順序: 連鎖とレベルを確かめてから画素の記憶を回す
pub(super) fn flip(win: &mut Windows, _: &mut Env<'_>, _: At, [this, target, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Flip";
    use super::api::{DDERR_NOEXCLUSIVEMODE, DDERR_NOTFLIPPABLE, DDFLIP_EVEN, DDFLIP_INTERVAL2, DDFLIP_NOVSYNC, DDFLIP_ODD, DDFLIP_WAIT};
    // 実機は登録の無い面の引数を E_INVALIDARG で graceful に失敗させる (membad プローブの
    // comarg.flip_zeros は 0x80070057)。0 は連鎖の先頭へめくる指定なので対象外。検査は旗や
    // 連鎖の検査より先 — flip_zeros ではめくれる面でも E_INVALIDARG が返る。
    if target != 0 && !win.ddraw.objects.contains_key(&target) {
        // 実機 (membad プローブの comarg.flip_zeros): 0 でない登録の無い対象は 0x88760246。
        return Ok(Reply::Return(0x8876_0246));
    }
    // 実機: 登録されていて面でない対象は 0x88760246 (membad プローブの comarg.flip_dd)。
    if target != 0 && win.ddraw.objects.get(&target).is_some_and(|object| !matches!(object.kind, Kind::Surface(_))) {
        return Ok(Reply::Return(0x8876_0246));
    }
    // 実機: DDFLIP_* の組み合わせは待ちや同期の制御で、描画の意味は変わらない。
    let known = DDFLIP_WAIT | DDFLIP_EVEN | DDFLIP_ODD | DDFLIP_NOVSYNC | DDFLIP_INTERVAL2;
    if flags & !known != 0 {
        return Err(unsupported(API, "DDFLIP_* 以外のフラグ"));
    }
    // 実機: Flip は連鎖の先頭で呼ぶ。裏の面や連鎖でない面では DDERR_NOTFLIPPABLE。
    let (backs, owner, primary) = match surface(win, API, this)?.chain {
        Chain::Front { backs, .. } => {
            let surface = surface(win, API, this)?;
            (backs, surface.device, surface.caps() & super::DDSCAPS_PRIMARYSURFACE != 0)
        }
        Chain::Back { .. } | Chain::None => return Ok(Reply::Return(DDERR_NOTFLIPPABLE)),
    };
    if primary && !device(win, API, owner)?.exclusive {
        return Ok(Reply::Return(DDERR_NOEXCLUSIVEMODE));
    }
    let ring = chain_ring(win, API, this)?;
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
        backings.push(surface(win, API, *addr)?.backing());
    }
    backings.rotate_left(steps);
    for (addr, backing) in ring.iter().zip(backings) {
        if let Some(object) = win.ddraw.objects.get_mut(addr)
            && let Kind::Surface(surface) = &mut object.kind
        {
            surface.take_backing(backing);
        }
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: `flags` が 0 なら DDERR_INVALIDPARAMS (実機の応答)
/// - 後: DD_OK (Flip は即座に終わる。垂直同期を待つ実装ではない)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn get_flip_status(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetFlipStatus";
    surface(win, API, this)?;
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
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 同じ色の Quad
fn quad_of(entry: u32) -> Quad {
    let [red, green, blue, flags] = entry.to_le_bytes();
    Quad { blue, green, red, reserved: flags }
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない、主面 (画素を持たない)、書けない出力先なら `End`。オブジェクトが尽きれば `Limit`。
///   もう DC が開いていれば DDERR_DCALREADYCREATED
/// - 後: 面の画素のメモリを描く先にするメモリ DC (面の幅・高さ・行の幅・形式、8 ビットなら付けた色表か
///   標準のパレット) を作り、そのハンドルを書いて DD_OK。DC の描画は面のメモリに直に届く
/// - 変える: env, win
/// - 失敗: 変えうる env, win — DC やビットマップを作った後で書けずに止まる
/// - 順序: DC を作ってから番地を書き、最後に面の印を付ける
pub(super) fn get_dc(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetDC";
    let current = surface(win, API, this)?;
    let pixels = pixels_of(current, API)?;
    // 実機: もう DC が開いていれば DDERR_DCALREADYCREATED (dddc.golden の dc-twice)。
    if current.dc.is_some() {
        return Ok(Reply::Return(DDERR_DCALREADYCREATED));
    }
    let plane = current.plane;
    let depth = match plane.format() {
        Format::Rgb32 => Depth::Rgb32,
        Format::Indexed8 => Depth::Indexed8,
        Format::Rgb565 => return Err(unsupported(API, "16 ビットの面の DC")),
    };
    let layout = GdiLayout::borrowed(plane.width(), plane.height(), depth, plane.pitch()).ok_or(state("面の並び"))?;
    // 8 ビット: 付けた色表を写す。付けていない面の色の立方体は Windows の実機で測っていない。
    let colors = match (depth, current.palette) {
        (Depth::Indexed8, Some(palette)) => {
            let entries = &palette_mut(win, API, palette)?.entries;
            entries.iter().map(|entry| quad_of(u32::from_le_bytes(*entry))).collect()
        }
        (Depth::Indexed8, None) => return Err(unsupported(API, "色表を付けていない 8 ビットの面の DC")),
        (Depth::Rgb32 | Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Indexed1 | Depth::Indexed4, _) => Vec::new(),
    };
    let dib = Dib { bits: Va::new(pixels), mapped: plane.bytes(), layout, palette: colors };
    let bitmap = win.gdi.insert(GdiObject::Bitmap(GdiBitmap::Dib(dib), None)).ok_or(End::Limit(Resource::Objects))?;
    let state = win.gdi.new_dc(GdiSurface::Bitmap(bitmap), None);
    let Some(dc) = win.gdi.insert(GdiObject::Dc(Box::new(state))) else {
        win.gdi.remove(bitmap);
        return Err(End::Limit(Resource::Objects));
    };
    if !write_out(win, env, API, out, &dc.0.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    surface_mut(win, API, this)?.dc = Some(dc.0);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`。DC を開いていなければ DDERR_NODC、開いていて違うハンドルなら DDERR_INVALIDPARAMS
/// - 後: DC を消して (画素のメモリは面のものなので解放しない) DD_OK
/// - 変える: win.ddraw, win.gdi
/// - 失敗: 何も変えない
pub(super) fn release_dc(win: &mut Windows, _: &mut Env<'_>, _: At, [this, hdc]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::ReleaseDC";
    let current = surface(win, API, this)?;
    // 実機 (dddc.golden): DC を開いていなければ DDERR_NODC、開いていて違うハンドルなら DDERR_INVALIDPARAMS。
    match current.dc {
        None => return Ok(Reply::Return(DDERR_NODC)),
        Some(dc) if dc != hdc => return Ok(Reply::Return(DDERR_INVALIDPARAMS)),
        Some(_) => {}
    }
    let Some(bitmap) = win.gdi.dc_ref(Hgdi(hdc)).and_then(|dc| dc.bitmap()) else {
        return Err(unsupported(API, "面の DC でないハンドル"));
    };
    surface_mut(win, API, this)?;
    // ここから先は失敗しない (面と DC とビットマップは全て確かめた)。
    win.gdi.retire_dc(Hgdi(hdc));
    win.gdi.remove(bitmap);
    if let Some(object) = win.ddraw.objects.get_mut(&this)
        && let Kind::Surface(surface) = &mut object.kind
    {
        surface.dc = None;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: `flags` が 1 (DDWAITVB_BLOCKBEGIN) でも 2 (DDWAITVB_BLOCKEND) でもなければ DDERR_INVALIDPARAMS、2 なら E_NOTIMPL (実機の応答)
/// - 後: `flags` が 1 なら DD_OK (画面は進まないので待つことがない)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn wait_for_vertical_blank(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags, _event]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::WaitForVerticalBlank";
    device(win, API, this)?;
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
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 面の画素の形式を DDPIXELFORMAT に書いて DD_OK @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_pixel_format(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPixelFormat";
    let surface = surface(win, API, this)?;
    let (bits, red, green, blue) = match surface.plane.format() {
        Format::Rgb32 => (32u32, 0xff0000u32, 0xff00u32, 0xffu32),
        Format::Rgb565 => (16, 0xf800, 0x7e0, 0x1f),
        Format::Indexed8 => (8, 0, 0, 0),
    };
    let mut pf = [0u8; 0x20];
    pf[0..4].copy_from_slice(&0x20u32.to_le_bytes());
    // 実機: 32 ビットの面でも flags は 0x40 (DDPF_RGB) だけ (ddsurfq.golden)。
    pf[4..8].copy_from_slice(&0x40u32.to_le_bytes());
    pf[0xc..0x10].copy_from_slice(&bits.to_le_bytes());
    pf[0x10..0x14].copy_from_slice(&red.to_le_bytes());
    pf[0x14..0x18].copy_from_slice(&green.to_le_bytes());
    pf[0x18..0x1c].copy_from_slice(&blue.to_le_bytes());
    if !write_out(win, env, API, out, &pf)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 面の caps を書いて DD_OK — オフスクリーンのシステムメモリの面は 0x10004040 @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn surface_get_caps(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetCaps";
    let surface = surface(win, API, this)?;
    // 実機: 作ったときの caps にビデオメモリ等の実態のビットが足される (ddsurfq.golden — 0x40 で作って 0x10004040)。
    let caps = if surface.texture { 0x1000u32 } else { 0x1000_4040u32 };
    if !write_out(win, env, API, out, &caps.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 1 (DDBLT WAIT) か 2 なら DD_OK、0 なら E_INVALIDARG @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn get_blt_status(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetBltStatus";
    surface(win, API, this)?;
    // 転送は全部同期なので終わっている。実機: flags 0 は E_INVALIDARG (ddsurfq.golden の bltstat0)。
    Ok(Reply::Return(if flags == 0 { E_INVALIDARG } else { DD_OK }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 面の一意さの数 (1 から) を書いて DD_OK @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_uniqueness_value(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetUniquenessValue";
    let uniqueness = surface(win, API, this)?.uniqueness;
    if !write_out(win, env, API, out, &uniqueness.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 一意さの数をひとつ増やして DD_OK @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn change_uniqueness_value(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::ChangeUniquenessValue";
    surface_mut(win, API, this)?.uniqueness = surface(win, API, this)?.uniqueness.wrapping_add(1);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 0 なら DD_OK、他は E_INVALIDARG @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn page_lock(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::PageLock";
    surface(win, API, this)?;
    Ok(Reply::Return(if flags == 0 { DD_OK } else { E_INVALIDARG }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 0 なら DD_OK、他は E_INVALIDARG @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn page_unlock(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::PageUnlock";
    surface(win, API, this)?;
    Ok(Reply::Return(if flags == 0 { DD_OK } else { E_INVALIDARG }))
}

/// LOD と Priority の共通 — テクスチャでなければ DDERR_INVALIDOBJECT、テクスチャでも実機は E_INVALIDARG。
///
/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおりのエラー @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn lod_or_priority(win: &Windows, api: &'static str, this: u32) -> Result<Reply, End> {
    let surface = surface(win, api, this)?;
    // 実機: オフスクリーン面は DDERR_INVALIDOBJECT、システムメモリのテクスチャは E_INVALIDARG (ddsurfq.golden)。
    Ok(Reply::Return(if surface.texture { E_INVALIDARG } else { DDERR_INVALIDOBJECT }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn get_lod(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _out]: [u32; 2]) -> Result<Reply, End> {
    lod_or_priority(win, "IDirectDrawSurface7::GetLOD", this)
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn set_lod(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _lod]: [u32; 2]) -> Result<Reply, End> {
    lod_or_priority(win, "IDirectDrawSurface7::SetLOD", this)
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn get_priority(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _out]: [u32; 2]) -> Result<Reply, End> {
    lod_or_priority(win, "IDirectDrawSurface7::GetPriority", this)
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり (オフスクリーンへの set は実機でクラッシュ — 測れないので同じエラーに寄せる)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn set_priority(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _priority]: [u32; 2]) -> Result<Reply, End> {
    lod_or_priority(win, "IDirectDrawSurface7::SetPriority", this)
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 面を作った DirectDraw のオブジェクトを書いて DD_OK @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_dd_interface(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetDDInterface";
    let device = surface(win, API, this)?.device;
    if !write_out(win, env, API, out, &device.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// GUID を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `End`
/// - 後: 16 バイトの GUID を返す
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn read_guid(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, key: u32) -> Result<Result<[u8; 16], Reply>, End> {
    match read_in(win, env, at, api, key, 16)? {
        Ok(bytes) => Ok(Ok(bytes.try_into().map_err(|_| crate::win::state("GUID の長さ"))?)),
        Err(reply) => Ok(Err(reply)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: ユーザーのデータを鍵に貼り付けて DD_OK @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: env, win.ddraw
/// - 失敗: 変えうる env — 読むために借りる。面は変えない
pub(super) fn set_private_data(win: &mut Windows, env: &mut Env<'_>, at: At, [this, key, data, size, _flags]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetPrivateData";
    surface(win, API, this)?;
    let key_bytes = match read_guid(win, env, at, API, key)? {
        Ok(key_bytes) => key_bytes,
        Err(reply) => return Ok(reply),
    };
    let bytes = match read_in(win, env, at, API, data, size)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    surface_mut(win, API, this)?.private_data.insert(key_bytes, bytes);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 鍵のデータを写して DD_OK。無ければ 0x887600ff @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_private_data(win: &mut Windows, env: &mut Env<'_>, at: At, [this, key, out, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPrivateData";
    surface(win, API, this)?;
    let key_bytes = match read_guid(win, env, at, API, key)? {
        Ok(key_bytes) => key_bytes,
        Err(reply) => return Ok(reply),
    };
    let Some(bytes) = surface(win, API, this)?.private_data.get(&key_bytes) else {
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let bytes = bytes.clone();
    if !write_out(win, env, API, out, &bytes)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !write_out(win, env, API, size, &crate::guest::len32_saturating(bytes.len()).to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 鍵のデータを外して DD_OK。無ければ 0x887600ff @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: env, win.ddraw
/// - 失敗: 変えうる env — 読むために借りる。面は変えない
pub(super) fn free_private_data(win: &mut Windows, env: &mut Env<'_>, at: At, [this, key]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::FreePrivateData";
    surface(win, API, this)?;
    let key_bytes = match read_guid(win, env, at, API, key)? {
        Ok(key_bytes) => key_bytes,
        Err(reply) => return Ok(reply),
    };
    if surface_mut(win, API, this)?.private_data.remove(&key_bytes).is_none() {
        return Ok(Reply::Return(DDERR_NOTFOUND));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり付けた面の無い面 (NULL 指定) でも DD_OK。深度の面があれば外す @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn delete_attached_surface(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _flags, attached]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::DeleteAttachedSurface";
    surface(win, API, this)?;
    // 実機: 登録されていて面でない引数は 0x887601cc (membad プローブの comarg.delattach_dd)。
    if attached != 0 && win.ddraw.objects.get(&attached).is_some_and(|object| !matches!(object.kind, Kind::Surface(_))) {
        return Ok(Reply::Return(0x8876_01cc));
    }
    if attached != 0 && surface(win, API, this)?.zbuf == Some(attached) {
        surface_mut(win, API, this)?.zbuf = None;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり呼び返しが NULL なら E_INVALIDARG。付けた面が無ければ DD_OK @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn enum_attached_surfaces(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _ctx, target]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumAttachedSurfaces";
    surface(win, API, this)?;
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if surface(win, API, this)?.zbuf.is_some() {
        return Err(unsupported(API, "付けた面のある列挙"));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: IID_IDirectDrawSurface7 なら自身の参照を増やして返し DD_OK、他は E_NOINTERFACE @test(sake::ddsurfq ddsurfq::the_ddsurfq_scenario_matches_windows)
/// - 変える: win.ddraw, env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn query_interface_surface(win: &mut Windows, env: &mut Env<'_>, at: At, [this, iid, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::QueryInterface";
    surface(win, API, this)?;
    // 実機: v7・v1 の面の IID なら自身を返す (ddver.golden の s-qi1/s-qi7 — 版をまたいでも同じ振る舞い)。
    // v2・v3・v4 の面の IID や未知なら E_NOINTERFACE (ddver.golden の s-qi2/3/4/qibog)。
    let wanted = match read_in(win, env, at, API, iid, 16)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    const IID_IDIRECTDRAWSURFACE7: [u8; 16] = [0x80, 0x5a, 0x67, 0x06, 0x9b, 0x3b, 0xd2, 0x11, 0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b];
    const IID_IDIRECTDRAWSURFACE1: [u8; 16] = [0x81, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60];
    if wanted != IID_IDIRECTDRAWSURFACE7 && wanted != IID_IDIRECTDRAWSURFACE1 {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    retain(win, API, this)?;
    if !write_out(win, env, API, out, &this.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 作ってある面なので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn initialize_surface(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _dd, _desc]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Initialize";
    surface(win, API, this)?;
    // 実機: 引数に関わらず 0x88760005 (ddrest.golden)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 記述の差し替えは測っていない。NULL か flags のある引数は E_INVALIDARG @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn set_surface_desc(win: &mut Windows, _: &mut Env<'_>, _: At, [this, desc, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetSurfaceDesc";
    surface(win, API, this)?;
    if desc == 0 || flags != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Err(unsupported(API, "記述の差し替え"))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 実機は E_NOTIMPL (0x80004001) — 古い規格の名残 @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn blt_batch(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _batch, _count, _flags]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::BltBatch";
    surface(win, API, this)?;
    Ok(Reply::Return(0x8000_4001))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので E_INVALIDARG @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn add_overlay_dirty_rect(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _rect]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::AddOverlayDirtyRect";
    surface(win, API, this)?;
    Ok(Reply::Return(E_INVALIDARG))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でない、書けない出力先なら `End`
/// - 後: オーバレイでない面なので 0x88760244。x と y には 0 を書く @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書くために借りる
pub(super) fn get_overlay_position(win: &mut Windows, env: &mut Env<'_>, _: At, [this, x, y]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetOverlayPosition";
    surface(win, API, this)?;
    // 実機: 失敗でも x と y に 0 を書く (ddrest.golden の gop-xy)。
    if !write_out(win, env, API, x, &0u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !write_out(win, env, API, y, &0u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(0x8876_0244))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので 0x88760244 @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn set_overlay_position(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _x, _y]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetOverlayPosition";
    surface(win, API, this)?;
    Ok(Reply::Return(0x8876_0244))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 呼び返しが NULL か flags が 3 を超えれば E_INVALIDARG。オーバレイの無い列挙は一度も呼ばず DD_OK @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn enum_overlay_z_orders(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags, _context, callback]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumOverlayZOrders";
    surface(win, API, this)?;
    // 実機: flags 4 は E_INVALIDARG (ddrest.golden)。0 から 3 が正しい範囲。
    if callback == 0 || flags > 3 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // オーバレイの面はまだ無い — 一度も呼ばず DD_OK。
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: 引数の NULL は E_INVALIDARG @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn update_overlay(win: &mut Windows, _: &mut Env<'_>, _: At, [this, src, dst, _dstsurf, flags, _fx]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlay";
    surface(win, API, this)?;
    if src == 0 || dst == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let _ = flags;
    Err(unsupported(API, "オーバレイの実働"))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: flags 0 なら DD_OK、他は E_INVALIDARG @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn update_overlay_display(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlayDisplay";
    surface(win, API, this)?;
    if flags != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので 0x88760244 @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn update_overlay_z_order(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _flags, _ref]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlayZOrder";
    surface(win, API, this)?;
    Ok(Reply::Return(0x8876_0244))
}
