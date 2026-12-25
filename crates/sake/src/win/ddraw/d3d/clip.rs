//! XYZ 系の頂点の clip 空間での z のクリッピングと、ビューポートへの投影。

use super::super::raster::{self, Vertex};
use super::render::{segments_of, triangles_of};

/// clip 空間の頂点 — 透視割り前の位置と、描く色と uv。
#[derive(Clone, Copy)]
pub(super) struct ClipVertex {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    pub(super) w: f32,
    pub(super) color: u32,
    pub(super) fog: u32,
    pub(super) tu: u32,
    pub(super) tv: u32,
}

/// z の clip 面 — 手前 (z=0) か奥 (z=w) か。
#[derive(Clone, Copy)]
enum Plane {
    Near,
    Far,
}

/// 面の内側への符号付きの距離。負なら外。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 内側なら 0 以上の値
/// - 変える: なし
fn distance(v: &ClipVertex, plane: Plane) -> f32 {
    match plane {
        Plane::Near => v.z,
        Plane::Far => v.w - v.z,
    }
}

/// 二つの色を t で混ぜる — チャンネルごとに線形に。
///
/// # 契約
/// - 前: t は 0 から 1
/// - 拒む: 失敗しない
/// - 後: 混ぜた色
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, f32) -> u32)]
fn mix_color(a: u32, b: u32, t: f32) -> u32 {
    let mut out = 0u32;
    for shift in [24u32, 16, 8, 0] {
        let ca = f32::from(u8::try_from(a.checked_shr(shift).unwrap_or(0) & 0xff).unwrap_or(0));
        let cb = f32::from(u8::try_from(b.checked_shr(shift).unwrap_or(0) & 0xff).unwrap_or(0));
        let mixed = (ca + (cb - ca) * t).round().clamp(0.0, 255.0);
        let fixed = raster::fixed(mixed.to_bits()).unwrap_or(0);
        let channel = u32::try_from(fixed.checked_shr(32).unwrap_or(0)).unwrap_or(0);
        out |= channel.checked_shl(shift).unwrap_or(0);
    }
    out
}

/// 頂点を clip 空間で t だけ補間する。
///
/// # 契約
/// - 前: t は 0 から 1
/// - 拒む: 失敗しない
/// - 後: 位置・色・uv を線形に補間した頂点
/// - 変える: なし
fn mix_vertex(a: &ClipVertex, b: &ClipVertex, t: f32) -> ClipVertex {
    let mix = |x: f32, y: f32| x + (y - x) * t;
    let tu = f32::from_bits(a.tu) + (f32::from_bits(b.tu) - f32::from_bits(a.tu)) * t;
    let tv = f32::from_bits(a.tv) + (f32::from_bits(b.tv) - f32::from_bits(a.tv)) * t;
    let fog = raster::trunc_u32((f32::from(u16::try_from(a.fog).unwrap_or(0)) + (f32::from(u16::try_from(b.fog).unwrap_or(0)) - f32::from(u16::try_from(a.fog).unwrap_or(0))) * t).round().clamp(0.0, 255.0));
    ClipVertex {
        x: mix(a.x, b.x),
        y: mix(a.y, b.y),
        z: mix(a.z, b.z),
        w: mix(a.w, b.w),
        color: mix_color(a.color, b.color, t),
        fog,
        tu: tu.to_bits(),
        tv: tv.to_bits(),
    }
}

/// 辺 a-b が plane と交わる位置の頂点。
///
/// # 契約
/// - 前: a と b は plane を挟む
/// - 拒む: 失敗しない (分母 0 なら a)
/// - 後: plane 上の補間した頂点
/// - 変える: なし
fn intersect(a: &ClipVertex, b: &ClipVertex, plane: Plane) -> ClipVertex {
    let da = distance(a, plane);
    let db = distance(b, plane);
    let denominator = da - db;
    if denominator == 0.0 {
        return *a;
    }
    mix_vertex(a, b, da / denominator)
}

/// 凸多角形を一つの z 面で切る (Sutherland–Hodgman)。
///
/// # 契約
/// - 前: 頂点は凸多角形の周順
/// - 拒む: 失敗しない
/// - 後: 面の内側に残る多角形の周順 — 全て外なら空
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&[ClipVertex], Plane) -> Vec<ClipVertex>)]
fn clip_plane(vertices: &[ClipVertex], plane: Plane) -> Vec<ClipVertex> {
    let mut out = Vec::new();
    for (index, current) in vertices.iter().enumerate() {
        let previous_at = index.checked_sub(1).unwrap_or_else(|| vertices.len().saturating_sub(1));
        let previous = vertices.get(previous_at).copied().unwrap_or(*current);
        let current_in = distance(current, plane) >= 0.0;
        let previous_in = distance(&previous, plane) >= 0.0;
        if current_in {
            if !previous_in {
                out.push(intersect(&previous, current, plane));
            }
            out.push(*current);
        } else if previous_in {
            out.push(intersect(&previous, current, plane));
        }
    }
    out
}

/// 三角形を z の手前と奥の面で切る。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 0<=z<=w に残る凸多角形 — 全て外なら空
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&[ClipVertex; 3]) -> Vec<ClipVertex>)]
fn clip_triangle_z(triangle: &[ClipVertex; 3]) -> Vec<ClipVertex> {
    let near = clip_plane(triangle, Plane::Near);
    clip_plane(&near, Plane::Far)
}

/// 線分を z の手前と奥の面で切る。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 0<=z<=w に残る線分 — 全て外なら `None`
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(ClipVertex, ClipVertex) -> Option<[ClipVertex; 2]>)]
fn clip_line_z(a: ClipVertex, b: ClipVertex) -> Option<[ClipVertex; 2]> {
    let mut pair = [a, b];
    for plane in [Plane::Near, Plane::Far] {
        let da = distance(&pair[0], plane);
        let db = distance(&pair[1], plane);
        if da < 0.0 && db < 0.0 {
            return None;
        }
        if da < 0.0 {
            pair[0] = intersect(&pair[0], &pair[1], plane);
        } else if db < 0.0 {
            pair[1] = intersect(&pair[0], &pair[1], plane);
        }
    }
    Some(pair)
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
pub(super) fn small_f32(value: u32) -> f32 {
    u16::try_from(value).map_or(0.0, f32::from)
}

/// ビューポート (D3DVIEWPORT7 の左上・幅・高さ) から画面の座標への写し。
#[derive(Clone, Copy)]
pub(super) struct Screen {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl Screen {
    /// 装置のビューポートの語 (左・上・幅・高さ・最小 z・最大 z) から。
    ///
    /// # 契約
    /// - 拒む: 失敗しない (u16 に収まらない位置や大きさは 0)
    /// - 後: 左上と大きさを浮動小数点にした写し
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&[u32; 6]) -> Screen)]
    pub(super) fn of(viewport: &[u32; 6]) -> Self {
        let [left, top, width, height, _, _] = viewport.map(small_f32);
        Self { left, top, width, height }
    }

    /// 正規化した装置の座標 (-1 から 1、y は上向き) を画面の座標にする。画面の座標には大きさに
    /// 比例しない +2^-20 のバイアスが乗る (実機: d3d7dps.golden — ちょうど整数の位置に来る頂点で、
    /// バイアスが無ければ灯るはずの左端の列が灯らない。d3d7pv.golden — 8→8+2^-20、0→2^-20)。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 画面の (x, y)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 座標はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Screen, f32, f32) -> (f32, f32))]
    pub(super) fn place(&self, ndc_x: f32, ndc_y: f32) -> (f32, f32) {
        let bias = f32::from_bits(0x3580_0000);
        (self.left + (ndc_x + 1.0) * self.width / 2.0 + bias, self.top + (1.0 - ndc_y) * self.height / 2.0 + bias)
    }
}

/// 0 なら 0、さもなければ固定小数点 — 失敗すれば 0。
///
/// # 契約
/// - 拒む: 失敗しない (NaN・無限なら 0)
/// - 後: 2^32 を 1 とする固定小数点の値
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> i128)]
fn fixed_or_zero(bits: u32) -> i128 {
    raster::fixed(bits).unwrap_or(0)
}

/// clip 空間の頂点をビューポートの固定小数点の画面へ投影する。
///
/// # 契約
/// - 拒む: 失敗しない (w が 0 か有限でないか、画面の座標にできなければ `None`)
/// - 後: 画面の固定小数点の頂点
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&ClipVertex, &[u32; 6]) -> Option<Vertex>)]
fn project(v: &ClipVertex, viewport: &[u32; 6]) -> Option<Vertex> {
    if !v.w.is_finite() || v.w == 0.0 {
        return None;
    }
    let ndc_x = v.x / v.w;
    let ndc_y = v.y / v.w;
    let (sx, sy) = Screen::of(viewport).place(ndc_x, ndc_y);
    let z_ndc = v.z / v.w;
    Some(Vertex { x: raster::fixed(sx.to_bits())?, y: raster::fixed(sy.to_bits())?, z: raster::fixed(z_ndc.to_bits()).unwrap_or(0), color: v.color, fog: v.fog, zbits: z_ndc.to_bits(), tu: raster::fixed(v.tu).unwrap_or(0), tv: fixed_or_zero(v.tv) })
}

/// clip 空間の頂点列を、z で切って画面へ投影する。三角形は切った多角形を扇に分け、
/// 結果は常に TRIANGLELIST / LINELIST の平たい列になる。
///
/// # 契約
/// - 前: primtype は三角形か線分の種類
/// - 拒む: 失敗しない
/// - 後: 出力の primitive type と、画面の固定小数点の頂点列
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[ClipVertex], u32, [u32; 6]) -> (u32, Vec<Vertex>))]
pub(super) fn clip_project(vertices: &[ClipVertex], primtype: u32, viewport: [u32; 6]) -> (u32, Vec<Vertex>) {
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    if primtype == D3DPT_LINELIST || primtype == D3DPT_LINESTRIP {
        let mut out = Vec::new();
        for pair in segments_of(primtype, vertices) {
            if let Some([clipped_0, clipped_1, ..]) = clip_line_z(pair[0], pair[1]) {
                let Some(a) = project(&clipped_0, &viewport) else { continue };
                let Some(b) = project(&clipped_1, &viewport) else { continue };
                out.extend([a, b]);
            }
        }
        return (D3DPT_LINELIST, out);
    }
    let mut out = Vec::new();
    for triple in triangles_of(primtype, vertices) {
        let polygon = clip_triangle_z(&triple);
        for index in 1..polygon.len().saturating_sub(1) {
            let Some(a) = polygon.first().and_then(|v| project(v, &viewport)) else { continue };
            let Some(b) = polygon.get(index).and_then(|v| project(v, &viewport)) else { continue };
            let Some(c) = polygon.get(index.saturating_add(1)).and_then(|v| project(v, &viewport)) else { continue };
            out.extend([a, b, c]);
        }
    }
    (D3DPT_TRIANGLELIST, out)
}
