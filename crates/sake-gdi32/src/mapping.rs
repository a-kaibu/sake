//! 座標の写像の関数: マッピングモード・グラフィックスモード・伸幅・原点・世界の変換・LPtoDP・DPtoLP・CombineTransform
//! (guest/gdixform.golden)。写像の計算は [`sake_raster::gdi::map`]。
//!
//! 描画の関数は、DC の写像が平行移動だけなら [`Shift`] で装置の座標にする。点を写すだけで写像の下の描画になる
//! LineTo・Rectangle・PatBlt は、[`Lay`] で他の写像でも描く。どちらも作れない写像の描画は `Unsupported`。

use sake_num::{Absent, OrAbsent};
use super::draw::written_origin;
use sake_raster::gdi::plane::Plane;
use sake_raster::geom::{Point, Size};
use sake_raster::gdi::map::{Bits, Graphics, Mapping, Matrix, Mode, Modify, Scaled, Side, combine};
use sake_num::Ratio;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{Coord, Factor, Hdc, Number};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::surface::Area;
use crate::{DcState, Gdi, Hgdi};
use sake::win::state;

use super::api::dc_ref_of;
use super::draw::origin_bytes;

/// 座標の写像の関数。
pub static APIS: [Api; 22] = [
    api!(Gdi32, "SetMapMode", set_map_mode),
    api!(Gdi32, "GetMapMode", get_map_mode),
    api!(Gdi32, "SetGraphicsMode", set_graphics_mode),
    api!(Gdi32, "GetGraphicsMode", get_graphics_mode),
    api!(Gdi32, "SetWindowExtEx", set_window_ext_ex),
    api!(Gdi32, "SetViewportExtEx", set_viewport_ext_ex),
    api!(Gdi32, "GetWindowExtEx", get_window_ext_ex),
    api!(Gdi32, "GetViewportExtEx", get_viewport_ext_ex),
    api!(Gdi32, "ScaleWindowExtEx", scale_window_ext_ex),
    api!(Gdi32, "ScaleViewportExtEx", scale_viewport_ext_ex),
    api!(Gdi32, "SetViewportOrgEx", set_viewport_org_ex),
    api!(Gdi32, "SetWindowOrgEx", portable set_window_org_ex),
    api!(Gdi32, "OffsetViewportOrgEx", offset_viewport_org_ex),
    api!(Gdi32, "OffsetWindowOrgEx", portable offset_window_org_ex),
    api!(Gdi32, "GetViewportOrgEx", get_viewport_org_ex),
    api!(Gdi32, "GetWindowOrgEx", get_window_org_ex),
    api!(Gdi32, "SetWorldTransform", set_world_transform),
    api!(Gdi32, "GetWorldTransform", get_world_transform),
    api!(Gdi32, "ModifyWorldTransform", modify_world_transform),
    api!(Gdi32, "CombineTransform", combine_transform),
    api!(Gdi32, "LPtoDP", lp_to_dp),
    api!(Gdi32, "DPtoLP", portable dp_to_lp),
];

/// GM_COMPATIBLE。
const GM_COMPATIBLE: u32 = 1;
/// GM_ADVANCED。
const GM_ADVANCED: u32 = 2;
/// XFORM のバイト数。
const XFORM_LEN: usize = 24;

/// 写像が平行移動だけの DC の、論理の点から装置の点へのずれ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shift(Point<i64>);

impl Shift {
    /// 論理の点の装置の点。
    pub(crate) fn point(self, x: i32, y: i32) -> Point<i64> {
        Point { x: i64::from(x).saturating_add(self.0.x), y: i64::from(y).saturating_add(self.0.y) }
    }

    /// 論理の点の列の装置の点。
    pub(crate) fn points<const N: usize>(self, points: [(i32, i32); N]) -> [(i64, i64); N] {
        points.map(|(x, y)| self.point(x, y)).map(|Point { x, y }| (x, y))
    }

    /// 論理の矩形 (左・上・右・下) を装置の座標にしたもの。
    pub(crate) fn area(self, [left, top, right, bottom]: [i32; 4]) -> Area {
        let [(left, top), (right, bottom)] = self.points([(left, top), (right, bottom)]);
        Area { left, top, right, bottom }
    }

    /// 同じずれの、点と箱の写し方。
    pub(crate) const fn plane(self) -> Plane {
        Plane::Shift(self.0)
    }
}

/// 点を写すだけで描ける描画の、論理の点の写し方。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Lay {
    /// 平行移動。
    Shift(Shift),
    /// 伸縮か裏返しのある写像。点ごとに LPtoDP と同じ丸めで写す。
    Mapped(Mapping, Bits),
}

impl Lay {
    /// 論理の点の装置の点。
    pub(crate) fn point(&self, x: i32, y: i32) -> Point<i64> {
        match self {
            Lay::Shift(shift) => shift.point(x, y),
            Lay::Mapped(map, bits) => {
                let Point { x, y } = map.to_device(Point { x, y }, *bits);
                Point { x: i64::from(x), y: i64::from(y) }
            }
        }
    }
}

impl DcState {
    /// 写像が平行移動だけなら、そのずれ。
    ///
    /// # 契約
    /// - 拒む: 伸縮・裏返し・世界の変換のある DC なら `Unsupported`
    /// - 後: 装置の点 = 論理の点 - ウィンドウの原点 + ビューポートの原点 @test(sake::guests gdixform::the_default_host_matches_windows)
    pub(crate) fn shift(&self, api: &'static str) -> Result<Shift, End> {
        self.place.map().shift().map(Shift).ok_or(unsupported(api, Gdi32Case::MappedDrawing))
    }

    /// 一点の画素 (SetPixel・GetPixel) の写し方。
    ///
    /// # 契約
    /// - 拒む: 世界の変換のある DC と、回転か傾けのある写像は `Unsupported`
    /// - 後: 平行移動だけならそのずれ、伸縮と裏返しは LPtoDP と同じ丸め @test(sake::guests mappoly::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビット幅はどちらでも (丸め方を選ぶだけ)
    #[flux_rs::spec(fn(&DcState, &str, Bits) -> Result<Lay, End>)]
    pub(crate) fn pixel_lay(&self, api: &'static str, bits: Bits) -> Result<Lay, End> {
        let map = self.place.map();
        if let Some(by) = map.shift() {
            return Ok(Lay::Shift(Shift(by)));
        }
        if !map.upright() || map.worldly() {
            return Err(unsupported(api, Gdi32Case::MappedDrawing));
        }
        let mut settled = *map;
        settled.settle();
        Ok(Lay::Mapped(settled, bits))
    }
}

/// # 契約
/// - 後: 動いているプログラムの幅の LPtoDP の丸め @test(sake::guests gdixform::the_default_host_matches_windows)
pub(crate) const fn bits(ctx: &Ctx<'_, '_, Gdi>) -> Bits {
    if ctx.view().is_wide() { Bits::Wide } else { Bits::Narrow }
}

/// NULL の DC を渡したときの最後のエラー (guest/gdixform.golden)。
#[derive(Clone, Copy)]
enum NullDc {
    /// ERROR_INVALID_PARAMETER (モードの切り替えと点の変換)。
    Parameter,
    /// ERROR_INVALID_HANDLE (伸幅・原点・世界の変換を置く API)。
    Handle,
    /// 変えない (値を読む API)。
    Kept,
}

/// DC `dc` の写像を変えて、`change` の値を返す。NULL の DC なら `null` の最後のエラーにして `None`。
fn changed<T>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, null: NullDc, change: impl FnOnce(&mut Mapping) -> T) -> Result<Option<T>, End> {
    if dc.0 == 0 {
        match null {
            NullDc::Parameter => ctx.set_last_error(WinError::INVALID_PARAMETER)?,
            NullDc::Handle => ctx.set_last_error(WinError::INVALID_HANDLE)?,
            NullDc::Kept => {}
        }
        return Ok(None);
    }
    dc_ref_of(ctx.dll(), api, dc.0)?;
    let slot = ctx.dll_mut().dc_state_mut(Hgdi(dc.0)).ok_or(state("DC が無い"))?;
    Ok(Some(slot.remap(change)))
}

/// `at` に `bytes` を書く。
fn told(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, at: Va, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.core().process, ctx.env(), at, bytes).or_unsupported(api, Gdi32Case::UnwritablePoint)
}

/// `at` が NULL でなければ POINT か SIZE を書く。
fn told_pair(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, at: Va, pair: (i32, i32)) -> Result<(), End> {
    if at.get() == 0 {
        return Ok(());
    }
    told(ctx, api, at, &origin_bytes(pair))
}

/// `at` の XFORM。
fn read_matrix(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, at: Va) -> Result<Matrix, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), at, XFORM_LEN).or_unsupported(api, Gdi32Case::UnreadableItem)?;
    let mut matrix = [0.0; 6];
    for (value, word) in matrix.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *value = f32::from_le_bytes(*word);
    }
    Ok(matrix)
}

/// XFORM のバイト列。
fn matrix_bytes(matrix: Matrix) -> [u8; XFORM_LEN] {
    let mut bytes = [0; XFORM_LEN];
    for (word, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(matrix) {
        *word = value.to_le_bytes();
    }
    bytes
}

/// 前のモードを返す。範囲の外の番号は 0 (最後のエラーは変えない)。
fn set_map_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (Hdc, Number)) -> Result<Reply, End> {
    let (width, height) = ctx.dll().windows.screen().size();
    let before = changed(ctx, "SetMapMode", dc, NullDc::Parameter, |map| Mode::new(mode.0).map(|mode| map.set_mode(mode, Size { width, height }).number()).absent(Absent::OutOfRange, 0))?;
    Ok(Reply::Return(before.absent(Absent::Omitted, 0)))
}

fn get_map_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    Ok(Reply::Return(dc_ref_of(ctx.dll(), "GetMapMode", dc.0)?.place().map().mode().number()))
}

/// 前のモードを返す。範囲の外の番号は ERROR_INVALID_PARAMETER で 0。
fn set_graphics_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (Hdc, Number)) -> Result<Reply, End> {
    let graphics = match mode.0 {
        GM_COMPATIBLE => Graphics::Compatible,
        GM_ADVANCED => Graphics::Advanced,
        _ => return ctx.fail(WinError::INVALID_PARAMETER, 0),
    };
    let before = changed(ctx, "SetGraphicsMode", dc, NullDc::Parameter, |map| map.set_graphics(graphics))?;
    Ok(Reply::Return(before.map(graphics_number).absent(Absent::Omitted, 0)))
}

const fn graphics_number(graphics: Graphics) -> u32 {
    match graphics {
        Graphics::Compatible => GM_COMPATIBLE,
        Graphics::Advanced => GM_ADVANCED,
    }
}

/// NULL の DC は 0 で、最後のエラーは変えない (guest/gfxmode.golden)。
fn get_graphics_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(graphics_number(dc_ref_of(ctx.dll(), "GetGraphicsMode", dc.0)?.place().map().graphics())))
}

/// 伸幅を置き、前の伸幅を SIZE に書く。
fn set_extent(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, side: Side, (dc, x, y, old): (Hdc, Coord, Coord, Va)) -> Result<Reply, End> {
    let Some(set) = changed(ctx, api, dc, NullDc::Handle, |map| map.set_extent(side, Size { width: x.0, height: y.0 }))? else {
        return Ok(Reply::Return(FALSE));
    };
    let (answer, before) = match set {
        Ok(before) => (TRUE, before),
        Err(before) => (FALSE, before),
    };
    told_pair(ctx, api, old, (before.width, before.height))?;
    Ok(Reply::Return(answer))
}

fn set_window_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Va)) -> Result<Reply, End> {
    set_extent(ctx, "SetWindowExtEx", Side::Window, args)
}

fn set_viewport_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Va)) -> Result<Reply, End> {
    set_extent(ctx, "SetViewportExtEx", Side::Viewport, args)
}

/// 読んだ伸幅を SIZE に書いて TRUE。
fn get_extent(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, side: Side, (dc, size): (Hdc, Va)) -> Result<Reply, End> {
    let Some(extent) = changed(ctx, api, dc, NullDc::Kept, |map| map.extent(side))? else {
        return Ok(Reply::Return(FALSE));
    };
    if size.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    told(ctx, api, size, &origin_bytes((extent.width, extent.height)))?;
    Ok(Reply::Return(TRUE))
}

fn get_window_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va)) -> Result<Reply, End> {
    get_extent(ctx, "GetWindowExtEx", Side::Window, args)
}

fn get_viewport_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va)) -> Result<Reply, End> {
    get_extent(ctx, "GetViewportExtEx", Side::Viewport, args)
}

/// 伸幅を掛ける。失敗したビューポートは前の伸幅を書き、ウィンドウは何も書かない。
fn scale_extent(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, side: Side, (dc, by, old): (Hdc, Size<Ratio>, Va)) -> Result<Reply, End> {
    let Some((scaled, unchanged)) = changed(ctx, api, dc, NullDc::Handle, |map| (map.scale_extent(side, by), map.extent(side)))? else {
        return Ok(Reply::Return(FALSE));
    };
    match scaled {
        Scaled::Done(before) => {
            told_pair(ctx, api, old, (before.width, before.height))?;
            Ok(Reply::Return(TRUE))
        }
        Scaled::Refused => {
            if side == Side::Viewport {
                told_pair(ctx, api, old, (unchanged.width, unchanged.height))?;
            }
            Ok(Reply::Return(FALSE))
        }
    }
}

fn scale_window_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x_num, x_den, y_num, y_den, old): (Hdc, Factor, Factor, Factor, Factor, Va)) -> Result<Reply, End> {
    scale_extent(ctx, "ScaleWindowExtEx", Side::Window, (dc, Size { width: Ratio { num: x_num.0, den: x_den.0 }, height: Ratio { num: y_num.0, den: y_den.0 } }, old))
}

fn scale_viewport_ext_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x_num, x_den, y_num, y_den, old): (Hdc, Factor, Factor, Factor, Factor, Va)) -> Result<Reply, End> {
    scale_extent(ctx, "ScaleViewportExtEx", Side::Viewport, (dc, Size { width: Ratio { num: x_num.0, den: x_den.0 }, height: Ratio { num: y_num.0, den: y_den.0 } }, old))
}

/// 原点を置くか動かし、前の原点を POINT に書いて TRUE。
fn move_origin(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, change: fn(&mut Mapping, Side, Point<i32>) -> Point<i32>, side: Side, (dc, x, y, old): (Hdc, Coord, Coord, Va)) -> Result<Reply, End> {
    let Some(before) = changed(ctx, api, dc, NullDc::Handle, |map| change(map, side, Point { x: x.0, y: y.0 }))? else {
        return Ok(Reply::Return(FALSE));
    };
    told_pair(ctx, api, old, (before.x, before.y))?;
    Ok(Reply::Return(TRUE))
}

fn set_viewport_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Va)) -> Result<Reply, End> {
    move_origin(ctx, "SetViewportOrgEx", Mapping::set_origin, Side::Viewport, args)
}

fn set_window_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Va)) -> Result<Reply, End> {
    move_origin(ctx, "SetWindowOrgEx", Mapping::set_origin, Side::Window, args)
}

fn offset_viewport_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Va)) -> Result<Reply, End> {
    move_origin(ctx, "OffsetViewportOrgEx", Mapping::offset_origin, Side::Viewport, args)
}

fn offset_window_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Va)) -> Result<Reply, End> {
    move_origin(ctx, "OffsetWindowOrgEx", Mapping::offset_origin, Side::Window, args)
}

/// 原点を POINT に書いて TRUE。DC でないか NULL の POINT なら何も書かず FALSE (どれも最後のエラーは変えない。
/// guest/formstay.golden)。
fn get_origin(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, side: Side, (dc, point): (Hdc, Va)) -> Result<Reply, End> {
    let origin = ctx.dll().dc_ref(Hgdi(dc.0)).map(|current| current.place().map().origin(side));
    let Some(origin) = written_origin(origin, point.get()) else { return Ok(Reply::Return(FALSE)) };
    told(ctx, api, point, &origin_bytes((origin.x, origin.y)))?;
    Ok(Reply::Return(TRUE))
}

fn get_viewport_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va)) -> Result<Reply, End> {
    get_origin(ctx, "GetViewportOrgEx", Side::Viewport, args)
}

fn get_window_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va)) -> Result<Reply, End> {
    get_origin(ctx, "GetWindowOrgEx", Side::Window, args)
}

fn set_world_transform(ctx: &mut Ctx<'_, '_, Gdi>, (dc, at): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "SetWorldTransform";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if at.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let matrix = read_matrix(ctx, API, at)?;
    let set = changed(ctx, API, dc, NullDc::Handle, |map| map.set_world(matrix))?;
    Ok(Reply::Return(if set == Some(true) { TRUE } else { FALSE }))
}

fn get_world_transform(ctx: &mut Ctx<'_, '_, Gdi>, (dc, at): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "GetWorldTransform";
    if dc.0 == 0 || at.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let world = dc_ref_of(ctx.dll(), API, dc.0)?.place().map().world();
    told(ctx, API, at, &matrix_bytes(world))?;
    Ok(Reply::Return(TRUE))
}

/// MWT_IDENTITY は行列を読まない。4 (MWT_SET) は SetWorldTransform と同じに置く (guest/gdixform.golden)。
fn modify_world_transform(ctx: &mut Ctx<'_, '_, Gdi>, (dc, at, mode): (Hdc, Va, Number)) -> Result<Reply, End> {
    const API: &str = "ModifyWorldTransform";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let how = match mode.0 {
        1 => Some(Modify::Reset),
        2 => Some(Modify::Before),
        3 => Some(Modify::After),
        4 => None,
        _ => return Ok(Reply::Return(FALSE)),
    };
    if how != Some(Modify::Reset) && at.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let matrix = if how == Some(Modify::Reset) { sake_raster::gdi::map::IDENTITY } else { read_matrix(ctx, API, at)? };
    let set = changed(ctx, API, dc, NullDc::Handle, |map| match how {
        Some(how) => map.modify_world(matrix, how),
        None => map.set_world(matrix),
    })?;
    Ok(Reply::Return(if set == Some(true) { TRUE } else { FALSE }))
}

fn combine_transform(ctx: &mut Ctx<'_, '_, Gdi>, (out, first, then): (Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CombineTransform";
    if out.get() == 0 || first.get() == 0 || then.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let (first, then) = (read_matrix(ctx, API, first)?, read_matrix(ctx, API, then)?);
    told(ctx, API, out, &matrix_bytes(combine(first, then)))?;
    Ok(Reply::Return(TRUE))
}

/// `points` の `count` 個の POINT を `map` で写して書き戻す。写せない点があれば何も書かず偽。
fn convert(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (points, count): (Va, Number), map: impl Fn(Point<i32>) -> Option<Point<i32>>) -> Result<bool, End> {
    let len = usize::try_from(count.0.cast_signed()).map_err(|_| unsupported(api, Gdi32Case::NegativeLength))?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), points, len.saturating_mul(8)).or_unsupported(api, Gdi32Case::UnreadablePoint)?;
    let mut out = Vec::with_capacity(bytes.len());
    for [a, b, c, d, e, f, g, h] in bytes.as_chunks::<8>().0 {
        let Some(mapped) = map(Point { x: i32::from_le_bytes([*a, *b, *c, *d]), y: i32::from_le_bytes([*e, *f, *g, *h]) }) else {
            return Ok(false);
        };
        out.extend(origin_bytes((mapped.x, mapped.y)));
    }
    told(ctx, api, points, &out)?;
    Ok(true)
}

/// 点を変換する前に写像を整えて、その写し。NULL の DC なら ERROR_INVALID_PARAMETER で `None`。
fn settled(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc) -> Result<Option<Mapping>, End> {
    changed(ctx, api, dc, NullDc::Parameter, |map| {
        map.settle();
        *map
    })
}

/// 32 ビットのプログラムの次の点は、切り捨てて写す (GDI.MAP.ROUNDX86)。
fn lp_to_dp(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, Number)) -> Result<Reply, End> {
    const API: &str = "LPtoDP";
    let bits = bits(ctx);
    let Some(map) = settled(ctx, API, dc)? else {
        return Ok(Reply::Return(FALSE));
    };
    let converted = convert(ctx, API, (points, count), |point| Some(map.to_device(point, bits)))?;
    changed(ctx, API, dc, NullDc::Parameter, Mapping::warm)?;
    Ok(Reply::Return(if converted { TRUE } else { FALSE }))
}

/// 写像が戻せなければ、点を変えず FALSE。
fn dp_to_lp(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, Number)) -> Result<Reply, End> {
    const API: &str = "DPtoLP";
    let Some(map) = settled(ctx, API, dc)? else {
        return Ok(Reply::Return(FALSE));
    };
    let converted = convert(ctx, API, (points, count), |point| map.to_logical(point))?;
    Ok(Reply::Return(if converted { TRUE } else { FALSE }))
}
