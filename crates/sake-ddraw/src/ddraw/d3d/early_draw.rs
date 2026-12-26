//! Direct3D 5・6 の装置の描画とビューポートの消去。
//!
//! 描く前に、選んだビューポート・材料・光を Direct3D 7 の装置の状態に写し、描くのは Direct3D 7 の装置と同じ道にする。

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
use sake_ddraw_core::view::{lamp, material_fill, material_words};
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
    #[save(1)]
    kind: u32,
    /// 頂点の形。
    #[save(2)]
    fvf: u32,
    /// 頂点の数。
    #[save(3)]
    count: u32,
    /// 頂点の並び。
    #[save(4)]
    bytes: Vec<u8>,
    /// 始めたときの旗。
    #[save(6, absent = 0)]
    flags: u32,
    /// BeginIndexed で始めた組の索引。Begin の組には無い。
    #[save(5)]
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
        counts.vertices = counts.vertices.wrapping_add(vertices);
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

/// IDirect3DDevice2・3::Begin。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn begin(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, form, flags): (ComObject, ValueType, Flags, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::Begin";
    let core = core_of(ctx.dll(), this.0);
    let fvf = fvf_of(ctx.dll(), API, core, form.0)?;
    start(ctx.dll_mut(), API, core, flags.0, Batch { kind: kind.0, fvf, count: 0, bytes: Vec::new(), picks: None, flags: flags.0 })
}

/// IDirect3DDevice2・3::BeginIndexed。頂点はこの時に読み、索引を Index で集める。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn begin_indexed(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, form, vertices, count, flags): (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::BeginIndexed";
    let core = core_of(ctx.dll(), this.0);
    let fvf = fvf_of(ctx.dll(), API, core, form.0)?;
    let size = count.0.checked_mul(fvf_stride(fvf)).ok_or(unsupported(API, DdrawCase::OtherEarlyState))?;
    let bytes = read_in(ctx, API, vertices.get(), size)?;
    start(ctx.dll_mut(), API, core, flags.0, Batch { kind: kind.0, fvf, count: count.0, bytes, picks: Some(Vec::new()), flags: flags.0 })
}

/// 組を始める。End の前の二度目は DD_OK で始め直す (guest/d3d6pair.golden の scene)。頂点や索引を足した後の二度目は測っていない。
fn start(ddraw: &mut Ddraw, api: &'static str, core: u32, flags: u32, batch: Batch) -> Result<Reply, End> {
    let early = any_early_mut(ddraw, api, core)?;
    let filled = early.batch.as_ref().is_some_and(|open| match open.picks.as_ref() {
        Some(picks) => !picks.is_empty(),
        None => open.count != 0,
    });
    if flags & !FLAGS != 0 || filled {
        return Err(unsupported(api, DdrawCase::OtherEarlyState));
    }
    early.batch = Some(batch);
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::Vertex。組の外では E_INVALIDARG (guest/d3d6pair.golden の vertex)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn vertex(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::Vertex";
    let core = core_of(ctx.dll(), this.0);
    let Some(batch) = &any_early(ctx.dll(), API, core)?.batch else { return Ok(Reply::Return(E_INVALIDARG)) };
    if batch.picks.is_some() {
        return Err(unsupported(API, DdrawCase::OtherEarlyState));
    }
    let size = fvf_stride(batch.fvf);
    let bytes = read_in(ctx, API, given.get(), size)?;
    gather(any_early_mut(ctx.dll_mut(), API, core)?, &bytes);
    Ok(Reply::Return(DD_OK))
}

/// 開いている組に、頂点一つ分のバイト `bytes` を足す。
fn gather(early: &mut Early, bytes: &[u8]) {
    if let Some(batch) = &mut early.batch {
        batch.count = batch.count.saturating_add(1);
        batch.bytes.extend_from_slice(bytes);
    }
}

/// IDirect3DDevice2・3::Index。索引は WORD。組の外では E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn index(ctx: &mut Ctx<'_, '_, Ddraw>, (this, value): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::Index";
    let core = core_of(ctx.dll(), this.0);
    let Some(batch) = &mut any_early_mut(ctx.dll_mut(), API, core)?.batch else { return Ok(Reply::Return(E_INVALIDARG)) };
    let Some(picks) = &mut batch.picks else { return Err(unsupported(API, DdrawCase::OtherEarlyState)) };
    picks.push(low_half(value.0));
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::End。集めた頂点を DrawPrimitive と同じに描く。組の外と、何も集めていない組は E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn end(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::End";
    let core = core_of(ctx.dll(), this.0);
    let taken = any_early_mut(ctx.dll_mut(), API, core)?.batch.take();
    if flags.0 != 0 {
        return Err(unsupported(API, DdrawCase::OtherEarlyState));
    }
    let Some(Batch { kind, fvf, mut count, mut bytes, picks, flags: begun }) = taken else { return Ok(Reply::Return(E_INVALIDARG)) };
    let submitted = count;
    let mut unused = Vec::new();
    if let Some(picks) = picks {
        // 索引の並びは、索引の指す頂点を並べた描画と同じ。
        let Some(topology) = Topology::of(kind) else { return Err(unsupported(API, DdrawCase::OtherEarlyState)) };
        count = u32::clamped(picks.len());
        if Reading::drawn(topology, count) > count || topology == Topology::Points {
            return Err(unsupported(API, DdrawCase::OtherEarlyState));
        }
        let stride = usize::clamped(fvf_stride(fvf));
        let mut flat = Vec::new();
        let named: Vec<u8> = picks.iter().flat_map(|pick| pick.to_le_bytes()).collect();
        let whole: Vec<&[u8]> = bytes.chunks_exact(stride.max(1)).collect();
        unused = unpicked(&whole, &named).concat();
        for pick in picks {
            let at = usize::from(pick).saturating_mul(stride);
            let one = bytes.get(at..at.saturating_add(stride)).ok_or(unsupported(API, DdrawCase::IndexBeyondVertices))?;
            flat.extend_from_slice(one);
        }
        bytes = flat;
    }
    if count == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if let Some(error) = ready(ctx.dll_mut(), API, core, fvf, begun)? {
        return Ok(Reply::Return(error));
    }
    let drawn = draw_bytes(ctx, API, core, (kind, fvf, count), (&bytes, &unused))?;
    counted(ctx.dll_mut(), core, submitted, drawn)
}

/// 消去するビューポートの行き先。
enum Aim {
    /// 装置の番地と、背景の色。
    At { device: u32, color: u32 },
    /// 消去できない時の答え。
    Refused(u32),
}

/// 消去するビューポート `this` の装置に、視野を写す。装置に付いていなければ D3DERR_VIEWPORTHASNODEVICE、視野が決まっていなければ
/// D3DERR_VIEWPORTDATANOTSET (guest/d3d6odd.golden の clear lone と clear unset)。
fn aimed(ddraw: &mut Ddraw, api: &'static str, this: u32) -> Result<Aim, End> {
    let Some(Kind::Viewport(view)) = ddraw.objects.get(&this).map(|object| &object.kind) else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    let Some(at) = view.device else { return Ok(Aim::Refused(D3DERR_VIEWPORTHASNODEVICE)) };
    let Some(window) = view.window else { return Ok(Aim::Refused(D3DERR_VIEWPORTDATANOTSET)) };
    let color = match view.background.and_then(|handle| ddraw.objects.get(&handle)).map(|object| &object.kind) {
        Some(Kind::Material(material)) => material_fill(&material.words),
        Some(_) | None => 0,
    };
    let [x, y, width, height] = window.area;
    any_device7_mut(ddraw, api, at)?.viewport = [x, y, width, height, 0, 0x3f80_0000];
    Ok(Aim::At { device: at, color })
}

/// IDirect3DViewport3::Clear。描画先は背景の材料の拡散の色 (無ければ黒) で、深度は 1 で塗る。深度の面が無ければ、深度の旗は無いのと同じ
/// (guest/d3d6draw.golden の clear)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, DataLength, Va, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn clear_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, rects, flags): (ComObject, DataLength, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::Clear";
    let (device, color) = match aimed(ctx.dll_mut(), API, this.0)? {
        Aim::At { device, color } => (device, color),
        Aim::Refused(answer) => return Ok(Reply::Return(answer)),
    };
    // 描画先も深度も指さない旗は E_INVALIDARG (guest/d3d6odd.golden の clear)。
    if flags.0.trailing_zeros() >= 2 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if flags.0 > 3 {
        return Err(unsupported(API, DdrawCase::OtherClearFlags));
    }
    let target = any_device7(ctx.dll(), API, device)?.surface;
    let zbuffer = surface(ctx.dll(), API, target)?.zbuf();
    let flags = if zbuffer.is_some() { flags.0 } else { flags.0 & 1 };
    if count.0 == 0 || flags == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    // 背景の深度面があれば、深度は 1 でなく背景の深度面で塗る。
    let backdrop = viewport(ctx.dll(), API, this.0)?.depth.filter(|_| flags & 2 != 0);
    if backdrop.is_some_and(|backdrop| !backdrop.readable(ctx.dll())) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let answer = clear(ctx, (ComObject(device), count, rects, Flags(flags), Color(color), SingleBits(0x3f80_0000), Number(0)))?;
    if let (Some(backdrop), Some(zbuffer)) = (backdrop, zbuffer) {
        let view = viewport_of(any_device7(ctx.dll(), API, device)?.viewport);
        let areas = cleared_areas(ctx, API, (count, rects), view)?;
        paint(ctx, API, (backdrop.face, zbuffer), view, &areas)?;
    }
    Ok(answer)
}

/// IDirect3DViewport3::Clear2。深度の面が無いのに深度の旗があれば D3DERR_ZBUFFER_NOTPRESENT で、描画先も塗らない。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn clear2_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, rects, flags, color, z, stencil): (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End> {
    let device = match aimed(ctx.dll_mut(), "IDirect3DViewport3::Clear2", this.0)? {
        Aim::At { device, .. } => device,
        Aim::Refused(answer) => return Ok(Reply::Return(answer)),
    };
    if count.0 == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    // 背景の深度面を据えたビューポートの深度の Clear2 は E_INVALIDARG (guest/d3d6part.golden の clear2)。
    if flags.0 & 2 != 0 && viewport(ctx.dll(), "IDirect3DViewport3::Clear2", this.0)?.depth.is_some() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let target = any_device7(ctx.dll(), "IDirect3DViewport3::Clear2", device)?.surface;
    // 深度の面の無い描画先へのステンシルは Z バッファが無いと答え、描画先と一緒の知らない旗 8 は無視する (guest/d3d6odd.golden の clear2)。
    if flags.0 == 4 && surface(ctx.dll(), "IDirect3DViewport3::Clear2", target)?.zbuf().is_none() {
        return Ok(Reply::Return(D3DERR_ZBUFFER_NOTPRESENT));
    }
    let flags = if flags.0 == 9 { Flags(1) } else { flags };
    clear(ctx, (ComObject(device), count, rects, flags, color, z, stencil))
}
