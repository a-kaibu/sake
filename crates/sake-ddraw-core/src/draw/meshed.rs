//! メモリの頂点の列を描く。画面座標の頂点はそのまま、XYZ 系は変換して、HAL の装置は HAL の手順で描く。

use sake_raster::fixed3d::fvf_stride;
use sake_winapi::step::Halt;

use super::Shown;
use super::arrays::{Indices, read_run, remap, screen_vertices, strided_vertices};
use super::hal;
use super::render::{Drawing, render};
use super::transform::transformed;
use crate::borrow::Surfaces;
use crate::buffers::Run;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_INVALIDVERTEXTYPE, DD_OK, E_FAIL};
use crate::device7::broken;
use crate::figures::{Asked, Figures, Reading};
use crate::vertices::{self, vertices};

/// 画面の座標の頂点の形 (D3DFVF_TLVERTEX)。
pub(super) const TLVERTEX: u32 = 0x1c4;

/// メモリの頂点と、索引描画なら索引。
#[derive(Clone, Copy)]
pub(super) struct Meshed {
    pub(super) this: u32,
    pub(super) kind: u32,
    pub(super) fvf: u32,
    pub(super) vertices: u32,
    pub(super) count: u32,
    pub(super) flags: u32,
    pub(super) indices: Option<Indices>,
}

impl Meshed {
    const fn asked(self) -> Asked {
        Asked { kind: self.kind, count: self.count }
    }
}

fn refused(case: DdrawCase) -> Halt {
    Halt::Refused(case.into())
}

/// 読み方を決める。描かない種類なら `None`。
fn reading(asked: Asked, indices: Option<Indices>) -> Option<(Reading, Option<Indices>)> {
    let read = Reading::of(asked, indices.map(|Indices { at, count }| (at, count)))?;
    let indices = read.indices.map(|(at, count)| Indices { at, count });
    Some((read, indices))
}

/// 頂点の形 (FVF) で、画面座標の頂点と XYZ 系の頂点の描画に分ける。形が 0 なら E_FAIL。
pub(super) fn meshed(state: &mut Surfaces<'_>, args: Meshed, shown: &mut Shown) -> Result<u32, Halt> {
    match args.fvf {
        0 => {
            state.table.device7(args.this)?;
            Ok(E_FAIL)
        }
        TLVERTEX if state.table.any_device7(args.this)?.rasterizer.draws_in_software() => placed(state, args, shown),
        _ => projected(state, args, shown),
    }
}

/// TLVERTEX の頂点を読み、必要なら索引で並べ替えて描く。
fn placed(state: &mut Surfaces<'_>, args: Meshed, shown: &mut Shown) -> Result<u32, Halt> {
    if args.flags != 0 {
        return Err(refused(DdrawCase::NonzeroFlag));
    }
    state.table.device7(args.this)?;
    // 実機: 未知の種類 99 は何もせず DD_OK (d3d7tri.golden の draw-badtype)。
    let Some((read, indices)) = reading(args.asked(), args.indices) else { return Ok(DD_OK) };
    let bytes = read_run(state, args.vertices, Run { count: read.used, stride: 32 })?;
    let (verts, loose) = remap(state, indices, screen_vertices(&bytes, read.used)?)?;
    render(state, args.this, Drawing::Screen(Figures::of(read.topology, &verts), None, loose), shown)
}

/// XYZ 系の頂点を world・view・projection の順に写し、clip 空間で z を切って描く。
pub(super) fn projected(state: &mut Surfaces<'_>, args: Meshed, shown: &mut Shown) -> Result<u32, Halt> {
    let Meshed { this, fvf, vertices: at, count, flags, indices, kind: _ } = args;
    // 実機: 画面座標の頂点の DrawPrimitive は、旗のどの値でも同じに描く (d3d7halcopy.golden の flag*)。
    if flags != 0 && (indices.is_some() || fvf & 0x0e != 0x04) {
        return Err(refused(DdrawCase::NonzeroFlag));
    }
    if !state.table.any_device7(this)?.rasterizer.draws_in_software() {
        return hal::draw(state, args, shown);
    }
    let Some((read, indices)) = reading(args.asked(), indices) else { return Ok(DD_OK) };
    let stride = fvf_stride(fvf);
    // XYZRHW は変換済み。x・y・z・rhw、diffuse・specular・uv の順で読み、そのまま画面へ描く。
    // 頂点フォグでは specular の alpha が係数になる (実機: d3d7fog.golden)
    if fvf & 0x0e == 0x04 {
        let bytes = read_run(state, at, Run { count: read.used, stride })?;
        let verts = vertices::screen(&bytes, fvf).ok_or(broken("頂点の語"))?;
        let (verts, loose) = remap(state, indices, verts)?;
        return render(state, this, Drawing::Screen(Figures::of(read.topology, &verts), None, loose), shown);
    }
    // 位置の形は XYZ (0x2) だけ。それ以外は扱えない
    if fvf & 0x0e != 0x02 {
        return Err(refused(DdrawCase::OtherPositionFvf));
    }
    let bytes = read_run(state, at, Run { count, stride })?;
    flat(state, this, (read, indices), Flat { fvf, bytes: &bytes, unused: &[] }, shown)
}

/// 平らなバイト列にした XYZ 系の頂点。
pub(super) struct Flat<'a> {
    pub(super) fvf: u32,
    pub(super) bytes: &'a [u8],
    /// 図形に使わない、渡された頂点 (Direct3D 5・6 の索引の組の頂点のうち、索引の指さないもの)。
    pub(super) unused: &'a [u8],
}

/// 平らな XYZ 系の頂点を描く。DrawPrimitive 系と strided 系で共有する。
fn flat(state: &mut Surfaces<'_>, this: u32, (read, indices): (Reading, Option<Indices>), Flat { fvf, bytes, unused }: Flat<'_>, shown: &mut Shown) -> Result<u32, Halt> {
    let lighting = state.table.device7(this)?.states.get(137) != Some(&0);
    if read.used > read.count {
        // 実機は渡した頂点だけを変換し、足りない頂点には、前の描画が作業用のメモリに残した値を使う (d3d7prims の count 04 02 と違い、変換つきの頂点では決まらない)。
        return Err(refused(DdrawCase::LeftoverVertex));
    }
    let moved = transformed(state.table, this, bytes, (fvf, lighting))?;
    let (moved, mut loose) = remap(state, indices, moved)?;
    if !unused.is_empty() {
        loose.extend(transformed(state.table, this, unused, (fvf, lighting))?);
    }
    render(state, this, Drawing::Projected(Figures::of(read.topology, &moved), loose), shown)
}

/// ゲストのメモリから読んだのでない頂点の並び (Direct3D 5・6 の Begin と End の間に集めたものと、実行バッファの頂点) を描く。
pub(super) fn gathered_bytes(state: &mut Surfaces<'_>, this: u32, asked: Asked, Flat { fvf, bytes, unused }: Flat<'_>, shown: &mut Shown) -> Result<u32, Halt> {
    let Some((read, indices)) = reading(asked, None) else { return Ok(DD_OK) };
    if fvf & 0x0e == 0x04 {
        let verts = screen_vertices(bytes, read.used)?;
        let loose = vertices(unused, unused.as_chunks::<32>().0.len()).ok_or(broken("頂点の読み"))?;
        return render(state, this, Drawing::Screen(Figures::of(read.topology, &verts), None, loose), shown);
    }
    flat(state, this, (read, indices), Flat { fvf, bytes, unused }, shown)
}

/// strided の XYZ 頂点を平らにして描く。
///
/// 位置が XYZ でなければ 0x887602e1。ライティングが切れていれば法線の配列は読まない (実機: d3d7dps.golden)。
pub(super) fn strided(state: &mut Surfaces<'_>, args: Meshed, shown: &mut Shown) -> Result<u32, Halt> {
    let Meshed { this, fvf, vertices: data, count, flags, indices, kind: _ } = args;
    if flags != 0 {
        return Err(refused(DdrawCase::NonzeroFlag));
    }
    let dev = state.table.device7(this)?;
    if fvf & 0x0e != 0x02 {
        // 実機: TLVERTEX (XYZRHW) は変換済みなので strided では受けず、primitive の種類・
        // シーン・頂点の数より先に 0x887602e1 (d3d7dps.golden の dps/dps-zero)。
        return Ok(D3DERR_INVALIDVERTEXTYPE);
    }
    let lighting = dev.states.get(137) != Some(&0);
    if count == 0 {
        return Ok(DD_OK);
    }
    let Some((read, indices)) = reading(args.asked(), indices) else { return Ok(DD_OK) };
    let (bytes, built) = strided_vertices(state, data, (count, fvf, lighting))?;
    flat(state, this, (read, indices), Flat { fvf: built, bytes: &bytes, unused: &[] }, shown)
}
