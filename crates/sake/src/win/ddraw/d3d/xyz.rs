//! XYZ 系の頂点の変換と、material/light の状態とライティング。

use crate::win::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, write_out};
use super::super::Device7 as Device7State;
use super::super::raster;
use super::clip::{ClipVertex, clip_project};
use super::render::render;
use super::{device7, device7_mut, fvf_stride, mat_mul};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::{Reply, state};

/// XYZ 系の頂点ひとつ — 変換前の座標と色と uv。
struct XyzVertex {
    x: u32,
    y: u32,
    z: u32,
    nx: u32,
    ny: u32,
    nz: u32,
    color: u32,
    fog: u32,
    tu: u32,
    tv: u32,
}

/// XYZ 系の描画に渡す引数の束 — メモリの頂点と、索引描画なら索引の場所と数。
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

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、方向光でも点光でもスポットでもない灯った光、
///   読めない頂点か索引、0 でないフラグなら `End`
/// - 後: XYZ 系の頂点を world・view・projection の順に写し、clip 空間で z を切り、
///   w で割ってビューポートに写して描く。ライティング (137) が有効で法線が無ければ黒
///   (実機: d3d7vert.golden)。DIFFUSE が無ければ白。未知の種類は何もせず DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点か索引か帯の読み書きの途中で止まる
pub(super) fn draw_xyz_primitive(ctx: &mut Ctx<'_, '_, Ddraw>, args: XyzDrawArgs) -> Result<Reply, End> {
    let XyzDrawArgs { api, this, primtype, fvf, vertices, count, flags, indices } = args;
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    if flags != 0 {
        return Err(unsupported(api, DdrawCase::NonzeroFlag));
    }
    // XYZRHW は変換済み — x・y・z・rhw、diffuse・specular・uv の順で読み、そのまま画面へ描く。
    // 頂点フォグでは specular の alpha が係数になる (実機: d3d7fog.golden)
    if fvf & 0x0e == 0x04 {
        let _ = device7(ctx.dll(), api, this)?;
        if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
            return Ok(Reply::Return(DD_OK));
        }
        let stride = fvf_stride(fvf);
        let bytes_len = count.checked_mul(stride).ok_or(state("頂点の大きさ"))?;
        let bytes = read_in(ctx, api, vertices, bytes_len)?;
        let tex_pairs = fvf.checked_shr(8).unwrap_or(0) & 0x0f;
        let mut verts = Vec::new();
        for chunk in bytes.as_chunks::<4>().0.chunks(usize::try_from(stride).unwrap_or(1) / 4) {
            let bits = |index: usize| chunk.get(index).copied().map(u32::from_le_bytes).unwrap_or(0);
            let diffuse_at = 4usize;
            let specular_at = diffuse_at.saturating_add(usize::from(fvf & 0x40 != 0));
            let uv_at = specular_at.saturating_add(usize::from(fvf & 0x80 != 0));
            let color = if fvf & 0x40 != 0 { bits(diffuse_at) } else { 0xffff_ffff };
            let specular = if fvf & 0x80 != 0 { bits(specular_at) } else { 0 };
            verts.push(raster::Vertex {
                x: raster::fixed(bits(0)).unwrap_or(0),
                y: raster::fixed(bits(1)).unwrap_or(0),
                z: raster::fixed(bits(2)).unwrap_or(0),
                zbits: bits(2),
                color,
                fog: specular.checked_shr(24).unwrap_or(0) & 0xff,
                tu: if tex_pairs > 0 { raster::fixed(bits(uv_at)).unwrap_or(0) } else { 0 },
                tv: if tex_pairs > 0 { raster::fixed(bits(uv_at.saturating_add(1))).unwrap_or(0) } else { 0 },
            });
        }
        let verts = if let Some((indices, index_count)) = indices {
            let idx_len = index_count.checked_mul(2).ok_or(state("索引の大きさ"))?;
            let idx_bytes = read_in(ctx, api, indices, idx_len)?;
            super::render::remap_by_indices(api, &idx_bytes, index_count, &verts)?
        } else {
            verts
        };
        return render(ctx, api, this, primtype, &verts, None);
    }
    // 位置の形は XYZ (0x2) だけ — それ以外は扱えない
    if fvf & 0x0e != 0x02 {
        return Err(unsupported(api, DdrawCase::OtherPositionFvf));
    }
    let stride = fvf_stride(fvf);
    let bytes_len = count.checked_mul(stride).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(ctx, api, vertices, bytes_len)?;
    draw_xyz_flat_bytes(ctx, XyzFlatArgs { api, this, primtype, fvf, bytes: &bytes, indices })
}

/// 平らな XYZ の描画に渡す引数の束。
pub(super) struct XyzFlatArgs<'a> {
    pub(super) api: &'static str,
    pub(super) this: u32,
    pub(super) primtype: u32,
    pub(super) fvf: u32,
    pub(super) bytes: &'a [u8],
    pub(super) indices: Option<(u32, u32)>,
}

/// 平らなバイト列にした XYZ 系の頂点を描く — DrawPrimitive 系と strided 系で共有。
///
/// # 契約
/// - 前: bytes は頂点のストライド幅の列。fvf の位置は XYZ
/// - 拒む: 法線のある頂点で対応しないライティング、読めない索引なら `End`
/// - 後: world・view・projection の順に写し、clip 空間で z を切り、w で割ってビューポートに写して描く。
///   未知の種類は何もせず DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 索引か帯の読み書きの途中で止まる
pub(super) fn draw_xyz_flat_bytes(ctx: &mut Ctx<'_, '_, Ddraw>, args: XyzFlatArgs<'_>) -> Result<Reply, End> {
    let XyzFlatArgs { api, this, primtype, fvf, bytes, indices } = args;
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    let dev = device7(ctx.dll(), api, this)?;
    let lighting = dev.states.get(137).copied().unwrap_or(1) != 0;
    let viewport = dev.viewport;

    if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
        return Ok(Reply::Return(DD_OK));
    }
    let transformed = xyz_transform(ctx, api, this, bytes, fvf, lighting)?;
    let transformed = if let Some((indices, index_count)) = indices {
        let idx_len = index_count.checked_mul(2).ok_or(state("索引の大きさ"))?;
        let idx_bytes = read_in(ctx, api, indices, idx_len)?;
        super::render::remap_by_indices(api, &idx_bytes, index_count, &transformed)?
    } else {
        transformed
    };
    let (primtype, verts) = clip_project(&transformed, primtype, viewport);
    render(ctx, api, this, primtype, &verts, None)
}

/// world (1)・view (2)・projection (3) の行列を読む。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 行優先 16 個のビットの行列3つ — 未設定なら零
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(&Device7State) -> ([u32; 16], [u32; 16], [u32; 16]))]
fn read_transforms(dev: &Device7State) -> ([u32; 16], [u32; 16], [u32; 16]) {
    let at = |index: usize| dev.transforms.get(index).copied().unwrap_or([0u32; 16]);
    (at(1), at(2), at(3))
}

/// world (1) × view (2) × projection (3) の合成行列を読む。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 行優先 16 個のビットの合成行列
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(&Device7State) -> [u32; 16])]
fn combined_transform(dev: &Device7State) -> [u32; 16] {
    let (world, view, proj) = read_transforms(dev);
    mat_mul(&mat_mul(&world, &view), &proj)
}


/// XYZ 系の頂点を読み、world・view・projection の順に clip 空間へ変換する —
/// DrawPrimitive と DrawIndexedPrimitive で共有。
///
/// # 契約
/// - 前: bytes は頂点のストライド幅の列。this は IDirect3DDevice7 のオブジェクト
/// - 拒む: 法線のある頂点で対応しないライティングなら `End`
/// - 後: clip 空間の頂点の列 — 透視割りと z のクリッピングはまだ
/// - 変える: なし
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32, &[u8], u32, bool) -> Result<Vec<ClipVertex>, End>)]
pub(super) fn xyz_transform(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, bytes: &[u8], fvf: u32, lighting: bool) -> Result<Vec<ClipVertex>, End> {
    let stride = fvf_stride(fvf);
    // 頂点を読む — x・y・z、法線は読み飛ばし、diffuse・specular・uv の順
    let mut raw_verts = Vec::new();
    let has_diffuse = fvf & 0x40 != 0;
    let tex_pairs = fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    for chunk in bytes.as_chunks::<4>().0.chunks(usize::try_from(stride).unwrap_or(1) / 4) {
        let bits = |index: usize| chunk.get(index).copied().map(u32::from_le_bytes).unwrap_or(0);
        let normal_skip = if fvf & 0x10 != 0 { 3usize } else { 0 };
        let diffuse_at = 3usize.saturating_add(normal_skip);
        let specular_skip = if fvf & 0x80 != 0 { 1usize } else { 0 };
        let uv_at = diffuse_at.saturating_add(if has_diffuse { 1 } else { 0 }).saturating_add(specular_skip);
        let color = if has_diffuse { bits(diffuse_at) } else { 0xffff_ffff };
        let specular_at = diffuse_at.saturating_add(if has_diffuse { 1 } else { 0 });
        let specular = if fvf & 0x80 != 0 { bits(specular_at) } else { 0 };
        let has_normal = fvf & 0x10 != 0;
        raw_verts.push(XyzVertex { x: bits(0), y: bits(1), z: bits(2), nx: if has_normal { bits(3) } else { 0 }, ny: if has_normal { bits(4) } else { 0 }, nz: if has_normal { bits(5) } else { 0 }, color, fog: specular.checked_shr(24).unwrap_or(0) & 0xff, tu: if tex_pairs > 0 { bits(uv_at) } else { 0 }, tv: if tex_pairs > 0 { bits(uv_at.saturating_add(1)) } else { 0 } });
    }
    // 変換 — world (1) × view (2) × projection (3) の合成行列を掛ける
    let dev = device7(ctx.dll(), api, this)?;
    let (world, view, proj) = read_transforms(dev);
    let wv = mat_mul(&world, &view);
    let total = mat_mul(&wv, &proj);
    // 法線は world×view の 3x3 の逆行列で変換する (実機: d3d7light.golden の lit-ztwo —
    // z を 2 倍にすると法線の z は 0.5 になる。正規化はしない)
    let normal_matrix = invert3([wv[0], wv[1], wv[2], wv[4], wv[5], wv[6], wv[8], wv[9], wv[10]]);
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
        // ライティングが有効なら灯す — 法線が無ければ黒 (実機: d3d7vert.golden)。
        // 法線があれば方向光・点光の拡散と環境光を足す (d3d7light.golden)
        let color = if lighting { light_vertex(ctx, api, this, rv, normal_matrix)? } else { rv.color };
        verts.push(ClipVertex { x: clip[0], y: clip[1], z: clip[2], w: clip[3], color, fog: rv.fog, tu: rv.tu, tv: rv.tv });
    }
    Ok(verts)
}

/// 小さい正の整数を正確に浮動小数点へ — u16 に収まらなければ 0。
///
/// # 契約
/// - 拒む: 失敗しない (大きければ 0)
/// - 後: 値の等しい f32
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> f32)]
fn small_f32(value: u32) -> f32 {
    u16::try_from(value).map(f32::from).unwrap_or(0.0)
}

/// 3x3 の逆行列 — 余因子の展開で、各演算は単精度で丸める。行列は行優先の 9 個。
///
/// # 契約
/// - 拒む: 失敗しない (零行列なら零を返す)
/// - 後: 逆行列の 9 個のビット
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 9]) -> [u32; 9])]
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
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: value / 255
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> f32)]
fn channel_f32(value: u32) -> f32 {
    small_f32(value & 0xff) / small_f32(255)
}

/// 0 から 1 の浮動小数点を 8 ビットのチャンネルに — ×256 の切り捨てで 255 に被える
/// (実機: d3d7light.golden — 0.5 は 128、1/√2 は 181)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 0 から 255 のチャンネル
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(f32) -> u32)]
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
    u32::try_from(fixed.checked_shr(32).unwrap_or(0)).unwrap_or(255)
}

/// 3 つの float のビット (オフセット at から) を正規化する — 零なら `None`。
///
/// # 契約
/// - 拒む: 失敗しない — 零なら `None`
/// - 後: 長さ 1 のベクトル
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u32; 26], usize) -> Option<(f32, f32, f32)>)]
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
///
/// # 契約
/// - 拒む: 失敗しない — 届かない・分母 0 なら `None`
/// - 後: 向き (x,y,z) と減衰。方向光の減衰は 1
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u32; 26], u32, &XyzVertex) -> Option<(f32, f32, f32, f32)>)]
fn light_terms(data: &[u32; 26], light_type: u32, rv: &XyzVertex) -> Option<(f32, f32, f32, f32)> {
    if light_type == 3 {
        let (ux, uy, uz) = normalized(data, 16)?;
        return Some((ux, uy, uz, 1.0));
    }
    let px = f32::from_bits(data.get(13).copied().unwrap_or(0));
    let py = f32::from_bits(data.get(14).copied().unwrap_or(0));
    let pz = f32::from_bits(data.get(15).copied().unwrap_or(0));
    let vx = f32::from_bits(rv.x) - px;
    let vy = f32::from_bits(rv.y) - py;
    let vz = f32::from_bits(rv.z) - pz;
    let dist = (vx * vx + vy * vy + vz * vz).sqrt();
    let range = f32::from_bits(data.get(19).copied().unwrap_or(0));
    if dist > range {
        return None;
    }
    let att0 = f32::from_bits(data.get(21).copied().unwrap_or(0));
    let att1 = f32::from_bits(data.get(22).copied().unwrap_or(0));
    let att2 = f32::from_bits(data.get(23).copied().unwrap_or(0));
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
        let theta = f32::from_bits(data.get(24).copied().unwrap_or(0));
        let phi = f32::from_bits(data.get(25).copied().unwrap_or(0));
        let falloff = f32::from_bits(data.get(20).copied().unwrap_or(0));
        let cos_inner = (theta / 2.0).cos();
        let cos_outer = (phi / 2.0).cos();
        if cos_angle >= cos_inner {
            1.0
        } else if cos_angle <= cos_outer {
            return None;
        } else {
            ((cos_angle - cos_outer) / (cos_inner - cos_outer)).powf(falloff)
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
///
/// # 契約
/// - 前: rv は法線のある頂点
/// - 拒む: 方向光でない灯った光があるなら `End`
/// - 後: 灯した色 (alpha は頂点のもの)
/// - 変える: なし
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32, &XyzVertex, [u32; 9]) -> Result<u32, End>)]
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
                    let spec = nh.powf(power) * attenuation;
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

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない引数なら `End`
/// - 後: 材料の 17 個のビットを据えて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn set_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, data): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetMaterial";
    let bytes = read_in(ctx, API, data, 68)?;
    let mut bits = [0u32; 17];
    for (slot, four) in bits.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*four);
    }
    device7_mut(ctx.dll_mut(), API, this)?.material = bits;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力なら `End`
/// - 後: 材料の 17 個のビットを写して DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, data): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetMaterial";
    let material = device7(ctx.dll(), API, this)?.material;
    let mut bytes = Vec::with_capacity(68);
    for bits in material {
        bytes.extend_from_slice(&bits.to_le_bytes());
    }
    write_out(ctx, API, data, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない引数なら `End`
/// - 後: 光を据える。方向光 (type 3) で方向が零なら E_INVALIDARG (d3d7light.golden の
///   setlight — 最初のプローブで方向の位置を間違えた時に零になって弾かれた)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn set_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, idx, data): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetLight";
    const E_INVALIDARG: u32 = 0x8007_0057;
    let bytes = read_in(ctx, API, data, 104)?;
    let mut bits = [0u32; 26];
    for (slot, four) in bits.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*four);
    }
    // 方向光で方向が零なら弾く
    if bits.first().copied().unwrap_or(0) == 3 && bits.get(16).copied().unwrap_or(0) == 0 && bits.get(17).copied().unwrap_or(0) == 0 && bits.get(18).copied().unwrap_or(0) == 0 {
        let _ = device7(ctx.dll(), API, this)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // スポットで theta > phi なら弾く — 光は据え直されない (実機: d3d7light.golden の
    // sl-swapset — 前の設定のまま灯る)
    if bits.first().copied().unwrap_or(0) == 2 {
        let theta = f32::from_bits(bits.get(24).copied().unwrap_or(0));
        let phi = f32::from_bits(bits.get(25).copied().unwrap_or(0));
        if theta > phi {
            let _ = device7(ctx.dll(), API, this)?;
            return Ok(Reply::Return(E_INVALIDARG));
        }
    }
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    let was_enabled = dev.lights.iter().any(|(number, _, lit)| *number == idx && *lit);
    dev.lights.retain(|(number, _, _)| *number != idx);
    dev.lights.push((idx, bits, was_enabled));
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力なら `End`
/// - 後: 据えた光を写して DD_OK。無ければ零
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, idx, data): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetLight";
    let dev = device7(ctx.dll(), API, this)?;
    let found = dev.lights.iter().find(|(number, _, _)| *number == idx).map(|(_, bits, _)| *bits).unwrap_or([0u32; 26]);
    let mut bytes = Vec::with_capacity(104);
    for bits in found {
        bytes.extend_from_slice(&bits.to_le_bytes());
    }
    write_out(ctx, API, data, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: 光の番号を灯すか消すかにして DD_OK (d3d7light.golden の en)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn light_enable(ctx: &mut Ctx<'_, '_, Ddraw>, (this, idx, enable): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::LightEnable";
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    if let Some(entry) = dev.lights.iter_mut().find(|(number, _, _)| *number == idx) {
        entry.2 = enable != 0;
    } else {
        dev.lights.push((idx, [0u32; 26], enable != 0));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力なら `End`
/// - 後: 灯いていれば 0x80、消えていれば 0 を書く — 実機の RGB エミュレーションは
///   1 でなく 0x80 を返す (d3d7light.golden の geten)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_light_enable(ctx: &mut Ctx<'_, '_, Ddraw>, (this, idx, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetLightEnable";
    let dev = device7(ctx.dll(), API, this)?;
    let enabled = dev.lights.iter().any(|(number, _, lit)| *number == idx && *lit);
    write_out(ctx, API, out, &u32::from(enabled).checked_mul(0x80).unwrap_or(0).to_le_bytes())?;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn compute_sphere_visibility(ctx: &mut Ctx<'_, '_, Ddraw>, (this, centers, radii, count, _flags, out): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::ComputeSphereVisibility";
    let dev = device7(ctx.dll(), API, this)?;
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
    let n = usize::try_from(count).unwrap_or(0);
    let cbytes = read_in(ctx, API, centers, count.checked_mul(12).unwrap_or(0))?;
    let rbytes = read_in(ctx, API, radii, count.checked_mul(4).unwrap_or(0))?;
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
        for (idx, plane) in planes.iter().enumerate() {
            let norm = (plane[0] * plane[0] + plane[1] * plane[1] + plane[2] * plane[2]).sqrt();
            let distance = (plane[0] * cx + plane[1] * cy + plane[2] * cz + plane[3]) / norm;
            // 交わりは二乗の比較 — 負の半径でも実機の並びを再現する (d3d7csv.golden の negr)
            let shift = u32::try_from(idx).unwrap_or(0);
            let bit = 1u32.checked_shl(shift).unwrap_or(0);
            if distance * distance < radius * radius {
                dword |= bit;
            } else if distance < -radius {
                dword |= bit | 0x1000u32.checked_shl(shift).unwrap_or(0);
            }
        }
        results.push(dword);
    }
    for (at, dword) in results.iter().enumerate() {
        write_out(ctx, API, out.checked_add(u32::try_from(at).unwrap_or(0).checked_mul(4).unwrap_or(0)).unwrap_or(0), &dword.to_le_bytes())?;
    }
    Ok(Reply::Return(DD_OK))
}
