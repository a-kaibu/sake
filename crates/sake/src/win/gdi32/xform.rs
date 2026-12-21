//! 座標の対応付け: マッピングモードとウィンドウ/ビューポートの伸幅、世界の変換、LPtoDP/DPtoLP。
//! kikizake xform スイートの実機オラクルが規則の権威 (ローカルの測定キャンペーン xfprobe 群で確定した
//! 単精度の逐次算術 — 入力は int_f32 に丸まり、伸幅の比は f32 で前計算した積、丸めは最後に一度だけ半は上へ)。

use sake_cpu::integer::saturating_i32_from_i64;

use crate::guest::Va;
use super::api::dc_ref_of;
use super::{DcState, Hgdi};
use crate::end::End;
use crate::win::api::{Api, TRUE, api};
use crate::win::env::abi::{self, Guest};
use crate::win::error::WinError;
use crate::win::{Reply, state};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

mod extent;
mod math;

pub(crate) use math::{dp_to_logical, int_f32, round_half_up, world_transform};
use math::multiply_xform;
pub(in crate::win::gdi32) use extent::{
    get_viewport_ext_ex, get_viewport_org_ex, get_window_ext_ex, get_window_org_ex, offset_viewport_org_ex,
    offset_window_org_ex, scale_viewport_ext_ex, scale_window_ext_ex, set_viewport_ext_ex, set_window_ext_ex,
};

/// 座標の対応付けの関数。
pub static APIS: [Api; 20] = [
    api!(Gdi32, "SetMapMode", set_map_mode),
    api!(Gdi32, "GetMapMode", get_map_mode),
    api!(Gdi32, "SetGraphicsMode", set_graphics_mode),
    api!(Gdi32, "GetGraphicsMode", get_graphics_mode),
    api!(Gdi32, "SetWindowExtEx", set_window_ext_ex),
    api!(Gdi32, "SetViewportExtEx", set_viewport_ext_ex),
    api!(Gdi32, "GetWindowExtEx", get_window_ext_ex),
    api!(Gdi32, "GetViewportExtEx", get_viewport_ext_ex),
    api!(Gdi32, "GetWindowOrgEx", get_window_org_ex),
    api!(Gdi32, "GetViewportOrgEx", get_viewport_org_ex),
    api!(Gdi32, "OffsetWindowOrgEx", offset_window_org_ex),
    api!(Gdi32, "OffsetViewportOrgEx", offset_viewport_org_ex),
    api!(Gdi32, "ScaleWindowExtEx", scale_window_ext_ex),
    api!(Gdi32, "ScaleViewportExtEx", scale_viewport_ext_ex),
    api!(Gdi32, "SetWorldTransform", set_world_transform),
    api!(Gdi32, "GetWorldTransform", get_world_transform),
    api!(Gdi32, "ModifyWorldTransform", modify_world_transform),
    api!(Gdi32, "CombineTransform", combine_transform),
    api!(Gdi32, "LPtoDP", lp_to_dp),
    api!(Gdi32, "DPtoLP", dp_to_lp),
];

/// MM_TEXT。
pub(super) const MM_TEXT: i32 = 1;

/// MM_ISOTROPIC。
pub(super) const MM_ISOTROPIC: i32 = 7;

/// MM_ANISOTROPIC。
pub(super) const MM_ANISOTROPIC: i32 = 8;

/// ゲストの XFORM (変換の行列) — 成分は単精度の浮動小数点のビットのまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xform {
    /// 1 行 1 列。
    pub m11: u32,
    /// 1 行 2 列。
    pub m12: u32,
    /// 2 行 1 列。
    pub m21: u32,
    /// 2 行 2 列。
    pub m22: u32,
    /// 平行移動の x。
    pub dx: u32,
    /// 平行移動の y。
    pub dy: u32,
}

impl Xform {
    /// 単位行列。
    pub const IDENTITY: Xform = Xform { m11: 0x3F80_0000, m12: 0, m21: 0, m22: 0x3F80_0000, dx: 0, dy: 0 };

    /// 単位行列かどうか。
    ///
    /// # 契約
    /// - 後: 単位行列なら `true` @test(the_gdi_scenario_matches_windows)
    ///
    /// 篩型で絞らない: 整数はどの値でも (ビットを比べるだけ)
    #[flux_rs::spec(fn(&Self) -> bool)]
    #[must_use]
    pub fn is_identity(&self) -> bool {
        *self == Xform::IDENTITY
    }
}

/// 写像の状態 (マッピングモード・伸幅・世界の変換)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// マッピングモード (SetMapMode の値。作ったときは MM_TEXT = 1)。
    pub mode: i32,
    /// ウィンドウの伸幅。
    pub window_ext: (i32, i32),
    /// ビューポートの伸幅。
    pub viewport_ext: (i32, i32),
    /// グラフィックスモード (SetGraphicsMode の値。作ったときは GM_COMPATIBLE = 1)。
    pub graphics: i32,
    /// 世界の変換 (作ったときは単位行列)。
    pub world: Xform,
    /// ビューポートの伸幅を自分で据えたか (MM_ISOTROPIC の調整のタイミングに使う)。
    pub viewport_explicit: bool,
    /// ウィンドウの伸幅を自分で据えたか (MM_ISOTROPIC の調整のタイミングに使う)。
    pub window_explicit: bool,
}

impl Mapping {
    /// 作ったときの写像 (MM_TEXT・1:1・GM_COMPATIBLE・単位行列)。
    pub const INITIAL: Mapping = Mapping { mode: 1, window_ext: (1, 1), viewport_ext: (1, 1), graphics: 1, world: Xform::IDENTITY, viewport_explicit: false, window_explicit: false };
}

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

/// DC を確かめる。DC でないハンドルは ERROR_INVALID_HANDLE で graceful に 0 を返したあと `None`
/// (membad プローブの setworld.brush — org/ext/world は同じ族)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: DC なら状態。DC でないハンドルなら graceful の 0 を返したあと `None`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<Option<DcState>, End>)]
pub(super) fn checked_dc(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32) -> Result<Option<DcState>, End> {
    let Some(current) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return match ctx.fail(WinError::INVALID_HANDLE, 0) {
            Ok(_) => Ok(None),
            Err(end) => Err(end),
        };
    };
    Ok(Some(current.clone()))
}

/// DC を確かめて GM_ADVANCED の写像なら状態を返す。DC でないハンドルは ERROR_INVALID_HANDLE で
/// graceful に 0、GM_ADVANCED でなければ `None` (呼び出し側は 0 を返す — kikizake xform world-0)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: DC で GM_ADVANCED なら状態。DC でないハンドルなら graceful の 0 を返したあと `None`、
///   GM_ADVANCED でなければ `None`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<Option<DcState>, End>)]
fn advanced_dc(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32) -> Result<Option<DcState>, End> {
    let Some(current) = checked_dc(ctx, dc)? else {
        return Ok(None);
    };
    if current.mapping.graphics != 2 {
        return Ok(None);
    }
    Ok(Some(current))
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_PARAMETER で 0。1 から 8 の形なら前の形を返して形を変える
///   (固定モード 2-7 では伸幅は画面から決まる値に、MM_TEXT では (1,1) に戻る — kikizake xform mapmode-*)。
///   範囲の外の形は 0 を返して変えない @test(sake::guests mapmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_map_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetMapMode";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let mode = mode.cast_signed();
    let previous = dc_ref_of(ctx.dll(), API, dc)?.mapping.mode;
    if !(1..=8).contains(&mode) {
        return Ok(Reply::Return(0));
    }
    let slot = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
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
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_PARAMETER で 0。他は DC の形 (最後のエラーは変えない) @test(sake::guests mapmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_map_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetMapMode";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let current = dc_ref_of(ctx.dll(), API, dc)?;
    Ok(Reply::Return(current.mapping.mode.cast_unsigned()))
}

/// # 契約
/// - 拒む: DC でないハンドルなら `Unsupported`
/// - 後: 1 か 2 なら前の形を返して描画の形を変える。他は 0 を返して変えない。DC でないハンドルは 0 と ERROR_INVALID_PARAMETER
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_graphics_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetGraphicsMode";
    let mode = mode.cast_signed();
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの setgfxmode.brush)。
    let Some(previous_state) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    let previous = previous_state.mapping.graphics;
    let _ = API;
    if !(1..=2).contains(&mode) {
        return Ok(Reply::Return(0));
    }
    ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.mapping.graphics = mode;
    Ok(Reply::Return(previous.cast_unsigned()))
}

/// # 契約
/// - 拒む: なし
/// - 後: 描画の形を返す。DC でないハンドルなら 0
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_graphics_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    let Some(current) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    Ok(Reply::Return(current.mapping.graphics.cast_unsigned()))
}

/// ゲストの XFORM を読む (24 バイト)。
///
/// # 契約
/// - 拒む: 読めない番地なら `Reply::Raise` (実機は access violation)
/// - 後: 読めれば行列
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<Result<Xform, Reply>, End>)]
fn read_xform(ctx: &mut Ctx<'_, '_, Gdi>, addr: u32) -> Result<Result<Xform, Reply>, End> {
    let words = match ctx.read_or_raise::<[u32; 6]>(Va::new(addr))? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok(Xform { m11: words[0], m12: words[1], m21: words[2], m22: words[3], dx: words[4], dy: words[5] }))
}

/// XFORM のバイト列。
///
/// # 契約
/// - 後: 24 バイトの列
///
/// 篩型で絞らない: 整数はどの値でも (並べるだけ)
#[flux_rs::spec(fn(&Xform) -> Vec<u8>)]
#[must_use]
fn xform_bytes(x: &Xform) -> Vec<u8> {
    [x.m11, x.m12, x.m21, x.m22, x.dx, x.dy].iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// # 契約
/// - 拒む: 読めない XFORM なら access violation
/// - 後: GM_ADVANCED なら読めた行列で世界の変換を書き換えて TRUE。GM_ADVANCED でない・NULL・読めなければ FALSE
///   (kikizake xform world-0: 既定の GM_COMPATIBLE では setxform 0)。DC でないハンドルは ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_world_transform(ctx: &mut Ctx<'_, '_, Gdi>, (dc, addr): (u32, u32)) -> Result<Reply, End> {
    if advanced_dc(ctx, dc)?.is_none() {
        return Ok(Reply::Return(0));
    }
    if addr == 0 {
        return Ok(Reply::Return(0));
    }
    let xform = match read_xform(ctx, addr)? {
        Ok(xform) => xform,
        Err(reply) => return Ok(reply),
    };
    ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.mapping.world = xform;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 書けない XFORM なら access violation
/// - 後: 世界の変換を XFORM に書いて TRUE。DC でないハンドルなら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_world_transform(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (u32, u32)) -> Result<Reply, End> {
    let Some(current) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    let world = current.mapping.world;
    if out == 0 {
        return Ok(Reply::Return(0));
    }
    Ok(ctx.write_or_raise(Va::new(out), &xform_bytes(&world))?.err().unwrap_or(Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: 読めない XFORM なら access violation
/// - 後: 形に従って世界の変換を変えて TRUE: 1 (MWT_IDENTITY) は単位行列、
///   2 (MWT_LEFTMULTIPLY) は左から、3 (MWT_RIGHTMULTIPLY) は右から掛ける。GM_ADVANCED でなければ・他は 0。
///   DC でないハンドルは ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn modify_world_transform(ctx: &mut Ctx<'_, '_, Gdi>, (dc, addr, mode): (u32, u32, u32)) -> Result<Reply, End> {
    if advanced_dc(ctx, dc)?.is_none() {
        return Ok(Reply::Return(0));
    }
    if mode == 1 {
        ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.mapping.world = Xform::IDENTITY;
        return Ok(Reply::Return(TRUE));
    }
    if mode != 2 && mode != 3 {
        return Ok(Reply::Return(0));
    }
    if addr == 0 {
        return Ok(Reply::Return(0));
    }
    let xform = match read_xform(ctx, addr)? {
        Ok(xform) => xform,
        Err(reply) => return Ok(reply),
    };
    let Some(current_dc) = ctx.dll().dc_ref(Hgdi(dc)).cloned() else {
        return Ok(Reply::Return(0));
    };
    let current = current_dc.mapping.world;
    let product = if mode == 2 { multiply_xform(&xform, &current) } else { multiply_xform(&current, &xform) };
    ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.mapping.world = product;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 読めない XFORM なら access violation
/// - 後: 2 つの行列の積を out に書いて TRUE。読めなければ FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn combine_transform(ctx: &mut Ctx<'_, '_, Gdi>, (out, a_addr, b_addr): (u32, u32, u32)) -> Result<Reply, End> {
    let a = match read_xform(ctx, a_addr)? {
        Ok(xform) => xform,
        Err(reply) => return Ok(reply),
    };
    let b = match read_xform(ctx, b_addr)? {
        Ok(xform) => xform,
        Err(reply) => return Ok(reply),
    };
    if out == 0 {
        return Ok(Reply::Return(0));
    }
    Ok(ctx.write_or_raise(Va::new(out), &xform_bytes(&multiply_xform(&a, &b)))?.err().unwrap_or(Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: 読めない・書けない点なら access violation
/// - 後: 点の列を写して TRUE。DC でないハンドルは ERROR_INVALID_PARAMETER で 0。
///   count が 100 万を超えるか NULL の列は FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, [u32; 3], bool) -> Result<Reply, End>)]
fn convert_points(ctx: &mut Ctx<'_, '_, Gdi>, [dc, points, count]: [u32; 3], forward: bool) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの dptolp.brush)。
    let Some(current) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    let state_copy = current.clone();
    let count = crate::guest::host_len(count);
    if count == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if count > 1_000_000 || points == 0 {
        return Ok(Reply::Return(0));
    }
    let len = count.checked_mul(8).ok_or(state("点の列の長さ"))?;
    let buf = abi::read_vec(ctx.core().process, ctx.env(), Va::new(points), len).or_raise(ctx.at())?;
    let buf = match buf {
        Ok(buf) => buf,
        Err(reply) => return Ok(reply),
    };
    let mut out = Vec::with_capacity(len);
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
    Ok(ctx.write_or_raise(Va::new(points), &out)?.err().unwrap_or(Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: `convert_points` に従う
/// - 後: 点の列を論理の座標から装置の座標に写す (`convert_points`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `convert_points` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn lp_to_dp(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32)) -> Result<Reply, End> {
    convert_points(ctx, [args.0, args.1, args.2], true)
}

/// # 契約
/// - 拒む: `convert_points` に従う
/// - 後: 点の列を装置の座標から論理の座標に写す (`convert_points`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `convert_points` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn dp_to_lp(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32)) -> Result<Reply, End> {
    convert_points(ctx, [args.0, args.1, args.2], false)
}
