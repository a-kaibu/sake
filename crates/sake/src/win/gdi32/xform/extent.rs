//! 伸幅と原点の API — Set/Get/Offset/Scale の Window/Viewport の Ext/Org。
//! 前の値を書く位置は実機で測って API ごとに違う (gdixform.golden)。

use sake_cpu::integer::saturating_i32_from_i64;

use crate::end::End;
use crate::guest::Va;
use crate::win::api::TRUE;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;
use crate::win::{Reply, state};

use super::math::round_div;
use super::{DcState, Hgdi, MM_ANISOTROPIC, MM_ISOTROPIC, checked_dc};

/// DC を確かめて伸幅の今の値と写像の形を返す。DC でないハンドルは ERROR_INVALID_HANDLE で
/// graceful に 0 を返したあと `None` (membad プローブの setvporg.brush — org/ext は同じ族)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: DC なら (写像の形, 今の伸幅)。DC でないハンドルなら graceful の 0 を返したあと `None`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Ext, u32) -> Result<Option<(i32, (i32, i32))>, End>)]
fn extent_state(ctx: &mut Ctx<'_, '_, Gdi>, which: Ext, dc: u32) -> Result<Option<(i32, (i32, i32))>, End> {
    let Some(current) = checked_dc(ctx, dc)? else {
        return Ok(None);
    };
    let pair = match which {
        Ext::Window => (current.mapping.mode, current.mapping.window_ext),
        Ext::Viewport => (current.mapping.mode, current.mapping.viewport_ext),
    };
    Ok(Some(pair))
}

/// 伸幅の種類。
#[derive(Clone, Copy)]
enum Ext {
    Window,
    Viewport,
}

/// SIZE に対を書く。書けなければ access violation。
///
/// # 契約
/// - 拒む: 書けない番地なら `Reply::Raise` (実機は access violation — membad プローブの流儀)
/// - 後: 8 バイトの対を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, (i32, i32)) -> Result<Result<(), Reply>, End>)]
fn write_pair(ctx: &mut Ctx<'_, '_, Gdi>, addr: u32, pair: (i32, i32)) -> Result<Result<(), Reply>, End> {
    let bytes: Vec<u8> = crate::guest::le_bytes(&[pair.0, pair.1]);
    ctx.write_or_raise(Va::new(addr), &bytes)
}

/// # 契約
/// - 拒む: DC でないハンドルなら `Unsupported`
/// - 後: MM_ISOTROPIC か MM_ANISOTROPIC なら伸幅を変えて TRUE (ウィンドウの伸幅は
///   どちらかの軸が 0 だと FALSE で変えない — capsprobe)。MM_TEXT と固定モードでは
///   変えずに TRUE (kikizake xform mapmode-*)。前の伸幅は SIZE があれば書く。
///   DC でないハンドルは ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — SIZE だけ書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Ext, [u32; 4]) -> Result<Reply, End>)]
fn set_extent(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, which: Ext, [dc, x, y, old]: [u32; 4]) -> Result<Reply, End> {
    let Some((mode, previous)) = extent_state(ctx, which, dc)? else {
        return Ok(Reply::Return(0));
    };
    if old != 0 && let Err(reply) = write_pair(ctx, old, previous)? {
        return Ok(reply);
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
    let _ = api;
    let slot = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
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
/// - 拒む: `set_extent` に従う
/// - 後: ウィンドウの伸幅を変える (`set_extent`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_extent` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_window_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    set_extent(ctx, "SetWindowExtEx", Ext::Window, [args.0, args.1, args.2, args.3])
}

/// # 契約
/// - 拒む: `set_extent` に従う
/// - 後: ビューポートの伸幅を変える (`set_extent`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_extent` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_viewport_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    set_extent(ctx, "SetViewportExtEx", Ext::Viewport, [args.0, args.1, args.2, args.3])
}

/// # 契約
/// - 拒む: 書けない番地なら `Reply::Raise` (実機は access violation)
/// - 後: 伸幅を SIZE に書いて TRUE。書けなければ access violation、NULL なら FALSE。DC でなければ FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, fn(&DcState) -> (i32, i32), [u32; 2]) -> Result<Reply, End>)]
fn get_pair(ctx: &mut Ctx<'_, '_, Gdi>, select: fn(&DcState) -> (i32, i32), [dc, out]: [u32; 2]) -> Result<Reply, End> {
    let Some(current) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    let pair = select(current);
    if out == 0 {
        return Ok(Reply::Return(0));
    }
    Ok(ctx.write_or_raise(Va::new(out), &crate::guest::le_bytes(&[pair.0, pair.1]))?.err().unwrap_or(Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: `get_pair` に従う
/// - 後: ウィンドウの伸幅を書く (`get_pair`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_pair` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_window_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32)) -> Result<Reply, End> {
    get_pair(ctx, |current| current.mapping.window_ext, [args.0, args.1])
}

/// # 契約
/// - 拒む: `get_pair` に従う
/// - 後: ビューポートの伸幅を書く (`get_pair`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_pair` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_viewport_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32)) -> Result<Reply, End> {
    get_pair(ctx, |current| current.mapping.viewport_ext, [args.0, args.1])
}

/// # 契約
/// - 拒む: `get_pair` に従う
/// - 後: ウィンドウの原点を書く (`get_pair`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_pair` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_window_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32)) -> Result<Reply, End> {
    get_pair(ctx, |current| current.window, [args.0, args.1])
}

/// # 契約
/// - 拒む: `get_pair` に従う
/// - 後: ビューポートの原点を書く (`get_pair`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_pair` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_viewport_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32)) -> Result<Reply, End> {
    get_pair(ctx, |current| current.viewport, [args.0, args.1])
}

/// # 契約
/// - 拒む: 書けない POINT なら access violation
/// - 後: 前の原点を書き、原点を動かした値にして TRUE。DC でないハンドルは ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, bool, [u32; 4]) -> Result<Reply, End>)]
fn offset_origin(ctx: &mut Ctx<'_, '_, Gdi>, viewport: bool, [dc, x, y, old]: [u32; 4]) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの offsetvp.brush)。
    let Some(current) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    };
    let previous = if viewport { current.viewport } else { current.window };
    if old != 0 && let Err(reply) = write_pair(ctx, old, previous)? {
        return Ok(reply);
    }
    let slot = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let origin = if viewport { &mut slot.viewport } else { &mut slot.window };
    *origin = (origin.0.saturating_add(x.cast_signed()), origin.1.saturating_add(y.cast_signed()));
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: `offset_origin` に従う
/// - 後: ウィンドウの原点を動かす (`offset_origin`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `offset_origin` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn offset_window_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    offset_origin(ctx, false, [args.0, args.1, args.2, args.3])
}

/// # 契約
/// - 拒む: `offset_origin` に従う
/// - 後: ビューポートの原点を動かす (`offset_origin`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `offset_origin` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn offset_viewport_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    offset_origin(ctx, true, [args.0, args.1, args.2, args.3])
}

/// # 契約
/// - 拒む: 書けない SIZE なら `Reply::Raise` (実機は access violation)
/// - 後: MM_ISOTROPIC か MM_ANISOTROPIC なら伸幅を比で拡大縮小して TRUE。
///   分母が 0 か結果のウィンドウの伸幅が 0 なら FALSE で変えない。前の伸幅は SIZE があれば書く。
///   DC でないハンドルは ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Ext, [u32; 6]) -> Result<Reply, End>)]
fn scale_extent(ctx: &mut Ctx<'_, '_, Gdi>, which: Ext, [dc, xn, xd, yn, yd, old]: [u32; 6]) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの scalevp.brush)。
    let Some((mode, previous)) = extent_state(ctx, which, dc)? else {
        return Ok(Reply::Return(0));
    };
    let (xn, xd, yn, yd) = (xn.cast_signed(), xd.cast_signed(), yn.cast_signed(), yd.cast_signed());
    // MM_TEXT と固定モードでは前の値を書いて TRUE で終わる — 伸幅は変わらない (kikizake xform scalemode-0)。
    if mode != MM_ISOTROPIC && mode != MM_ANISOTROPIC {
        if old != 0 && let Err(reply) = write_pair(ctx, old, previous)? {
            return Ok(reply);
        }
        return Ok(Reply::Return(TRUE));
    }
    // ビューポートでは前の値を書いてから検査する (gdixform.golden: scale.zeroresult.old が 41 1 —
    // 零の結果でも旧値が出る)。ウィンドウでは検査してから書く (scaleprobe: win 3/4 1/4 では旧値が出ない)。
    if matches!(which, Ext::Viewport) && old != 0 && let Err(reply) = write_pair(ctx, old, previous)? {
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
    if matches!(which, Ext::Window) && old != 0 && let Err(reply) = write_pair(ctx, old, previous)? {
        return Ok(reply);
    }
    let slot = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    match which {
        Ext::Window => slot.mapping.window_ext = (nx, ny),
        Ext::Viewport => slot.mapping.viewport_ext = (nx, ny),
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: `scale_extent` に従う
/// - 後: ウィンドウの伸幅を拡大縮小する (`scale_extent`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `scale_extent` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn scale_window_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    scale_extent(ctx, Ext::Window, [args.0, args.1, args.2, args.3, args.4, args.5])
}

/// # 契約
/// - 拒む: `scale_extent` に従う
/// - 後: ビューポートの伸幅を拡大縮小する (`scale_extent`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `scale_extent` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn scale_viewport_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    scale_extent(ctx, Ext::Viewport, [args.0, args.1, args.2, args.3, args.4, args.5])
}
