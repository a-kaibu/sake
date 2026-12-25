//! XYZ 系の頂点の変換と、material/light の状態とライティング。

use sake_raster::fixed3d::{fvf_stride, mat_mul};
use sake_num::Clamped;
use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, DataLength, Flags, Index};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, read_words, write_out, write_words};
use super::super::Device7 as Device7State;
use sake_raster::soft3d::clip::ClipVertex;
use sake_raster::soft3d::light::{Bare, Camera, Light, Material, OtherKind, Rig, Source, Sources};
use sake_raster::soft3d::vertex::Vertex;
use sake_ddraw_core::figures::{Figures, Reading};
use super::render::{Drawing, render};
use super::{any_device7, device7, device7_mut};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// XYZ 系の頂点ひとつ — 変換前の座標と色と uv。
struct XyzVertex {
    x: u32,
    y: u32,
    z: u32,
    nx: u32,
    ny: u32,
    nz: u32,
    color: u32,
    specular: u32,
    tu: u32,
    tv: u32,
}

impl XyzVertex {
    fn bare(&self) -> Bare {
        Bare { at: [self.x, self.y, self.z].map(f32::from_bits), normal: [self.nx, self.ny, self.nz].map(f32::from_bits), color: self.color, specular: self.specular }
    }
}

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
    let Some(reading) = Reading::of(primtype, count, indices) else { return Ok(Reply::Return(DD_OK)) };
    // XYZRHW は変換済み — x・y・z・rhw、diffuse・specular・uv の順で読み、そのまま画面へ描く。
    // 頂点フォグでは specular の alpha が係数になる (実機: d3d7fog.golden)
    if fvf & 0x0e == 0x04 {
        let stride = fvf_stride(fvf);
        let bytes_len = reading.used.checked_mul(stride).ok_or(state("頂点の大きさ"))?;
        let bytes = read_in(ctx, api, vertices, bytes_len)?;
        let tex_pairs = fvf.checked_shr(8).unwrap_or(0) & 0x0f;
        let mut verts = Vec::new();
        for chunk in bytes.as_chunks::<4>().0.chunks(usize::clamped(stride) / 4) {
            let bits = |index: usize| chunk.get(index).copied().map_or(0, u32::from_le_bytes);
            let diffuse_at = 4usize;
            let specular_at = diffuse_at.saturating_add(usize::from(fvf & 0x40 != 0));
            let uv_at = specular_at.saturating_add(usize::from(fvf & 0x80 != 0));
            let color = if fvf & 0x40 != 0 { bits(diffuse_at) } else { 0xffff_ffff };
            let specular = if fvf & 0x80 != 0 { bits(specular_at) } else { 0 };
            verts.push(Vertex {
                at: [f32::from_bits(bits(0)), f32::from_bits(bits(1))],
                z: f32::from_bits(bits(2)),
                rhw: f32::from_bits(bits(3)),
                color,
                specular,
                texture: if tex_pairs > 0 { [f32::from_bits(bits(uv_at)), f32::from_bits(bits(uv_at.saturating_add(1)))] } else { [0.0; 2] },
            });
        }
        let verts = super::render::remap_by_indices(ctx, api, reading.indices, verts)?;
        return render(ctx, api, this, Drawing::Screen(Figures::of(reading.topology, &verts), None));
    }
    // 位置の形は XYZ (0x2) だけ — それ以外は扱えない
    if fvf & 0x0e != 0x02 {
        return Err(unsupported(api, DdrawCase::OtherPositionFvf));
    }
    let stride = fvf_stride(fvf);
    let bytes_len = count.checked_mul(stride).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(ctx, api, vertices, bytes_len)?;
    draw_xyz_flat_bytes(ctx, XyzFlatArgs { api, this, reading, fvf, bytes: &bytes })
}

/// 平らな XYZ の描画に渡す引数の束。
pub(super) struct XyzFlatArgs<'a> {
    pub(super) api: &'static str,
    pub(super) this: u32,
    pub(super) reading: Reading,
    pub(super) fvf: u32,
    pub(super) bytes: &'a [u8],
}

/// 平らなバイト列にした XYZ 系の頂点を描く — DrawPrimitive 系と strided 系で共有。
pub(super) fn draw_xyz_flat_bytes(ctx: &mut Ctx<'_, '_, Ddraw>, args: XyzFlatArgs<'_>) -> Result<Reply, End> {
    let XyzFlatArgs { api, this, reading, fvf, bytes } = args;
    let dev = device7(ctx.dll(), api, this)?;
    let lighting = dev.states.get(137).copied().unwrap_or(1) != 0;
    if reading.used > reading.count {
        // 実機は渡した頂点だけを変換し、足りない頂点には、前の描画が作業用のメモリに残した値を使う (d3d7prims の count 04 02 と違い、変換つきの頂点では決まらない)。
        return Err(unsupported(api, DdrawCase::LeftoverVertex));
    }
    let transformed = xyz_transform(ctx, api, this, bytes, fvf, lighting)?;
    let transformed = super::render::remap_by_indices(ctx, api, reading.indices, transformed)?;
    render(ctx, api, this, Drawing::Projected(Figures::of(reading.topology, &transformed)))
}

/// world (1)・view (2)・projection (3) の行列を読む。
fn read_transforms(dev: &Device7State) -> ([u32; 16], [u32; 16], [u32; 16]) {
    let at = |index: usize| dev.transforms.get(index).copied().unwrap_or([0u32; 16]);
    (at(1), at(2), at(3))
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

/// XYZ 系の頂点を読み、world・view・projection の順に clip 空間へ変換する —
/// DrawPrimitive と DrawIndexedPrimitive で共有。
pub(super) fn xyz_transform(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, bytes: &[u8], fvf: u32, lighting: bool) -> Result<Vec<ClipVertex>, End> {
    let stride = fvf_stride(fvf);
    // 頂点を読む — x・y・z、法線は読み飛ばし、diffuse・specular・uv の順
    let mut raw_verts = Vec::new();
    let has_diffuse = fvf & 0x40 != 0;
    let tex_pairs = fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    for chunk in bytes.as_chunks::<4>().0.chunks(usize::clamped(stride) / 4) {
        let bits = |index: usize| chunk.get(index).copied().map_or(0, u32::from_le_bytes);
        let normal_skip = if fvf & 0x10 != 0 { 3usize } else { 0 };
        let diffuse_at = 3usize.saturating_add(normal_skip);
        let specular_skip = usize::from(fvf & 0x80 != 0);
        let uv_at = diffuse_at.saturating_add(usize::from(has_diffuse)).saturating_add(specular_skip);
        let color = if has_diffuse { bits(diffuse_at) } else { 0xffff_ffff };
        let specular_at = diffuse_at.saturating_add(usize::from(has_diffuse));
        let specular = if fvf & 0x80 != 0 { bits(specular_at) } else { 0 };
        let has_normal = fvf & 0x10 != 0;
        raw_verts.push(XyzVertex { x: bits(0), y: bits(1), z: bits(2), nx: if has_normal { bits(3) } else { 0 }, ny: if has_normal { bits(4) } else { 0 }, nz: if has_normal { bits(5) } else { 0 }, color, specular, tu: if tex_pairs > 0 { bits(uv_at) } else { 0 }, tv: if tex_pairs > 0 { bits(uv_at.saturating_add(1)) } else { 0 } });
    }
    // 変換 — world (1) × view (2) × projection (3) の合成行列を掛ける
    let dev = device7(ctx.dll(), api, this)?;
    let (world, view, proj) = read_transforms(dev);
    let wv = mat_mul(&world, &view);
    let total = mat_mul(&mat_mul(&wv, &proj), &UNIT.map(f32::to_bits));
    let rig = if lighting { Some(rig_of(dev, api, fvf, (&view, &wv))?) } else { None };
    let mut verts = Vec::new();
    for rv in &raw_verts {
        // 行ベクトル×行列 — clip[j] = x·m[0][j] + y·m[1][j] + z·m[2][j] + 1·m[3][j]
        let mut clip = [0.0f32; 4];
        for (j, slot) in clip.iter_mut().enumerate() {
            let mut acc = 0.0f32;
            for (i, component) in [rv.x, rv.y, rv.z, 0x3f80_0000].iter().enumerate() {
                let row = i.checked_mul(4).unwrap_or(0);
                acc += f32::from_bits(*component) * f32::from_bits(total.get(row.saturating_add(j)).copied().unwrap_or(0));
            }
            *slot = acc;
        }
        // 灯すなら、法線の無い頂点は法線が 0 のものとして黒くなる (実機: d3d7vert.golden)。
        let [color, specular] = match &rig {
            Some(rig) => rig.shade(&rv.bare()),
            None => [rv.color, rv.specular],
        };
        let [x, y, z, w] = clip;
        verts.push(ClipVertex { x, y, z, w, color, specular, tu: rv.tu, tv: rv.tv });
    }
    Ok(verts)
}

/// 装置の灯っている光と材料と色の源。
///
/// 色の源は、値が 1 なら頂点の拡散の色、2 なら鏡面の色。`fvf` にその色が無ければ材料 (実機: d3d7light.golden・d3d7shine.golden)。
fn rig_of(dev: &Device7State, api: &'static str, fvf: u32, (view, both): (&[u32; 16], &[u32; 16])) -> Result<Rig, End> {
    let state = |at: usize| dev.states.get(at).map_or(0, |value| *value);
    let mut lights = Vec::new();
    for (_, words, lit) in &dev.lights {
        if *lit {
            lights.extend(Light::read(words, view).map_err(|OtherKind| unsupported(api, DdrawCase::OtherLightType))?);
        }
    }
    let colored = state(141) != 0;
    let source = |at: usize| match state(at) {
        1 if colored && fvf & 0x40 != 0 => Source::Diffuse,
        2 if colored && fvf & 0x80 != 0 => Source::Specular,
        _ => Source::Material,
    };
    let sources = Sources { diffuse: source(145), ambient: source(147), specular: source(146), emissive: source(148) };
    let mut rig = Rig::new(lights, Material::read(&dev.material), sources, Camera::new(both, state(143) != 0));
    rig.shiny = state(29) != 0;
    rig.local = state(142) != 0;
    rig.ambient = state(139);
    Ok(rig)
}

/// 材料の 17 個のビットを据えて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, data): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetMaterial";
    let bits: [u32; 17] = read_words(ctx, API, data.get())?;
    device7_mut(ctx.dll_mut(), API, this.0)?.material = bits;
    Ok(Reply::Return(DD_OK))
}

/// 材料の 17 個のビットを写して DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, data): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetMaterial";
    let material = device7(ctx.dll(), API, this.0)?.material;
    write_words(ctx, API, data.get(), &material)?;
    Ok(Reply::Return(DD_OK))
}

/// 光を据える。方向光 (type 3) で方向が零なら E_INVALIDARG (d3d7light.golden の。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, idx, data): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetLight";
    const E_INVALIDARG: u32 = 0x8007_0057;
    let bits: [u32; 26] = read_words(ctx, API, data.get())?;
    // 方向光で方向が零なら弾く
    if bits.first().copied().unwrap_or(0) == 3 && bits.get(16).copied().unwrap_or(0) == 0 && bits.get(17).copied().unwrap_or(0) == 0 && bits.get(18).copied().unwrap_or(0) == 0 {
        let _ = device7(ctx.dll(), API, this.0)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // スポットで theta > phi なら弾く — 光は据え直されない (実機: d3d7light.golden の
    // sl-swapset — 前の設定のまま灯る)
    if bits.first().copied().unwrap_or(0) == 2 {
        let theta = f32::from_bits(bits.get(24).copied().unwrap_or(0));
        let phi = f32::from_bits(bits.get(25).copied().unwrap_or(0));
        if theta > phi {
            let _ = device7(ctx.dll(), API, this.0)?;
            return Ok(Reply::Return(E_INVALIDARG));
        }
    }
    let dev = device7_mut(ctx.dll_mut(), API, this.0)?;
    let was_enabled = dev.lights.iter().any(|(number, _, lit)| *number == idx.0 && *lit);
    dev.lights.retain(|(number, _, _)| *number != idx.0);
    dev.lights.push((idx.0, bits, was_enabled));
    Ok(Reply::Return(DD_OK))
}

/// 据えた光を写して DD_OK。無ければ零。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, idx, data): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetLight";
    let dev = device7(ctx.dll(), API, this.0)?;
    let found = dev.lights.iter().find(|(number, _, _)| *number == idx.0).map_or([0u32; 26], |(_, bits, _)| *bits);
    write_words(ctx, API, data.get(), &found)?;
    Ok(Reply::Return(DD_OK))
}

/// 光の番号を灯すか消すかにして DD_OK (d3d7light.golden の en)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Bool32)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn light_enable(ctx: &mut Ctx<'_, '_, Ddraw>, (this, idx, enable): (ComObject, Index, Bool32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::LightEnable";
    let dev = device7_mut(ctx.dll_mut(), API, this.0)?;
    if let Some(entry) = dev.lights.iter_mut().find(|(number, _, _)| *number == idx.0) {
        entry.2 = enable.0 != 0;
    } else {
        dev.lights.push((idx.0, [0u32; 26], enable.0 != 0));
    }
    Ok(Reply::Return(DD_OK))
}

/// 灯いていれば 0x80、消えていれば 0 を書く — 実機の RGB エミュレーションは。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_light_enable(ctx: &mut Ctx<'_, '_, Ddraw>, (this, idx, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetLightEnable";
    let dev = device7(ctx.dll(), API, this.0)?;
    let enabled = dev.lights.iter().any(|(number, _, lit)| *number == idx.0 && *lit);
    write_out(ctx, API, out.get(), &u32::from(enabled).checked_mul(0x80).unwrap_or(0).to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない中心か半径、書けない出力先なら `End`
/// - 後: 球ごとにひとつの DWORD — 面 (左・右・上・下・前・奥) それぞれ、交わるなら 1<<idx、
///   完全に外ならさらに 0x1000<<idx (実機: d3d7csv.golden)。変換は world×view×projection の
///   合成が効き (moved-neg・projmoved-neg・viewmoved-neg)、特異な行列はエラーにならず全て内側
///   (sing)。数 0・フラグ非零も DD_OK (count0・flags1)
///   @test(sake::guests d3d7csv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, DataLength, Flags, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn compute_sphere_visibility(ctx: &mut Ctx<'_, '_, Ddraw>, (this, centers, radii, count, _flags, out): (ComObject, Va, Va, DataLength, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::ComputeSphereVisibility";
    let dev = device7(ctx.dll(), API, this.0)?;
    let total = combined_transform(dev);
    // 錐台の面をワールドの空間へ — 列の組み合わせ (v×m の行ベクトル規則)。
    // 内側は a·x+b·y+c·z+d >= 0。並びは左・右・上・下・前・奥 (実機のビットの順)
    let f = |index: usize| f32::from_bits(total.get(index).copied().unwrap_or(0));
    // 列 c は total[c]・total[4+c]・total[8+c]・total[12+c]。面は列の和差
    let combine = |c: usize, sc: f32, s3: f32| {
        let at = |row: usize| f(row.saturating_mul(4).saturating_add(c));
        let at3 = |row: usize| f(row.saturating_mul(4).saturating_add(3));
        [sc * at(0) + s3 * at3(0), sc * at(1) + s3 * at3(1), sc * at(2) + s3 * at3(2), sc * at(3) + s3 * at3(3)]
    };
    let planes = [
        combine(0, 1.0, 1.0),  // 左: x + w >= 0
        combine(0, -1.0, 1.0), // 右: w - x >= 0
        combine(1, -1.0, 1.0), // 上: w - y >= 0
        combine(1, 1.0, 1.0),  // 下: y + w >= 0
        combine(2, 1.0, 0.0),  // 前: z >= 0
        combine(2, -1.0, 1.0), // 奥: w - z >= 0
    ];
    let n = sake::guest::host_len(count.0);
    let cbytes = read_in(ctx, API, centers.get(), count.0.checked_mul(12).unwrap_or(0))?;
    let rbytes = read_in(ctx, API, radii.get(), count.0.checked_mul(4).unwrap_or(0))?;
    let mut results = Vec::new();
    for at in 0..n {
        let cstart = at.saturating_mul(12);
        let cb = cbytes.get(cstart..cstart.saturating_add(12)).unwrap_or(&[0; 12]);
        let bits = |index: usize| {
            let at = index.saturating_mul(4);
            u32::from_le_bytes(cb.get(at..at.saturating_add(4)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]))
        };
        let (cx, cy, cz) = (f32::from_bits(bits(0)), f32::from_bits(bits(1)), f32::from_bits(bits(2)));
        let rstart = at.saturating_mul(4);
        let rb = rbytes.get(rstart..rstart.saturating_add(4)).unwrap_or(&[0; 4]);
        let radius = f32::from_bits(u32::from_le_bytes(rb.try_into().unwrap_or([0; 4])));
        let mut dword = 0u32;
        for (shift, plane) in (0u32..).zip(&planes) {
            let norm = (plane[0] * plane[0] + plane[1] * plane[1] + plane[2] * plane[2]).sqrt();
            let distance = (plane[0] * cx + plane[1] * cy + plane[2] * cz + plane[3]) / norm;
            // 交わりは二乗の比較 — 負の半径でも実機の並びを再現する (d3d7csv.golden の negr)
            let bit = 1u32.checked_shl(shift).unwrap_or(0);
            if distance * distance < radius * radius {
                dword |= bit;
            } else if distance < -radius {
                dword |= bit | 0x1000u32.checked_shl(shift).unwrap_or(0);
            }
        }
        results.push(dword);
    }
    for (at, dword) in (0u32..).zip(&results) {
        let place = at.checked_mul(4).and_then(|offset| out.get().checked_add(offset)).ok_or(state("答えの番地"))?;
        write_out(ctx, API, place, &dword.to_le_bytes())?;
    }
    Ok(Reply::Return(DD_OK))
}
