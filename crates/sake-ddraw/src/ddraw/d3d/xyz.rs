//! XYZ 系の頂点の変換と、material/light の状態とライティング。

use sake_raster::fixed3d::{fvf_stride, mat_mul};
use sake_num::Clamped;
use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, DataLength, Flags, Index};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, read_words, write_out, write_words};
use super::super::Device7 as Device7State;
use super::super::raster;
use sake_raster::soft3d::clip::ClipVertex;
use sake_raster::soft3d::vertex::Vertex;
use super::figures::{Figures, Reading};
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
    // 法線は world×view の 3x3 の逆行列で変換する (実機: d3d7light.golden の lit-ztwo —
    // z を 2 倍にすると法線の z は 0.5 になる。正規化はしない)
    let normal_matrix = invert3([wv[0], wv[1], wv[2], wv[4], wv[5], wv[6], wv[8], wv[9], wv[10]]);
    let mut verts = Vec::new();
    for rv in &raw_verts {
        // 行ベクトル×行列 — clip[j] = x·m[0][j] + y·m[1][j] + z·m[2][j] + 1·m[3][j]
        let mut clip = [0.0f32; 4];
        for (component, row) in [rv.x, rv.y, rv.z, 0x3f80_0000].iter().zip(total.as_chunks::<4>().0) {
            for (slot, cell) in clip.iter_mut().zip(row) {
                *slot += f32::from_bits(*component) * f32::from_bits(*cell);
            }
        }
        // ライティングが有効なら灯す — 法線が無ければ黒 (実機: d3d7vert.golden)。
        // 法線があれば方向光・点光の拡散と環境光を足す (d3d7light.golden)
        let color = if lighting { light_vertex(ctx, api, this, rv, normal_matrix)? } else { rv.color };
        let [x, y, z, w] = clip;
        verts.push(ClipVertex { x, y, z, w, color, specular: rv.specular, tu: rv.tu, tv: rv.tv });
    }
    Ok(verts)
}

/// 3x3 の逆行列 — 余因子の展開で、各演算は単精度で丸める。行列は行優先の 9 個。
fn invert3(m: [u32; 9]) -> [u32; 9] {
    // 標準の並び: m = [[a,b,c],[d,e,f],[g,h,i]] — 行優先
    let f = |index: usize| f32::from_bits(m.get(index).copied().unwrap_or(0));
    let (a, b, c) = (f(0), f(1), f(2));
    let (d, e, ff) = (f(3), f(4), f(5));
    let (g, h, ii) = (f(6), f(7), f(8));
    let det = a * (e * ii - ff * h) - b * (d * ii - ff * g) + c * (d * h - e * g);
    if det == 0.0 || !det.is_finite() {
        return [0u32; 9];
    }
    let inv_det = 1.0 / det;
    let cofactors = [
        e * ii - ff * h,
        c * h - b * ii,
        b * ff - c * e,
        ff * g - d * ii,
        a * ii - c * g,
        c * d - a * ff,
        d * h - e * g,
        b * g - a * h,
        a * e - b * d,
    ];
    let mut out = [0u32; 9];
    for (slot, cofactor) in out.iter_mut().zip(cofactors.iter()) {
        *slot = (cofactor * inv_det).to_bits();
    }
    out
}

/// 8 ビットのチャンネルを 0 から 1 の浮動小数点に。
fn channel_f32(value: u32) -> f32 {
    f32::from(u8::clamped(value & 0xff)) / 255.0
}

/// 0 から 1 の浮動小数点を 8 ビットのチャンネルに — ×256 の切り捨てで 255 に被える
/// (実機: d3d7light.golden — 0.5 は 128、1/√2 は 181)。
fn channel_u8(value: f32) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let scaled = value * 256.0;
    if scaled >= 256.0 {
        return 255;
    }
    // fixed は値 × 2^32 の切り捨て — さらに 32 落とすと整数部だけ残る
    let fixed = raster::fixed(scaled.to_bits()).unwrap_or(0);
    u32::clamped(fixed.checked_shr(32).unwrap_or(0))
}

/// 3 つの float のビット (オフセット at から) を正規化する — 零なら `None`。
fn normalized(data: &[u32; 26], at: usize) -> Option<(f32, f32, f32)> {
    let dx = f32::from_bits(data.get(at).copied().unwrap_or(0));
    let dy = f32::from_bits(data.get(at.saturating_add(1)).copied().unwrap_or(0));
    let dz = f32::from_bits(data.get(at.saturating_add(2)).copied().unwrap_or(0));
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    if len == 0.0 {
        return None;
    }
    Some((dx / len, dy / len, dz / len))
}

/// 光ひとつの向き (頂点から光へ) と減衰 — 方向光は direction の正規化、点光とスポットは
/// 頂点へのベクトルの正規化と距離の減衰。スポットは cone の係数が掛かる。
fn light_terms(data: &[u32; 26], light_type: u32, rv: &XyzVertex) -> Option<(f32, f32, f32, f32)> {
    if light_type == 3 {
        let (ux, uy, uz) = normalized(data, 16)?;
        return Some((ux, uy, uz, 1.0));
    }
    let float = |at: usize| f32::from_bits(data.get(at).copied().unwrap_or(0));
    let [px, py, pz] = [13, 14, 15].map(float);
    let vx = f32::from_bits(rv.x) - px;
    let vy = f32::from_bits(rv.y) - py;
    let vz = f32::from_bits(rv.z) - pz;
    let dist = (vx * vx + vy * vy + vz * vz).sqrt();
    let range = float(19);
    if dist > range {
        return None;
    }
    let [att0, att1, att2] = [21, 22, 23].map(float);
    let denom = att0 + att1 * dist + att2 * dist * dist;
    if denom == 0.0 || dist == 0.0 {
        return None;
    }
    // スポット (2) — cone の係数を減衰に掛ける。theta・phi は**半角にして**効く
    // (実機: d3d7light.golden の sl-b 系列 — 70 度では灯かず 90 度で灯く境界が
    // 頂点の角度 35.26 度の半分でなく一致)。遷移帯は cos の空間で補間し
    // falloff を指数に (sl-in・sl-in2・sl-inhalf の三点で角度空間の補間と分かれる)
    let cone = if light_type == 2 {
        let (dx, dy, dz) = normalized(data, 16)?;
        let cos_angle = (vx / dist) * dx + (vy / dist) * dy + (vz / dist) * dz;
        let theta = float(24);
        let phi = float(25);
        let falloff = float(20);
        let cos_inner = libm::cosf(theta / 2.0);
        let cos_outer = libm::cosf(phi / 2.0);
        if cos_angle >= cos_inner {
            1.0
        } else if cos_angle <= cos_outer {
            return None;
        } else {
            libm::powf((cos_angle - cos_outer) / (cos_inner - cos_outer), falloff)
        }
    } else {
        1.0
    };
    Some((vx / dist, vy / dist, vz / dist, cone / denom))
}

/// 法線のある頂点を灯す — 灯いている方向光それぞれで max(0, n・-d) の拡散を足し、
/// 環境光 (ステート 139 × 材料の ambient) を足す。拡散の源はステート 145 — 1 (COLOR1)
/// なら頂点の diffuse、0 なら材料の diffuse (実機: d3d7light.golden)。
/// 法線は正規化せず生の内積を被えずに使い、光の方向は正規化する。
fn light_vertex(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, rv: &XyzVertex, normal_matrix: [u32; 9]) -> Result<u32, End> {
    let dev = device7(ctx.dll(), api, this)?;
    // 法線を逆行列で変換 — n' = n × M⁻¹ の行ベクトル。正規化はしない (実機: lit-nzhalf)
    let (bx, by, bz) = (f32::from_bits(rv.nx), f32::from_bits(rv.ny), f32::from_bits(rv.nz));
    let mf = |index: usize| f32::from_bits(normal_matrix.get(index).copied().unwrap_or(0));
    let nx = bx * mf(0) + by * mf(3) + bz * mf(6);
    let ny = bx * mf(1) + by * mf(4) + bz * mf(7);
    let nz = bx * mf(2) + by * mf(5) + bz * mf(8);
    // 拡散の源 — ステート 145 は 1 (COLOR1) が既定で頂点の diffuse
    let source_vertex = dev.states.get(145).copied().unwrap_or(1) != 0;
    let specular_on = dev.states.get(29).copied().unwrap_or(0) != 0;
    let power = f32::from_bits(dev.material.get(16).copied().unwrap_or(0));
    let power = if power <= 0.0 { 1.0 } else { power };
    let (px, py, pz) = (f32::from_bits(rv.x), f32::from_bits(rv.y), f32::from_bits(rv.z));
    let vlen = (px * px + py * py + pz * pz).sqrt();
    let mut acc = [0.0f32; 3];
    let mut spec_acc = [0.0f32; 3];
    for (_, data, enabled) in &dev.lights {
        if !enabled {
            continue;
        }
        let light_type = data.first().copied().unwrap_or(0);
        if light_type != 3 && light_type != 1 && light_type != 2 {
            return Err(unsupported(api, DdrawCase::OtherLightType));
        }
        // 光の向きと減衰 — 方向光 (3) は direction を正規化、点光 (1) は頂点への
        // ベクトルを正規化し距離で減衰する (実機: d3d7light.golden の pl- 系列)
        let Some((ux, uy, uz, attenuation)) = light_terms(data, light_type, rv) else {
            continue;
        };
        let dot = nx * -ux + ny * -uy + nz * -uz;
        if dot <= 0.0 {
            continue;
        }
        // 鏡面 — ハーフベクトル h = normalize(l + v) で max(0, n・h)^power。
        // v は頂点から原点への正規化ベクトル (頂点ごとの視線 — 実機: d3d7light.golden
        // の spec- 系列。平行視線や反射ベクトルでは値が合わない)
        if specular_on && vlen != 0.0 {
            let hx = -ux - px / vlen;
            let hy = -uy - py / vlen;
            let hz = -uz - pz / vlen;
            let hlen = (hx * hx + hy * hy + hz * hz).sqrt();
            if hlen != 0.0 {
                let nh = nx * (hx / hlen) + ny * (hy / hlen) + nz * (hz / hlen);
                if nh > 0.0 {
                    let spec = libm::powf(nh, power) * attenuation;
                    for (channel, slot) in spec_acc.iter_mut().enumerate() {
                        let mat_at = [8usize, 9, 10].get(channel).copied().unwrap_or(8);
                        let light_at = [5usize, 6, 7].get(channel).copied().unwrap_or(5);
                        let mat_spec = f32::from_bits(dev.material.get(mat_at).copied().unwrap_or(0));
                        let light_spec = f32::from_bits(data.get(light_at).copied().unwrap_or(0));
                        *slot += mat_spec * light_spec * spec;
                    }
                }
            }
        }
        let dot = dot * attenuation;
        // 光の diffuse は 1 から 4 (r,g,b,a)
        for (channel, slot) in acc.iter_mut().enumerate() {
            let shift = [16u32, 8, 0].get(channel).copied().unwrap_or(0);
            let src = if source_vertex { channel_f32(rv.color.checked_shr(shift).unwrap_or(0)) } else { f32::from_bits(dev.material.get(channel).copied().unwrap_or(0)) };
            let light_at = [1usize, 2, 3].get(channel).copied().unwrap_or(1);
            let light_color = f32::from_bits(data.get(light_at).copied().unwrap_or(0));
            *slot += src * light_color * dot;
        }
    }
    // 環境光 — ステート 139 の色 × 材料の ambient (4 から 7)
    let ambient = dev.states.get(139).copied().unwrap_or(0);
    for (channel, slot) in acc.iter_mut().enumerate() {
        let shift = [16u32, 8, 0].get(channel).copied().unwrap_or(0);
        let state_channel = channel_f32(ambient.checked_shr(shift).unwrap_or(0));
        let ambient_at = [4usize, 5, 6].get(channel).copied().unwrap_or(4);
        let mat_ambient = f32::from_bits(dev.material.get(ambient_at).copied().unwrap_or(0));
        *slot += state_channel * mat_ambient;
    }
    // 鏡面と放射 — 放射は材料の emissive (12 から 14) をそのまま足す (実機: emis-half)
    for (channel, slot) in acc.iter_mut().enumerate() {
        let emissive_at = [12usize, 13, 14].get(channel).copied().unwrap_or(12);
        *slot += spec_acc.get(channel).copied().unwrap_or(0.0) + f32::from_bits(dev.material.get(emissive_at).copied().unwrap_or(0));
    }
    let r = channel_u8(acc.first().copied().unwrap_or(0.0));
    let g = channel_u8(acc.get(1).copied().unwrap_or(0.0));
    let b = channel_u8(acc.get(2).copied().unwrap_or(0.0));
    Ok((rv.color & 0xff00_0000) | r.checked_shl(16).unwrap_or(0) | g.checked_shl(8).unwrap_or(0) | b)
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
    write_out(ctx, API, out.get(), &(if enabled { 0x80u32 } else { 0 }).to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}
/// `count` 個の球の、中心の並びと半径の並びのバイト数。
///
/// # 契約
/// - 拒む: 32 ビットの空間に収まらない数なら `None`
/// - 後: 中心は一つ 12 バイト、半径は一つ 4 バイト @test(too_many_spheres_are_refused)
fn sphere_bytes(count: u32) -> Option<(u32, u32)> {
    Some((count.checked_mul(12)?, count.checked_mul(4)?))
}

/// 合成行列 `total` の錐台の面。並びは左・右・上・下・前・奥 (実機のビットの順) で、内側は a·x+b·y+c·z+d >= 0。
///
/// # 契約
/// - 後: 行ベクトルの規則で、行列の列の和と差 @test(a_sphere_is_measured_against_each_plane)
fn frustum(total: &[u32; 16]) -> [[f32; 4]; 6] {
    let [m0, m1, m2, m3, m4, m5, m6, m7, m8, m9, m10, m11, m12, m13, m14, m15] = total.map(f32::from_bits);
    let (x, y, z, w) = ([m0, m4, m8, m12], [m1, m5, m9, m13], [m2, m6, m10, m14], [m3, m7, m11, m15]);
    let mix = |[a, b, c, d]: [f32; 4], own: f32, far: f32| [own * a + far * w[0], own * b + far * w[1], own * c + far * w[2], own * d + far * w[3]];
    [mix(x, 1.0, 1.0), mix(x, -1.0, 1.0), mix(y, -1.0, 1.0), mix(y, 1.0, 1.0), mix(z, 1.0, 0.0), mix(z, -1.0, 1.0)]
}

/// 球が面の並び `planes` のどれと交わり、どれの外にあるか。
///
/// # 契約
/// - 後: 番号 idx の面と交われば 1<<idx、完全に外ならさらに 0x1000<<idx @test(a_sphere_is_measured_against_each_plane) @test(sake::guests d3d7csv::the_default_host_matches_windows)
fn outside(planes: &[[f32; 4]; 6], [x, y, z]: [f32; 3], radius: f32) -> u32 {
    let bits = [0x1001u32, 0x2002, 0x4004, 0x8008, 0x1_0010, 0x2_0020];
    planes.iter().zip(bits).fold(0, |found, ([a, b, c, d], bit)| {
        let norm = (a * a + b * b + c * c).sqrt();
        let distance = (a * x + b * y + c * z + d) / norm;
        // 交わりは二乗の比較 — 負の半径でも実機の並びを再現する (d3d7csv.golden の negr)
        if distance * distance < radius * radius {
            found | bit & 0x3f
        } else if distance < -radius {
            found | bit
        } else {
            found
        }
    })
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
    let planes = frustum(&total);
    let (center_bytes, radius_bytes) = sphere_bytes(count.0).ok_or(unsupported(API, DdrawCase::UnreadableArgs))?;
    let centers = read_in(ctx, API, centers.get(), center_bytes)?;
    let radii = read_in(ctx, API, radii.get(), radius_bytes)?;
    let centers = centers.as_chunks::<4>().0.as_chunks::<3>().0;
    let results: Vec<u32> = centers.iter().zip(radii.as_chunks::<4>().0).map(|(center, radius)| outside(&planes, center.map(f32::from_le_bytes), f32::from_le_bytes(*radius))).collect();
    for (at, dword) in (0u32..).zip(&results) {
        let place = at.checked_mul(4).and_then(|offset| out.get().checked_add(offset)).ok_or(state("答えの番地"))?;
        write_out(ctx, API, place, &dword.to_le_bytes())?;
    }
    Ok(Reply::Return(DD_OK))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 中心の並びが 4 GiB を越える数は、0 個とみなさずに断る。
    #[test]
    fn too_many_spheres_are_refused() {
        assert_eq!(sphere_bytes(3), Some((36, 12)));
        assert_eq!(sphere_bytes(u32::MAX / 12), Some((u32::MAX / 12 * 12, u32::MAX / 12 * 4)));
        assert_eq!(sphere_bytes(u32::MAX / 12 + 1), None);
        assert_eq!(sphere_bytes(0x4000_0000), None);
    }

    /// 変換なしの錐台は x と y が -1 から 1、z が 0 から 1。
    #[test]
    fn a_sphere_is_measured_against_each_plane() {
        let planes = frustum(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0].map(f32::to_bits));
        let at = |center| outside(&planes, center, 0.25);
        assert_eq!(at([0.0, 0.0, 0.5]), 0);
        assert_eq!([at([-1.0, 0.0, 0.5]), at([1.0, 0.0, 0.5]), at([0.0, 1.0, 0.5]), at([0.0, -1.0, 0.5]), at([0.0, 0.0, 0.0]), at([0.0, 0.0, 1.0])], [1, 2, 4, 8, 0x10, 0x20]);
        assert_eq!([at([-3.0, 0.0, 0.5]), at([3.0, 0.0, 0.5]), at([0.0, 3.0, 0.5]), at([0.0, -3.0, 0.5]), at([0.0, 0.0, -3.0]), at([0.0, 0.0, 3.0])], [0x1001, 0x2002, 0x4004, 0x8008, 0x1_0010, 0x2_0020]);
    }
}
