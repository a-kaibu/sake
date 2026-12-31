//! XYZ 系の頂点の変換と、material と光の状態とライティング。

use sake_num::{Absent, OrAbsent as _, by_byte};
use sake_raster::fixed3d::mat_mul;
use sake_raster::soft3d::clip::ClipVertex;
use sake_raster::soft3d::light::{Camera, Light, Material, OtherKind, Rig};
use sake_winapi::step::Halt;

use crate::cases::DdrawCase;
use crate::device7::broken;
use crate::devices::Edition;
use crate::fog::VertexFog;
use crate::held::Device7;
use crate::lamps;
use crate::objects::{Kind, Table};
use crate::transformed::through;
use crate::vertices;

/// 正規化した装置の座標 (-1 から 1) を、左下が 0、右上が 1 の座標へ写す行列。
#[rustfmt::skip]
const UNIT: [f32; 16] = [
    0.5, 0.0, 0.0, 0.0,
    0.0, 0.5, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    0.5, 0.5, 0.0, 1.0,
];

/// 切り取る座標を画面の前の座標にする行列。Direct3D 5・6 の装置は、選んだビューポートの箱から作る。
fn unit_of(table: &Table, dev: &Device7) -> [f32; 16] {
    let window = dev.early.as_ref().and_then(|early| early.current).and_then(|view| match table.objects.get(&view).map(|object| &object.kind) {
        Some(Kind::Viewport(viewport)) => viewport.window,
        Some(_) | None => None,
    });
    window.map(|window| window.unit()).absent(Absent::Unset, UNIT)
}

/// 装置 `this` で、XYZ 系の頂点 `bytes` を world (1)・view (2)・projection (3) の順に clip 空間へ写す。
pub(super) fn transformed(table: &Table, this: u32, bytes: &[u8], (fvf, lighting): (u32, bool)) -> Result<Vec<ClipVertex>, Halt> {
    let raw = vertices::unplaced(bytes, fvf).ok_or(broken("頂点の語"))?;
    let dev = table.device7(this)?;
    let [_, world, view, projection, ..] = dev.transforms;
    let wv = mat_mul(&world, &view);
    let total = mat_mul(&mat_mul(&wv, &projection), &unit_of(table, dev).map(f32::to_bits));
    let rig = if lighting { Some(rig_of(dev, fvf, (&world, &view, &wv))?) } else { None };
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
    for rv in &raw {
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
fn rig_of(dev: &Device7, fvf: u32, (world, view, both): (&[u32; 16], &[u32; 16], &[u32; 16])) -> Result<Rig, Halt> {
    let state = |at: u8| *by_byte(&dev.states, at);
    let mut lights = Vec::new();
    for (at, (_, words, lit)) in dev.lights.iter().enumerate() {
        if *lit {
            let read = match &dev.early {
                Some(early) => Light::early(words, early.seconds.get(at) == Some(&true), world, view),
                None => Light::read(words, view),
            };
            lights.extend(read.map_err(|OtherKind| Halt::Refused(DdrawCase::OtherLightType.into()))?);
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
