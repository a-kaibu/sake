//! Direct3D 5・6 の装置の描画とビューポートの消去。
//!
//! 描く前に、選んだビューポート・材料・光を Direct3D 7 の装置の状態に写し、描くのは Direct3D 7 の装置と同じ道にする。

mod immediate;
mod viewport;
pub(in crate::ddraw) use immediate::{begin, begin_indexed, vertex, index, end};
pub(in crate::ddraw) use viewport::{clear_viewport, clear2_viewport};

use sake_ddraw_core::buffers::{Run, gathered};
use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Color, ComObject, DataLength, Flags, Number, SingleBits, ValueType};
use sake::win::ctx::Ctx;
use sake_ddraw_core::devices::Edition;
use sake_ddraw_core::figures::{Reading, Topology};
use sake_ddraw_core::states::state_default;
use sake_ddraw_core::view::{clearable, lamp, material_fill, material_words};
use sake_ddraw_core::vertices::unpicked;
use sake_num::{Clamped, low_half};
use sake_raster::fixed3d::fvf_stride;
use sake_save::Save;

use super::backdrop::paint;
use super::draw::{clear, cleared_areas, draw_bytes, draw_indexed_primitive, draw_primitive, draw_indexed_primitive_strided, draw_primitive_strided};
use super::early::{any_early, any_early_mut};
use super::render::viewport_of;
use super::view::viewport;
use crate::ddraw::Early;
use super::{any_device7, any_device7_mut};
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, E_INVALIDARG, read_in, surface};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::refs::core_of;
use crate::ddraw::{Kind, Rasterizer};

/// 視野を決めていないビューポート。
const D3DERR_VIEWPORTDATANOTSET: u32 = 0x8876_0305;
/// 描画の旗のうち、答えを測ったもの: DONOTCLIP と DONOTUPDATEEXTENTS。画素は変わらない (guest/d3d6draw.golden の placed/noclip と unlit flag)。
const D3DERR_VIEWPORTHASNODEVICE: u32 = 0x8876_0306;
const D3DERR_ZBUFFER_NOTPRESENT: u32 = 0x8876_0816;
const D3DDP_DONOTCLIP: u32 = 4;
const D3DDP_DONOTUPDATEEXTENTS: u32 = 8;
const FLAGS: u32 = D3DDP_DONOTCLIP | D3DDP_DONOTUPDATEEXTENTS;
/// Direct3D 7 からある番号の状態の始まり。
const LATER: usize = 136;

/// Begin から End の間に渡された頂点。
#[derive(Debug, Save)]
pub(crate) struct Batch {
    /// 図形の種類。
    kind: u32,
    /// 頂点の形。
    fvf: u32,
    /// 頂点の数。
    count: u32,
    /// 頂点の並び。
    bytes: Vec<u8>,
    /// 始めたときの旗。
    flags: u32,
    /// BeginIndexed で始めた組の索引。Begin の組には無い。
    picks: Option<Vec<u16>>,
}

/// 頂点の形: Direct3D 5 の番号 (D3DVERTEX・D3DLVERTEX・D3DTLVERTEX) か、Direct3D 6 の FVF。知らない番号は `End`。
fn fvf_of(ddraw: &Ddraw, api: &'static str, this: u32, form: u32) -> Result<u32, End> {
    Ok(match (any_early(ddraw, api, core_of(ddraw, this))?.edition, form) {
        (Edition::Third, fvf) => fvf,
        (Edition::First { .. } | Edition::Second, 1) => 0x112,
        (Edition::First { .. } | Edition::Second, 2) => 0x1e2,
        (Edition::First { .. } | Edition::Second, 3) => 0x1c4,
        (Edition::First { .. } | Edition::Second, _) => return Err(unsupported(api, DdrawCase::OtherPositionFvf)),
    })
}

/// FVF `fvf` の頂点を描く前に、ビューポート・材料・光を装置の状態に写す。描けるなら `None`、視野の決まっていないビューポートなら
/// D3DERR_VIEWPORTDATANOTSET。選んだビューポートの無い装置は実機が壊れるので扱わない。
///
/// 実機: 光を当てるのは、法線のある頂点を、材料を据えて描くときだけ。材料が無ければ白で描く (guest/d3d6draw.golden の no material)。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32, u32, u32) -> Result<Option<u32>, End>)]
pub(super) fn ready(ddraw: &mut Ddraw, api: &'static str, core: u32, fvf: u32, flags: u32) -> Result<Option<u32>, End> {
    let current = any_early(ddraw, api, core)?.current.ok_or(unsupported(api, DdrawCase::OtherDirectDrawKind))?;
    ready_with(ddraw, api, core, current, fvf, flags)
}

/// ビューポート `current` で描く [`ready`]。IDirect3DDevice::Execute は描くビューポートを引数で受ける。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32, u32, u32, u32) -> Result<Option<u32>, End>)]
pub(super) fn ready_with(ddraw: &mut Ddraw, api: &'static str, core: u32, current: u32, fvf: u32, flags: u32) -> Result<Option<u32>, End> {
    if flags & !FLAGS != 0 {
        return Err(unsupported(api, DdrawCase::NonzeroFlag));
    }
    let device = any_device7(ddraw, api, core)?;
    let early = any_early(ddraw, api, core)?;
    let [_, handle, ambient, ..] = early.light_states;
    // 法線と色の両方ある頂点は、答えを測っていない。
    if (fvf & 0x10 != 0 && fvf & 0xc0 != 0) || !device.rasterizer.draws_in_software() {
        return Err(unsupported(api, DdrawCase::OtherEarlyState));
    }
    let Some(Kind::Viewport(view)) = ddraw.objects.get(&current).map(|object| &object.kind) else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    let Some(window) = view.window else { return Ok(Some(D3DERR_VIEWPORTDATANOTSET)) };
    let material = match ddraw.objects.get(&handle).map(|object| &object.kind) {
        Some(Kind::Material(material)) => Some(material_words(&material.words)),
        Some(_) | None => None,
    };
    let mut lamps = Vec::new();
    let mut seconds = Vec::new();
    for at in &view.lights {
        let Some(Kind::Light(light)) = ddraw.objects.get(at).map(|object| &object.kind) else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
        if let Some(words) = lamp(&light.words) {
            lamps.push((0, words, true));
            seconds.push(light.words.len() >= sake_ddraw_core::view::LIGHT2_WORDS);
        }
    }
    let lit = material.is_some() && fvf & 0x10 != 0;
    let early = any_early_mut(ddraw, api, core)?;
    early.seconds = seconds;
    early.tracked = (flags & D3DDP_DONOTCLIP == 0, flags & D3DDP_DONOTUPDATEEXTENTS == 0);
    let device = any_device7_mut(ddraw, api, core)?;
    let [x, y, width, height] = window.area;
    device.viewport = [x, y, width, height, 0, 0x3f80_0000];
    device.lights = lamps;
    if let Some(material) = material {
        device.material = material;
    }
    for (index, slot) in device.states.iter_mut().enumerate().skip(LATER) {
        *slot = match index {
            137 => u32::from(lit),
            139 => ambient,
            145 | 146 => 0,
            _ => state_default(Rasterizer::Rgb, index).absent(Absent::Unset, 0),
        };
    }
    Ok(None)
}

/// 頂点を渡して描く装置 `this` の本体と頂点の形。描く支度ができなければ、その答え。
fn prepared(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, form: u32, flags: u32) -> Result<Result<(u32, u32), u32>, End> {
    let core = core_of(ctx.dll(), this);
    let fvf = fvf_of(ctx.dll(), api, core, form)?;
    Ok(match ready(ctx.dll_mut(), api, core, fvf, flags)? {
        Some(answer) => Err(answer),
        None => Ok((core, fvf)),
    })
}

/// 描けたら、渡した頂点の数を統計に足す。
pub(super) fn counted(ddraw: &mut Ddraw, core: u32, vertices: u32, drawn: Reply) -> Result<Reply, End> {
    if matches!(drawn, Reply::Return(DD_OK)) {
        let counts = &mut any_early_mut(ddraw, "IDirect3DDevice3::DrawPrimitive", core)?.counts;
        counts.submit(vertices);
    }
    Ok(drawn)
}

/// IDirect3DDevice2・3::DrawPrimitive。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_primitive_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, form, vertices, count, flags): (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End> {
    match prepared(ctx, "IDirect3DDevice3::DrawPrimitive", this.0, form.0, flags.0)? {
        Ok((core, fvf)) => {
            let drawn = draw_primitive(ctx, (ComObject(core), kind, Flags(fvf), vertices, count, Flags(0)))?;
            counted(ctx.dll_mut(), core, count.0, drawn)
        }
        Err(answer) => Ok(Reply::Return(answer)),
    }
}

/// IDirect3DDevice2・3::DrawIndexedPrimitive。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_indexed_primitive_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, form, vertices, count, indices, index_count, flags): (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags)) -> Result<Reply, End> {
    match prepared(ctx, "IDirect3DDevice3::DrawIndexedPrimitive", this.0, form.0, flags.0)? {
        Ok((core, fvf)) => {
            let drawn = draw_indexed_primitive(ctx, (ComObject(core), kind, Flags(fvf), vertices, count, indices, index_count, Flags(0)))?;
            counted(ctx.dll_mut(), core, count.0, drawn)
        }
        Err(answer) => Ok(Reply::Return(answer)),
    }
}

/// IDirect3DDevice3::DrawPrimitiveStrided。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_primitive_strided_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, form, data, count, flags): (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End> {
    match prepared(ctx, "IDirect3DDevice3::DrawPrimitiveStrided", this.0, form.0, flags.0)? {
        Ok((core, fvf)) => {
            let drawn = draw_primitive_strided(ctx, (ComObject(core), kind, Flags(fvf), data, count, Flags(0)))?;
            counted(ctx.dll_mut(), core, count.0, drawn)
        }
        Err(answer) => Ok(Reply::Return(answer)),
    }
}

/// IDirect3DDevice3::DrawIndexedPrimitiveStrided。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_indexed_primitive_strided_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, form, data, count, indices, index_count, flags): (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags)) -> Result<Reply, End> {
    match prepared(ctx, "IDirect3DDevice3::DrawIndexedPrimitiveStrided", this.0, form.0, flags.0)? {
        Ok((core, fvf)) => {
            let drawn = draw_indexed_primitive_strided(ctx, (ComObject(core), kind, Flags(fvf), data, count, indices, index_count, Flags(0)))?;
            counted(ctx.dll_mut(), core, count.0, drawn)
        }
        Err(answer) => Ok(Reply::Return(answer)),
    }
}
