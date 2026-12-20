//! 座標の対応付け: マッピングモードとウィンドウ/ビューポートの伸幅と原点、世界の変換、LPtoDP/DPtoLP。
//! kikizake xform スイートの実機オラクルが規則の権威。

use sake_cpu::integer::{low_u32, saturating_i32_from_i64, saturating_i64_from_i128};

use super::api::{read_guest, write_guest};
use crate::win::api::write_guest as write_guest_raising;
use super::{DcState, Hgdi, Xform};
use crate::win::api::{At, TRUE};
use crate::win::{Env, Reply, Windows, WinError, state};
use crate::end::End;

/// MM_TEXT。
const MM_TEXT: i32 = 1;
/// MM_ISOTROPIC。
const MM_ISOTROPIC: i32 = 7;
/// MM_ANISOTROPIC。
const MM_ANISOTROPIC: i32 = 8;

/// 固定モード (2-7) の伸幅 (kikizake xform の実機オラクル — 1024x768 の画面の値)。
/// (ウィンドウ x, ウィンドウ y, ビューポート x, ビューポート y)。ビューポートの y は負 (画面の y は下向き)。
const FIXED_EXTENTS: [(i32, i32, i32, i32); 6] = [
    (2709, 2032, 1024, -768),
    (27093, 20320, 1024, -768),
    (1067, 800, 1024, -768),
    (10667, 8000, 1024, -768),
    (15360, 11520, 1024, -768),
    (2709, 2032, 1024, -768),
];

/// 最近接に丸める割り算 (半は零から遠ざかる — MulDiv と同じ)。`den` が 0 なら `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: `den` が 0 なら `None`
/// - 後: `num / den` を最近接に丸めた値 (半は零から遠ざかる)
#[must_use]
fn round_div(num: i64, den: i64) -> Option<i64> {
    if den == 0 {
        return None;
    }
    let negative = (num < 0) != (den < 0);
    let mag = num.unsigned_abs();
    let denmag = den.unsigned_abs();
    let q = mag.saturating_add(denmag / 2).checked_div(denmag).unwrap_or(0);
    let max = i64::MAX.cast_unsigned();
    let q = q.min(max).cast_signed();
    Some(if negative { q.wrapping_neg() } else { q })
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 1 から 8 の形なら前の形を返して形を変える。他は 0 を返して変えない。DC でないハンドルなら ERROR_INVALID_PARAMETER で 0。
///   固定モード (2-7) では伸幅は画面から決まる値に、MM_TEXT では (1,1) に戻る (kikizake xform mapmode-*)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn set_map_mode(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, mode]: [u32; 2]) -> Result<Reply, End> {
    let mode = mode.cast_signed();
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの setmapmode.brush)。
    let Some(previous_state) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    };
    let previous = previous_state.mapping.mode;
    if !(1..=8).contains(&mode) {
        return Ok(Reply::Return(0));
    }
    let slot = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    slot.mapping.mode = mode;
    match mode {
        MM_TEXT | MM_ANISOTROPIC => {
            slot.mapping.window_ext = (1, 1);
            slot.mapping.viewport_ext = (1, 1);
        }
        _ => {
            let Some((wx, wy, vx, vy)) = FIXED_EXTENTS.get(crate::guest::host_len(mode.saturating_sub(2).cast_unsigned())).copied() else { return Ok(Reply::Return(0)) };
            slot.mapping.window_ext = (wx, wy);
            slot.mapping.viewport_ext = (vx, vy);
        }
    }
    Ok(Reply::Return(previous.cast_unsigned()))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 対応付けの形を返す。DC でないハンドルなら ERROR_INVALID_PARAMETER で 0
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn get_map_mode(win: &mut Windows, env: &mut Env<'_>, at: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの mapmode.brush)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    };
    Ok(Reply::Return(current.mapping.mode.cast_unsigned()))
}

/// # 契約
/// - 前: なし
/// - 拒む: エラーを書けなければ `End`
/// - 後: 1 か 2 なら前の形を返して描画の形を変える。他は 0 を返して変えない。DC でないハンドルは 0 と ERROR_INVALID_PARAMETER
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn set_graphics_mode(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, mode]: [u32; 2]) -> Result<Reply, End> {
    let mode = mode.cast_signed();
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの setgfxmode.brush)。
    let Some(previous_state) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    };
    let previous = previous_state.mapping.graphics;
    if !(1..=2).contains(&mode) {
        return Ok(Reply::Return(0));
    }
    win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.mapping.graphics = mode;
    Ok(Reply::Return(previous.cast_unsigned()))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 描画の形を返す。DC でないハンドルなら 0
/// - 変える: なし
pub(super) fn get_graphics_mode(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    Ok(Reply::Return(current.mapping.graphics.cast_unsigned()))
}

/// 伸幅の種類。
#[derive(Clone, Copy)]
enum Ext {
    Window,
    Viewport,
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないか、書けない SIZE なら `End`
/// - 後: MM_ISOTROPIC か MM_ANISOTROPIC なら伸幅を変えて TRUE (ウィンドウの伸幅は
///   どちらかの軸が 0 だと FALSE で変えない — capsprobe)。MM_TEXT と固定モードでは
///   変えずに TRUE (kikizake xform mapmode-*)。前の伸幅は SIZE があれば書く
/// - 変える: env, win
/// - 失敗: 変えうる env — SIZE だけ書く
fn set_extent(win: &mut Windows, env: &mut Env<'_>, at: At, which: Ext, [dc, x, y, old]: [u32; 4]) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの setvporg.brush — org/ext は同じ族)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    let (mode, previous) = {
        match which {
            Ext::Window => (current.mapping.mode, current.mapping.window_ext),
            Ext::Viewport => (current.mapping.mode, current.mapping.viewport_ext),
        }
    };
    if old != 0 {
        let bytes: Vec<u8> = [previous.0, previous.1].iter().flat_map(|value| value.to_le_bytes()).collect();
        if let Err(reply) = write_guest_raising(win, env, at, old, &bytes)? {
            return Ok(reply);
        }
    }
    let (x, y) = (x.cast_signed(), y.cast_signed());
    // MM_TEXT と固定モードでは TRUE を返すが変わらない (kikizake xform mapmode-*:
    // mode 1 や 4 で ext 1 を返した後の getmap は元のまま)。
    if mode != MM_ISOTROPIC && mode != MM_ANISOTROPIC {
        return Ok(Reply::Return(TRUE));
    }
    if matches!(which, Ext::Window) && (x == 0 || y == 0) {
        return Ok(Reply::Return(0));
    }
    let slot = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    match which {
        Ext::Window => slot.mapping.window_ext = (x, y),
        Ext::Viewport => slot.mapping.viewport_ext = (x, y),
    }
    // MM_ISOTROPIC では比の大きい軸のビューポートの伸幅を小さい方に合わせる (kikizake xform iso-*)。
    // タイミングは oracle の規則: ウィンドウとビューポートの両方の伸幅が自分で据えられてから、
    // どちらかが据えられるたびに調整する (iso-0/iso-1/iso-3 で確定 — 片方だけ既定のままでは調整しない)。
    if mode == MM_ISOTROPIC {
        match which {
            Ext::Viewport => slot.mapping.viewport_explicit = true,
            Ext::Window => slot.mapping.window_explicit = true,
        }
        if slot.mapping.viewport_explicit && slot.mapping.window_explicit {
            let (wx, wy) = slot.mapping.window_ext;
            let (vx, vy) = slot.mapping.viewport_ext;
            if wx != 0 && wy != 0 {
                let cross_x = i64::from(vx).saturating_abs().saturating_mul(i64::from(wy).saturating_abs());
                let cross_y = i64::from(vy).saturating_abs().saturating_mul(i64::from(wx).saturating_abs());
                // 合わせる先の絶対値: |対象のウィンドウ| x |もう片方のビューポート| / |もう片方のウィンドウ|。
                // 符号は調整される軸の元のまま (isoprobe: 負の y は負のまま)。
                let fit = |target_win: i32, other_ext: i32, other_win: i32| -> i32 {
                    let num = i64::from(target_win).saturating_abs().saturating_mul(i64::from(other_ext).saturating_abs());
                    let den = i64::from(other_win).saturating_abs().max(1);
                    saturating_i32_from_i64(round_div(num, den).unwrap_or(0))
                };
                if cross_x > cross_y {
                    let mag = fit(wx, vy, wy);
                    slot.mapping.viewport_ext.0 = if vx < 0 { mag.wrapping_neg() } else { mag };
                } else if cross_y > cross_x {
                    let mag = fit(wy, vx, wx);
                    slot.mapping.viewport_ext.1 = if vy < 0 { mag.wrapping_neg() } else { mag };
                }
            }
        }
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_extent` に従う
/// - 後: ウィンドウの伸幅を変える (`set_extent`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `set_extent` に従う
pub(super) fn set_window_ext_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 4]) -> Result<Reply, End> {
    set_extent(win, env, at, Ext::Window, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_extent` に従う
/// - 後: ビューポートの伸幅を変える (`set_extent`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `set_extent` に従う
pub(super) fn set_viewport_ext_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 4]) -> Result<Reply, End> {
    set_extent(win, env, at, Ext::Viewport, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないか、書けない SIZE なら `End`
/// - 後: 伸幅を SIZE に書いて TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_pair(win: &mut Windows, env: &mut Env<'_>, at: At, select: fn(&DcState) -> (i32, i32), [dc, out]: [u32; 2]) -> Result<Reply, End> {
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    let pair = select(current);
    let bytes: Vec<u8> = [pair.0, pair.1].iter().flat_map(|value| value.to_le_bytes()).collect();
    if out == 0 {
        return Ok(Reply::Return(0));
    }
    if let Err(reply) = write_guest_raising(win, env, at, out, &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_pair` に従う
/// - 後: ウィンドウの伸幅を書く (`get_pair`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `get_pair` に従う
pub(super) fn get_window_ext_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    get_pair(win, env, at, |current| current.mapping.window_ext, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_pair` に従う
/// - 後: ビューポートの伸幅を書く (`get_pair`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `get_pair` に従う
pub(super) fn get_viewport_ext_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    get_pair(win, env, at, |current| current.mapping.viewport_ext, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないか、書けない POINT なら `End`
/// - 後: 前の原点を書き、原点を動かした値にして TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env
fn offset_origin(win: &mut Windows, env: &mut Env<'_>, at: At, viewport: bool, [dc, x, y, old]: [u32; 4]) -> Result<Reply, End> {
    let previous = {
        // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの offsetvp.brush)。
        let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
        if viewport { current.viewport } else { current.window }
    };
    if old != 0 {
        let bytes: Vec<u8> = [previous.0, previous.1].iter().flat_map(|value| value.to_le_bytes()).collect();
        if let Err(reply) = write_guest_raising(win, env, at, old, &bytes)? {
            return Ok(reply);
        }
    }
    let slot = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let origin = if viewport { &mut slot.viewport } else { &mut slot.window };
    *origin = (origin.0.saturating_add(x.cast_signed()), origin.1.saturating_add(y.cast_signed()));
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: `offset_origin` に従う
/// - 後: ウィンドウの原点を動かす (`offset_origin`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `offset_origin` に従う
pub(super) fn offset_window_org_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 4]) -> Result<Reply, End> {
    offset_origin(win, env, at, false, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: `offset_origin` に従う
/// - 後: ビューポートの原点を動かす (`offset_origin`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `offset_origin` に従う
pub(super) fn offset_viewport_org_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 4]) -> Result<Reply, End> {
    offset_origin(win, env, at, true, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_pair` に従う
/// - 後: ウィンドウの原点を書く (`get_pair`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `get_pair` に従う
pub(super) fn get_window_org_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    get_pair(win, env, at, |current| current.window, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_pair` に従う
/// - 後: ビューポートの原点を書く (`get_pair`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `get_pair` に従う
pub(super) fn get_viewport_org_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    get_pair(win, env, at, |current| current.viewport, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないか、書けない SIZE なら `End`
/// - 後: MM_ISOTROPIC か MM_ANISOTROPIC なら伸幅を比で拡大縮小して TRUE。
///   分母が 0 か結果のウィンドウの伸幅が 0 なら FALSE で変えない。前の伸幅は SIZE があれば書く
/// - 変える: env, win
/// - 失敗: 変えうる env
fn scale_extent(win: &mut Windows, env: &mut Env<'_>, at: At, which: Ext, [dc, xn, xd, yn, yd, old]: [u32; 6]) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの scalevp.brush)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    let (mode, previous) = {
        match which {
            Ext::Window => (current.mapping.mode, current.mapping.window_ext),
            Ext::Viewport => (current.mapping.mode, current.mapping.viewport_ext),
        }
    };
    let (xn, xd, yn, yd) = (xn.cast_signed(), xd.cast_signed(), yn.cast_signed(), yd.cast_signed());
    let write_old = |win: &mut Windows, env: &mut Env<'_>| -> Result<Result<(), Reply>, End> {
        if old == 0 {
            return Ok(Ok(()));
        }
        let bytes: Vec<u8> = [previous.0, previous.1].iter().flat_map(|value| value.to_le_bytes()).collect();
        write_guest_raising(win, env, at, old, &bytes)
    };
    // MM_TEXT と固定モードでは前の値を書いて TRUE で終わる — 伸幅は変わらない (kikizake xform scalemode-0)。
    if mode != MM_ISOTROPIC && mode != MM_ANISOTROPIC {
        if let Err(reply) = write_old(win, env)? {
            return Ok(reply);
        }
        return Ok(Reply::Return(TRUE));
    }
    // ビューポートでは前の値を書いてから検査する (gdixform.golden: scale.zeroresult.old が 41 1 —
    // 零の結果でも旧値が出る)。ウィンドウでは検査してから書く (scaleprobe: win 3/4 1/4 では旧値が出ない)。
    if matches!(which, Ext::Viewport)
        && let Err(reply) = write_old(win, env)? {
            return Ok(reply);
        }
    // ウィンドウでは失敗では書かない (kikizake xform scale-1: scalewin 0 0 5 0 は ext 0 -1 -1)。
    if xd == 0 || yd == 0 {
        return Ok(Reply::Return(0));
    }
    // 除算は零への切り捨て (scaleprobe: 65/3 = 21・1.5 = 1・-1.5 = -1)。
    let scale = |value: i32, num: i32, den: i32| -> Option<i32> {
        let product = i64::from(value).wrapping_mul(i64::from(num));
        i32::try_from(product.checked_div(i64::from(den))?).ok()
    };
    let (Some(nx), Some(ny)) = (scale(previous.0, xn, xd), scale(previous.1, yn, yd)) else {
        return Ok(Reply::Return(0));
    };
    // 結果が 0 を含むと失敗する (kikizake xform scale-0/scale-2)。
    if nx == 0 || ny == 0 {
        return Ok(Reply::Return(0));
    }
    if matches!(which, Ext::Window)
        && let Err(reply) = write_old(win, env)? {
            return Ok(reply);
        }
    let slot = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    match which {
        Ext::Window => slot.mapping.window_ext = (nx, ny),
        Ext::Viewport => slot.mapping.viewport_ext = (nx, ny),
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: `scale_extent` に従う
/// - 後: ウィンドウの伸幅を拡大縮小する (`scale_extent`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `scale_extent` に従う
pub(super) fn scale_window_ext_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 6]) -> Result<Reply, End> {
    scale_extent(win, env, at, Ext::Window, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: `scale_extent` に従う
/// - 後: ビューポートの伸幅を拡大縮小する (`scale_extent`)
/// - 変える: env, win
/// - 失敗: 変えうる env — `scale_extent` に従う
pub(super) fn scale_viewport_ext_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 6]) -> Result<Reply, End> {
    scale_extent(win, env, at, Ext::Viewport, args)
}

/// ゲストの XFORM を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば行列、読めなければ `None`
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn read_xform(win: &Windows, env: &mut Env<'_>, addr: u32) -> Result<Option<Xform>, End> {
    let Some(bytes) = read_guest(win, env, addr, 24)? else {
        return Ok(None);
    };
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect();
    let read = |i: usize| words.get(i).copied().unwrap_or(0);
    Ok(Some(Xform { m11: read(0), m12: read(1), m21: read(2), m22: read(3), dx: read(4), dy: read(5) }))
}

/// XFORM のバイト列。
///
/// # 契約
/// - 前: なし
/// - 後: 24 バイトの列
#[must_use]
fn xform_bytes(x: &Xform) -> Vec<u8> {
    [x.m11, x.m12, x.m21, x.m22, x.dx, x.dy].iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// 行列の積 (2x3 のアフィン): 左の行列に右の行列を続けた変換。
///
/// # 契約
/// - 前: なし
/// - 後: 積の行列
#[must_use]
fn multiply_xform(l: &Xform, r: &Xform) -> Xform {
    let a = [l.m11, l.m12, l.m21, l.m22, l.dx, l.dy].map(f32::from_bits);
    let b = [r.m11, r.m12, r.m21, r.m22, r.dx, r.dy].map(f32::from_bits);
    // 行ベクトルの規約 ([x y 1] M): x' = x m11 + y m21 + dx。積は左の変換の後に右の変換
    // (kikizake xform combinexform-0 — c.m11 = a.m11 b.m11 + a.m12 b.m21)。
    let product = [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ];
    Xform { m11: product[0].to_bits(), m12: product[1].to_bits(), m21: product[2].to_bits(), m22: product[3].to_bits(), dx: product[4].to_bits(), dy: product[5].to_bits() }
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドルなら `End`
/// - 後: 読めた行列で世界の変換を書き換えて TRUE。読めなければ FALSE
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn set_world_transform(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, addr]: [u32; 2]) -> Result<Reply, End> {
    // GM_ADVANCED でないと失敗する (kikizake xform world-0: 既定の GM_COMPATIBLE では setxform 0)。
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの setworld.brush)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    if current.mapping.graphics != 2 {
        return Ok(Reply::Return(0));
    }
    if addr == 0 {
        return Ok(Reply::Return(0));
    }
    let Some(xform) = read_xform(win, env, addr)? else {
        return Ok(Reply::Return(0));
    };
    win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.mapping.world = xform;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないか、書けない XFORM なら `End`
/// - 後: 世界の変換を XFORM に書いて TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_world_transform(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, out]: [u32; 2]) -> Result<Reply, End> {
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    let world = current.mapping.world;
    if out == 0 {
        return Ok(Reply::Return(0));
    }
    if let Err(reply) = write_guest_raising(win, env, at, out, &xform_bytes(&world))? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドルなら `End`
/// - 後: 形に従って世界の変換を変えて TRUE: 1 (MWT_IDENTITY) は単位行列、
///   2 (MWT_LEFTMULTIPLY) は左から、3 (MWT_RIGHTMULTIPLY) は右から掛ける。他は 0
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn modify_world_transform(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, addr, mode]: [u32; 3]) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの setworld.brush と同じ族)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    if current.mapping.graphics != 2 {
        return Ok(Reply::Return(0));
    }
    if mode == 1 {
        win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.mapping.world = Xform::IDENTITY;
        return Ok(Reply::Return(TRUE));
    }
    if mode != 2 && mode != 3 {
        return Ok(Reply::Return(0));
    }
    if addr == 0 {
        return Ok(Reply::Return(0));
    }
    let Some(xform) = read_xform(win, env, addr)? else {
        return Ok(Reply::Return(0));
    };
    let Some(current_dc) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    let current = current_dc.mapping.world;
    let product = if mode == 2 { multiply_xform(&xform, &current) } else { multiply_xform(&current, &xform) };
    win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.mapping.world = product;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 2 つの行列の積を out に書いて TRUE。読めなければ FALSE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn combine_transform(win: &mut Windows, env: &mut Env<'_>, _: At, [out, a_addr, b_addr]: [u32; 3]) -> Result<Reply, End> {
    let (Some(a), Some(b)) = (read_xform(win, env, a_addr)?, read_xform(win, env, b_addr)?) else {
        return Ok(Reply::Return(0));
    };
    if out == 0 || !write_guest(win, env, out, &xform_bytes(&multiply_xform(&a, &b)))? {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドルなら `End`
/// - 後: 点の列を論理の座標から装置の座標に写して TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn lp_to_dp(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    convert_points(win, env, at, "LPtoDP", args, true)
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドルなら `End`
/// - 後: 点の列を装置の座標から論理の座標に写して TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn dp_to_lp(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    convert_points(win, env, at, "DPtoLP", args, false)
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドルなら `End`
/// - 後: 点の列を写して TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn convert_points(win: &mut Windows, env: &mut Env<'_>, at: At, _api: &'static str, [dc, points, count]: [u32; 3], forward: bool) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの dptolp.brush)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    };
    let state_copy = current.clone();
    let count = crate::guest::host_len(count);
    if count == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if count > 1_000_000 || points == 0 {
        return Ok(Reply::Return(0));
    }
    let Some(buf) = read_guest(win, env, points, count.wrapping_mul(8))? else {
        return Ok(Reply::Return(0));
    };
    let mut out = Vec::with_capacity(count.wrapping_mul(8));
    for chunk in buf.as_chunks::<8>().0 {
        let [x0, x1, x2, x3, y0, y1, y2, y3] = *chunk;
        let x = i32::from_le_bytes([x0, x1, x2, x3]);
        let y = i32::from_le_bytes([y0, y1, y2, y3]);
        let (rx, ry) = if forward {
            state_copy.device(x, y)
        } else {
            dp_to_logical(&state_copy, x, y)
        };
        let rx = saturating_i32_from_i64(rx);
        let ry = saturating_i32_from_i64(ry);
        out.extend_from_slice(&rx.to_le_bytes());
        out.extend_from_slice(&ry.to_le_bytes());
    }
    if !write_guest(win, env, points, &out)? {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(TRUE))
}

/// 装置の座標を論理の座標に写す (逆写像):
/// 論理 = round((装置 - ビューポートの原点) x ウィンドウの伸幅 / ビューポートの伸幅) + ウィンドウの原点。
/// GM_ADVANCED では更に世界の変換の逆行列を掛ける。
///
/// # 契約
/// - 前: なし
/// - 後: 逆写像の座標 (飽和)
#[must_use]
fn dp_to_logical(state: &DcState, x: i32, y: i32) -> (i64, i64) {
    // 逆変換も途中で丸めず最後に一度だけ丸める (順変換と同じ — kikizake xform worldorg-0)。
    let m = &state.mapping;
    let identity = m.world.m11 == 0x3F80_0000
        && m.world.m22 == 0x3F80_0000
        && m.world.m12 == 0
        && m.world.m21 == 0
        && m.world.dx == 0
        && m.world.dy == 0;
    if identity && m.viewport_ext == m.window_ext {
        return (
            i64::from(x).saturating_sub(i64::from(state.viewport.0)).saturating_add(i64::from(state.window.0)),
            i64::from(y).saturating_sub(i64::from(state.viewport.1)).saturating_add(i64::from(state.window.1)),
        );
    }
    let axis = |value: i32, viewport: i32, viewport_ext: i32, window_ext: i32, window: i32| -> f32 {
        // 逆変換も単精度の逐次 (xfprobe8/9 で実測: 1334556 x 11/7 は厳密なら 2097159 だが
        // 実機は 2097160 — f32 の比の積に丸まる形)。順変換と同じく入力は int_f32 を経る。
        let shifted = int_f32(value) - int_f32(viewport);
        let unscaled = if viewport_ext == 0 {
            0.0
        } else {
            shifted * (int_f32(window_ext) / int_f32(viewport_ext))
        };
        unscaled + int_f32(window)
    };
    let (mut lx, mut ly) = (axis(x, state.viewport.0, m.viewport_ext.0, m.window_ext.0, state.window.0), axis(y, state.viewport.1, m.viewport_ext.1, m.window_ext.1, state.window.1));
    if !identity {
        let w = &m.world;
        let (m11, m12) = (f32::from_bits(w.m11), f32::from_bits(w.m12));
        let (m21, m22) = (f32::from_bits(w.m21), f32::from_bits(w.m22));
        let (dx, dy) = (f32::from_bits(w.dx), f32::from_bits(w.dy));
        let det = m11 * m22 - m12 * m21;
        if det != 0.0 {
            let (xf, yf) = (lx - dx, ly - dy);
            let rx = (xf * m22 - yf * m21) / det;
            let ry = (yf * m11 - xf * m12) / det;
            lx = rx;
            ly = ry;
        }
    }
    (round_half_up(f64::from(lx)), round_half_up(f64::from(ly)))
}

/// 浮動小数点を半は上への最近接の整数にする (floor(v + 0.5) — kikizake xform worldorg-0:
/// 12.5 は 13 で -6.5 は -6)。`as` を使わずにビットの分解で求める — 桁落ちする分は床への
/// 切り捨て (負でも床は二の補数のシフトと同じ)。値が i64 に入らなければ飽和する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない (NaN・無限なら 0)
/// - 後: floor(v + 0.5) @test(sake::gdixform gdixform::the_gdixform_scenario_matches_windows)
/// - 変える: なし
#[must_use]
pub fn round_half_up(v: f64) -> i64 {
    let shifted = v + 0.5;
    if !shifted.is_finite() {
        return 0;
    }
    let bits = shifted.to_bits();
    let sign = bits >> 63;
    let exp = ((bits >> 52) & 0x7ff).cast_signed();
    let frac = bits & 0x000f_ffff_ffff_ffff;
    if exp == 0 {
        // 非正規か 0 — 絶対値は 1 より小さい。床は 0 か -1。
        return if sign == 0 || shifted == 0.0 { 0 } else { -1 };
    }
    // 値 = 毛髪x2^(exp-1075)、毛髪 = 2^52 + frac (正規)。
    let mantissa = i128::from((1u64 << 52) | frac);
    let power = exp.wrapping_sub(1075);
    // 大きすぎれば飽和 (2^63 なら符号の桁まで毛髪が届く)。
    if power >= 11 {
        return if sign == 0 { i64::MAX } else { i64::MIN };
    }
    let magnitude = if power >= 0 {
        mantissa.wrapping_shl(low_u32(power.cast_unsigned()))
    } else {
        // 右へ落とす — 二の補数の負への床は、毛髪の絶対値を落としてから負にすると天井になる。
        // 床が要るので、負なら落ちる分があれば 1 多く引く。
        let drop = low_u32(power.unsigned_abs());
        if drop >= 64 {
            return if sign == 0 { 0 } else { -1 };
        }
        let dropped = mantissa & (1i128.wrapping_shl(drop).wrapping_sub(1));
        let mut mag = mantissa.wrapping_shr(drop);
        if sign != 0 && dropped != 0 {
            mag = mag.wrapping_add(1);
        }
        mag
    };
    let signed = if sign == 0 { magnitude } else { magnitude.wrapping_neg() };
    saturating_i64_from_i128(signed)
}

/// i32 を最も近い f32 に丸める (最近接・同距離なら偶数 — ハードウェアの整数→浮動小数点の
/// 変換と同じ)。2^24 までは厳密で、それを超えると下位の桁が落ちる: 543452197 は 543452224 に
/// 丸まる (xfprobe4/5 で実測 — LPtoDP の入力はこの変換を経てから縮尺に掛かる)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: v に最も近い f32 (同距離なら偶数の桁) @test(sake::gdixform gdixform::the_gdixform_scenario_matches_windows)
/// - 変える: なし
#[must_use]
pub fn int_f32(v: i32) -> f32 {
    let mag = v.unsigned_abs();
    if mag == 0 {
        return 0.0;
    }
    let top = 31u32.wrapping_sub(mag.leading_zeros());
    let mut exp = 127u32.wrapping_add(top);
    let significand = if top <= 23 {
        mag.wrapping_shl(23u32.wrapping_sub(top))
    } else {
        let shift = top.wrapping_sub(23);
        let half = 1u32.wrapping_shl(shift.wrapping_sub(1));
        let mut kept = mag.wrapping_shr(shift);
        let dropped = mag & 1u32.wrapping_shl(shift).wrapping_sub(1);
        if dropped > half || (dropped == half && kept & 1 == 1) {
            kept = kept.wrapping_add(1);
            if kept == 1 << 24 {
                kept >>= 1;
                exp = exp.wrapping_add(1);
            }
        }
        kept
    };
    let bits = (u32::from(v < 0) << 31) | (exp << 23) | (significand & 0x007f_ffff);
    f32::from_bits(bits)
}

/// 論理の座標に世界の変換を掛ける (行ベクトル x 行列)。丸めずに返す — 丸めは写像の最後に一度だけ。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 変換の結果 (単精度 — 実機の写像は単精度の逐次、xfprobe4-7 で確定) @test(sake::gdixform gdixform::the_gdixform_scenario_matches_windows)
/// - 変える: なし
#[must_use]
pub fn world_transform(m: &Xform, x: i32, y: i32) -> (f32, f32) {
    // 単精度の逐次 — xfprobe6/7 で実測: 3301030 x 7/11 は厳密なら 2100655 だが実機は 2100656
    // (f32 で前計算した比の積が f32 に丸まる形)。入力は int_f32 の変換を経る。
    let (xf, yf) = (int_f32(x), int_f32(y));
    let (m11, m12) = (f32::from_bits(m.m11), f32::from_bits(m.m12));
    let (m21, m22) = (f32::from_bits(m.m21), f32::from_bits(m.m22));
    let (dx, dy) = (f32::from_bits(m.dx), f32::from_bits(m.dy));
    (xf * m11 + yf * m21 + dx, xf * m12 + yf * m22 + dy)
}
