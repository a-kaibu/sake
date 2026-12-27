//! XYZ 系の頂点の変換と、material/light の状態とライティング。

mod lighting;
pub(in crate::ddraw) use lighting::{set_material, get_material, set_light, get_light, light_enable, get_light_enable, compute_sphere_visibility};

use sake_ddraw_core::buffers::{Row, Run};
use sake_num::by_byte;
use sake_num::{Absent, OrAbsent as _};
use sake_ddraw_core::spheres::{Volume, frustum, visibility6, visibility7};
use sake_raster::fixed3d::{fvf_stride, mat_mul};
use crate::ddraw::Kind;
use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, DataLength, Flags, Index};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, read_words, write_out, write_words};
use super::super::Device7 as Device7State;
use sake_raster::soft3d::clip::ClipVertex;
use sake_raster::soft3d::light::{Camera, Light, Material, OtherKind, Rig};
use sake_ddraw_core::devices::Edition;
use sake_ddraw_core::figures::{Asked, Figures, Reading};
use sake_ddraw_core::fog::VertexFog;
use sake_ddraw_core::lamps;
use sake_ddraw_core::transformed::through;
use sake_ddraw_core::vertices;
use super::render::{Drawing, render};
use super::{any_device7, device7, device7_mut};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// XYZ 系の描画に渡す引数の束 — メモリの頂点と、索引描画なら索引の場所と数。
#[derive(Clone, Copy)]
pub(super) struct XyzDrawArgs {
    pub(super) api: &'static str,
    pub(super) this: u32,
    pub(super) primtype: u32,
    pub(super) fvf: u32,
    pub(super) vertices: u32,
    pub(super) count: u32,
    pub(super) flags: u32,
    pub(super) indices: Option<(u32, u32)>,
}

/// XYZ 系の頂点を world・view・projection の順に写し、clip 空間で z を切り、。
pub(super) fn draw_xyz_primitive(ctx: &mut Ctx<'_, '_, Ddraw>, args: XyzDrawArgs) -> Result<Reply, End> {
    let XyzDrawArgs { api, this, primtype, fvf, vertices, count, flags, indices } = args;
    // 実機: 画面座標の頂点の DrawPrimitive は、旗のどの値でも同じに描く (d3d7halcopy.golden の flag*)。
    if flags != 0 && (indices.is_some() || fvf & 0x0e != 0x04) {
        return Err(unsupported(api, DdrawCase::NonzeroFlag));
    }
    if !any_device7(ctx.dll(), api, this)?.rasterizer.draws_in_software() {
        return super::hal::draw(ctx, args);
    }
    let Some(reading) = Reading::of(Asked { kind: primtype, count }, indices) else { return Ok(Reply::Return(DD_OK)) };
    // XYZRHW は変換済み — x・y・z・rhw、diffuse・specular・uv の順で読み、そのまま画面へ描く。
    // 頂点フォグでは specular の alpha が係数になる (実機: d3d7fog.golden)
    if fvf & 0x0e == 0x04 {
        let stride = fvf_stride(fvf);
        let bytes_len = Run { count: reading.used, stride }.bytes().ok_or(state("頂点の大きさ"))?;
        let bytes = read_in(ctx, api, vertices, bytes_len)?;
        let verts = vertices::screen(&bytes, fvf).ok_or(state("頂点の語"))?;
        let (verts, loose) = super::render::remap_by_indices(ctx, api, reading.indices, verts)?;
        return render(ctx, api, this, Drawing::Screen(Figures::of(reading.topology, &verts), None, loose));
    }
    // 位置の形は XYZ (0x2) だけ — それ以外は扱えない
    if fvf & 0x0e != 0x02 {
        return Err(unsupported(api, DdrawCase::OtherPositionFvf));
    }
    let stride = fvf_stride(fvf);
    let bytes_len = Run { count, stride }.bytes().ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(ctx, api, vertices, bytes_len)?;
    draw_xyz_flat_bytes(ctx, XyzFlatArgs { api, this, reading, fvf, bytes: &bytes, unused: &[] })
}

/// 平らな XYZ の描画に渡す引数の束。
pub(super) struct XyzFlatArgs<'a> {
    pub(super) api: &'static str,
    pub(super) this: u32,
    pub(super) reading: Reading,
    pub(super) fvf: u32,
    pub(super) bytes: &'a [u8],
    /// 図形に使わない、渡された頂点 (Direct3D 5・6 の索引の組の頂点のうち、索引の指さないもの)。
    pub(super) unused: &'a [u8],
}

/// 平らなバイト列にした XYZ 系の頂点を描く — DrawPrimitive 系と strided 系で共有。
pub(super) fn draw_xyz_flat_bytes(ctx: &mut Ctx<'_, '_, Ddraw>, args: XyzFlatArgs<'_>) -> Result<Reply, End> {
    let XyzFlatArgs { api, this, reading, fvf, bytes, unused } = args;
    let dev = device7(ctx.dll(), api, this)?;
    let lighting = dev.states[137] != 0;
    if reading.used > reading.count {
        // 実機は渡した頂点だけを変換し、足りない頂点には、前の描画が作業用のメモリに残した値を使う (d3d7prims の count 04 02 と違い、変換つきの頂点では決まらない)。
        return Err(unsupported(api, DdrawCase::LeftoverVertex));
    }
    let transformed = xyz_transform(ctx, api, this, bytes, fvf, lighting)?;
    let (transformed, mut loose) = super::render::remap_by_indices(ctx, api, reading.indices, transformed)?;
    if !unused.is_empty() {
        loose.extend(xyz_transform(ctx, api, this, unused, fvf, lighting)?);
    }
    render(ctx, api, this, Drawing::Projected(Figures::of(reading.topology, &transformed), loose))
}

/// world (1)・view (2)・projection (3) の行列を読む。
pub(super) const fn read_transforms(dev: &Device7State) -> ([u32; 16], [u32; 16], [u32; 16]) {
    let [_, world, view, projection, ..] = dev.transforms;
    (world, view, projection)
}

/// world (1) × view (2) × projection (3) の合成行列を読む。
fn combined_transform(dev: &Device7State) -> [u32; 16] {
    let (world, view, proj) = read_transforms(dev);
    mat_mul(&mat_mul(&world, &view), &proj)
}


/// 正規化した装置の座標 (-1 から 1) を、左下が 0、右上が 1 の座標へ写す行列。
#[rustfmt::skip]
const UNIT: [f32; 16] = [
    0.5, 0.0, 0.0, 0.0,
    0.0, 0.5, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    0.5, 0.5, 0.0, 1.0,
];

/// 選んだビューポートの箱を写す行列。箱の無い装置は実機の答えを測っていない。
fn viewport_box(ddraw: &Ddraw, api: &'static str, dev: &Device7State) -> Result<[f32; 16], End> {
    let current = dev.early.as_ref().and_then(|early| early.current).ok_or(unsupported(api, DdrawCase::OtherEarlyState))?;
    match ddraw.objects.get(&current).map(|object| &object.kind) {
        Some(Kind::Viewport(viewport)) => Ok(viewport.window.ok_or(unsupported(api, DdrawCase::OtherEarlyState))?.unit()),
        Some(_) | None => Err(unsupported(api, DdrawCase::OtherEarlyState)),
    }
}

/// 切り取る座標を画面の前の座標にする行列。Direct3D 5・6 の装置は、選んだビューポートの箱から作る。
fn unit_of(ddraw: &Ddraw, dev: &Device7State) -> [f32; 16] {
    let window = dev.early.as_ref().and_then(|early| early.current).and_then(|view| match ddraw.objects.get(&view).map(|object| &object.kind) {
        Some(Kind::Viewport(viewport)) => viewport.window,
        Some(_) | None => None,
    });
    window.map(|window| window.unit()).absent(Absent::Unset, UNIT)
}

/// XYZ 系の頂点を読み、world・view・projection の順に clip 空間へ変換する —
/// DrawPrimitive と DrawIndexedPrimitive で共有。
pub(super) fn xyz_transform(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, bytes: &[u8], fvf: u32, lighting: bool) -> Result<Vec<ClipVertex>, End> {
    let raw_verts = vertices::unplaced(bytes, fvf).ok_or(state("頂点の語"))?;
    // 変換 — world (1) × view (2) × projection (3) の合成行列を掛ける
    let dev = device7(ctx.dll(), api, this)?;
    let (world, view, proj) = read_transforms(dev);
    let wv = mat_mul(&world, &view);
    let total = mat_mul(&mat_mul(&wv, &proj), &unit_of(ctx.dll(), dev).map(f32::to_bits));
    let rig = if lighting { Some(rig_of(dev, api, fvf, (&world, &view, &wv))?) } else { None };
    // 表の霧 (35) があれば、頂点の霧は使わない。
    let fog = if by_byte(&dev.states, 28) != &0 && by_byte(&dev.states, 35) == &0 {
        match &dev.early {
            Some(early) => VertexFog::of_light_states(&early.light_states),
            None => VertexFog::of_states(&dev.states),
        }
    } else {
        None
    };
    // Direct3D 5 の鏡面の色の無い頂点を灯すと、鏡面の色のアルファは 255 (Direct3D 6 は 0。実機: d3d6fog.golden)。
    let opaque = if rig.is_some() && fvf & 0x80 == 0 && dev.early.as_ref().is_some_and(|early| early.edition == Edition::Second) { 0xff00_0000 } else { 0 };
    let total = total.map(f32::from_bits);
    let mut verts = Vec::new();
    for rv in &raw_verts {
        let at = rv.at.map(f32::from_bits);
        // 灯すなら、法線の無い頂点は法線が 0 のものとして黒くなる (実機: d3d7vert.golden)。
        let [color, specular] = match &rig {
            Some(rig) => rig.shade(&rv.bare()),
            None => [rv.color, rv.specular],
        };
        let specular = specular | opaque;
        let specular = match fog {
            Some(fog) => {
                let [x, y, z, _] = through(at, &wv.map(f32::from_bits));
                fog.applied(specular, [x, y, z])
            }
            None => specular,
        };
        let [x, y, z, w] = through(at, &total);
        let [tu, tv] = rv.texture;
        verts.push(ClipVertex { x, y, z, w, color, specular, tu, tv });
    }
    Ok(verts)
}

/// 装置の灯っている光と材料と色の源。
fn rig_of(dev: &Device7State, api: &'static str, fvf: u32, (world, view, both): (&[u32; 16], &[u32; 16], &[u32; 16])) -> Result<Rig, End> {
    let state = |at: u8| *by_byte(&dev.states, at);
    let mut lights = Vec::new();
    for (at, (_, words, lit)) in dev.lights.iter().enumerate() {
        if *lit {
            let read = match &dev.early {
                Some(early) => Light::early(words, early.seconds.get(at) == Some(&true), world, view),
                None => Light::read(words, view),
            };
            lights.extend(read.map_err(|OtherKind| unsupported(api, DdrawCase::OtherLightType))?);
        }
    }
    let sources = lamps::sources(&dev.states, fvf);
    let material = Material::read(&dev.material);
    let mut rig = if dev.early.is_some() { Rig::early(lights, material, sources) } else { Rig::new(lights, material, sources, Camera::new(both, state(143) != 0)) };
    rig.shiny = state(29) != 0;
    rig.local = state(142) != 0;
    rig.ambient = state(139);
    Ok(rig)
}
