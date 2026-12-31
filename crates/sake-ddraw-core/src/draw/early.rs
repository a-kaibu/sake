//! Direct3D 5・6 の装置の描画。
//!
//! 描く前に、選んだビューポート・材料・光を Direct3D 7 の装置の状態に写し、描くのは Direct3D 7 の装置と同じ道にする。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, DataLength, Flags, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::arrays::Indices;
use super::meshed::{self, Meshed, meshed};
use super::primitives::{Buffered, Take, draw_buffer};
use super::{Painting, Shown};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_VIEWPORTDATANOTSET, DD_OK};
use crate::devices::{Edition, Rasterizer};
use crate::objects::{Kind, Table};
use crate::states::state_default;
use crate::view::{LIGHT2_WORDS, lamp, material_words};

const D3DDP_DONOTCLIP: u32 = 4;
const D3DDP_DONOTUPDATEEXTENTS: u32 = 8;
pub(super) const FLAGS: u32 = D3DDP_DONOTCLIP | D3DDP_DONOTUPDATEEXTENTS;
/// Direct3D 7 からある番号の状態の始まり。
const LATER: usize = 136;

fn refused(case: DdrawCase) -> Halt {
    Halt::Refused(case.into())
}

/// 頂点の形: Direct3D 5 の番号 (D3DVERTEX・D3DLVERTEX・D3DTLVERTEX) か、Direct3D 6 の FVF。知らない番号は扱わない。
pub(super) fn fvf_of(table: &Table, this: u32, form: u32) -> Result<u32, Halt> {
    Ok(match (table.early_of(table.core_of(this))?.edition, form) {
        (Edition::Third, fvf) => fvf,
        (Edition::First { .. } | Edition::Second, 1) => 0x112,
        (Edition::First { .. } | Edition::Second, 2) => 0x1e2,
        (Edition::First { .. } | Edition::Second, 3) => 0x1c4,
        (Edition::First { .. } | Edition::Second, _) => return Err(refused(DdrawCase::OtherPositionFvf)),
    })
}

/// FVF `fvf` の頂点を描く前に、ビューポート・材料・光を装置の状態に写す。描けるなら `None`、視野の決まっていないビューポートなら
/// D3DERR_VIEWPORTDATANOTSET。選んだビューポートの無い装置は実機が壊れるので扱わない。
///
/// 実機: 光を当てるのは、法線のある頂点を、材料を据えて描くときだけ。材料が無ければ白で描く (guest/d3d6draw.golden の no material)。
/// 光の状態 COLORVERTEX が有効なら、頂点の拡散の色は材料の拡散の代わり、鏡面の色は材料の鏡面の代わりになる (guest/d3d6ncol.golden)。
pub(super) fn ready(table: &mut Table, core: u32, (fvf, flags): (u32, u32)) -> Result<Option<u32>, Halt> {
    let current = table.early_of(core)?.current.ok_or(refused(DdrawCase::OtherDirectDrawKind))?;
    ready_with(table, (core, current), (fvf, flags))
}

/// ビューポート `current` で描く [`ready`]。IDirect3DDevice::Execute は描くビューポートを引数で受ける。
pub(super) fn ready_with(table: &mut Table, (core, current): (u32, u32), (fvf, flags): (u32, u32)) -> Result<Option<u32>, Halt> {
    if flags & !FLAGS != 0 {
        return Err(refused(DdrawCase::NonzeroFlag));
    }
    let device = table.any_device7(core)?;
    let early = table.early_of(core)?;
    let [_, handle, ambient, ..] = early.light_states;
    let colorvertex = early.light_states[8];
    if !device.rasterizer.draws_in_software() {
        return Err(refused(DdrawCase::OtherEarlyState));
    }
    let Some(Kind::Viewport(view)) = table.objects.get(&current).map(|object| &object.kind) else { return Err(refused(DdrawCase::OtherDirectDrawKind)) };
    let Some(window) = view.window else { return Ok(Some(D3DERR_VIEWPORTDATANOTSET)) };
    let material = match table.objects.get(&handle).map(|object| &object.kind) {
        Some(Kind::Material(material)) => Some(material_words(&material.words)),
        Some(_) | None => None,
    };
    let mut lamps = Vec::new();
    let mut seconds = Vec::new();
    for at in &view.lights {
        let Some(Kind::Light(light)) = table.objects.get(at).map(|object| &object.kind) else { return Err(refused(DdrawCase::OtherDirectDrawKind)) };
        if let Some(words) = lamp(&light.words) {
            lamps.push((0, words, true));
            seconds.push(light.words.len() >= LIGHT2_WORDS);
        }
    }
    let lit = material.is_some() && fvf & 0x10 != 0;
    let early = table.early_mut(core)?;
    early.seconds = seconds;
    early.tracked = (flags & D3DDP_DONOTCLIP == 0, flags & D3DDP_DONOTUPDATEEXTENTS == 0);
    let device = table.any_device7_mut(core)?;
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
            141 => colorvertex,
            // 拡散と鏡面は頂点の色があればそれ、環境と放射は材料 (guest/d3d6ncol.golden)。
            145 => 1,
            146 => 2,
            147 | 148 => 0,
            _ => state_default(Rasterizer::Rgb, index).absent(Absent::Unset, 0),
        };
    }
    Ok(None)
}

/// 描けたら、渡した頂点の数を統計に足す。
pub(super) fn counted(table: &mut Table, core: u32, vertices: u32, drawn: u32) -> Result<u32, Halt> {
    if drawn == DD_OK {
        table.early_mut(core)?.counts.submit(vertices);
    }
    Ok(drawn)
}

/// 頂点を渡して描く装置 `this` の支度をして、`draw` に本体と頂点の形を渡し、描けた頂点の数を足す。
fn prepared(state: &mut Surfaces<'_>, (this, form, flags, count): (u32, u32, u32, u32), draw: impl FnOnce(&mut Surfaces<'_>, u32, u32) -> Result<u32, Halt>) -> Result<u32, Halt> {
    let core = state.table.core_of(this);
    let fvf = fvf_of(state.table, core, form)?;
    if let Some(answer) = ready(state.table, core, (fvf, flags))? {
        return Ok(answer);
    }
    let drawn = draw(state, core, fvf)?;
    counted(state.table, core, count, drawn)
}

/// DrawPrimitive の引数。
type Listed = (ComObject, ValueType, Flags, Va, DataLength, Flags);
/// DrawIndexedPrimitive の引数。
type Picked = (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags);

/// IDirect3DDevice2・3::DrawPrimitive。
pub struct DrawPrimitiveEarly;

impl Painting for DrawPrimitiveEarly {
    type Args = Listed;

    fn paint(state: &mut Surfaces<'_>, (this, kind, form, vertices, count, flags): Listed, shown: &mut Shown) -> Result<u32, Halt> {
        prepared(state, (this.0, form.0, flags.0, count.0), |state, core, fvf| meshed(state, Meshed { this: core, kind: kind.0, fvf, vertices: vertices.get(), count: count.0, flags: 0, indices: None }, shown))
    }
}

/// IDirect3DDevice2・3::DrawIndexedPrimitive。
pub struct DrawIndexedPrimitiveEarly;

impl Painting for DrawIndexedPrimitiveEarly {
    type Args = Picked;

    fn paint(state: &mut Surfaces<'_>, (this, kind, form, vertices, count, indices, index_count, flags): Picked, shown: &mut Shown) -> Result<u32, Halt> {
        let indices = Some(Indices { at: indices.get(), count: index_count.0 });
        prepared(state, (this.0, form.0, flags.0, count.0), |state, core, fvf| meshed(state, Meshed { this: core, kind: kind.0, fvf, vertices: vertices.get(), count: count.0, flags: 0, indices }, shown))
    }
}

/// IDirect3DDevice3::DrawPrimitiveStrided。
pub struct DrawPrimitiveStridedEarly;

impl Painting for DrawPrimitiveStridedEarly {
    type Args = Listed;

    fn paint(state: &mut Surfaces<'_>, (this, kind, form, data, count, flags): Listed, shown: &mut Shown) -> Result<u32, Halt> {
        prepared(state, (this.0, form.0, flags.0, count.0), |state, core, fvf| meshed::strided(state, Meshed { this: core, kind: kind.0, fvf, vertices: data.get(), count: count.0, flags: 0, indices: None }, shown))
    }
}

/// IDirect3DDevice3::DrawIndexedPrimitiveStrided。
pub struct DrawIndexedPrimitiveStridedEarly;

impl Painting for DrawIndexedPrimitiveStridedEarly {
    type Args = Picked;

    fn paint(state: &mut Surfaces<'_>, (this, kind, form, data, count, indices, index_count, flags): Picked, shown: &mut Shown) -> Result<u32, Halt> {
        let indices = Some(Indices { at: indices.get(), count: index_count.0 });
        prepared(state, (this.0, form.0, flags.0, count.0), |state, core, fvf| meshed::strided(state, Meshed { this: core, kind: kind.0, fvf, vertices: data.get(), count: count.0, flags: 0, indices }, shown))
    }
}

/// Direct3D 6 の装置で頂点バッファを描く前の支度をして、描けたら頂点の数を足す。
fn buffered(state: &mut Surfaces<'_>, args: Buffered, take: Take, (count, shown): (u32, &mut Shown)) -> Result<u32, Halt> {
    let core = state.table.core_of(args.this);
    let fvf = state.table.vertex_buffer(args.buffer)?.fvf;
    if let Some(answer) = ready(state.table, core, (fvf, args.flags))? {
        return Ok(answer);
    }
    let drawn = draw_buffer(state, Buffered { this: core, flags: 0, ..args }, take, shown)?;
    counted(state.table, core, count, drawn)
}

/// IDirect3DDevice3::DrawPrimitiveVB。
pub struct DrawPrimitiveVbEarly;

impl Painting for DrawPrimitiveVbEarly {
    type Args = (ComObject, ValueType, ComObject, Index, DataLength, Flags);

    fn paint(state: &mut Surfaces<'_>, (this, kind, buffer, start, count, flags): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        let args = Buffered { this: this.0, buffer: buffer.0, kind: kind.0, flags: flags.0 };
        buffered(state, args, Take::Run { start: start.0, count: count.0 }, (count.0, shown))
    }
}

/// IDirect3DDevice3::DrawIndexedPrimitiveVB。Direct3D 7 と違い、最初の頂点と数を渡さない。
pub struct DrawIndexedPrimitiveVbEarly;

impl Painting for DrawIndexedPrimitiveVbEarly {
    type Args = (ComObject, ValueType, ComObject, Va, DataLength, Flags);

    fn paint(state: &mut Surfaces<'_>, (this, kind, buffer, indices, index_count, flags): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        let args = Buffered { this: this.0, buffer: buffer.0, kind: kind.0, flags: flags.0 };
        buffered(state, args, Take::Indexed(Indices { at: indices.get(), count: index_count.0 }), (index_count.0, shown))
    }
}
