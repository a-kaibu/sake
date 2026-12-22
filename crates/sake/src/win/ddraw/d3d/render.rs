//! 画面の固定小数点の頂点を、線分・三角形として描画先の帯へ走査する。

use crate::win::cases::DdrawCase;
use super::super::api::{DD_OK, surface};
use super::super::Surface;
use super::super::refs::{drop_ref, retain};
use super::super::plane::Format;
use super::super::raster::{self, Vertex, rasterize, vertex};
use super::super::transfer::{read_band, write_band};
use super::{device7, device7_mut};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::{Reply, state};

/// 描くときに読み書きできる深度の面か。
///
/// # 契約
/// - 拒む: 16 ビットのほかの深度は、描いた値を Windows と比べていないので `End`
/// - 後: 16 ビットの深度の面
///
/// 篩型で絞らない: 状態を見るだけ
#[flux_rs::spec(fn(&Surface, &str) -> Result<(), End>)]
pub(super) fn drawn_depth(surface: &Surface, api: &'static str) -> Result<(), End> {
    if surface.described.bits == 16 && surface.described.flags == 0x400 { Ok(()) } else { Err(unsupported(api, DdrawCase::DrawnDepthFormat)) }
}

/// 索引で頂点を並べ替える — 実機は範囲外の索引で落ちるので、超える索引は扱えない使い方とする。
/// `indices` はゲストの番地と 16 ビットの索引の数。無ければ頂点をそのまま返す。
///
/// # 契約
/// - 拒む: 読めない索引、頂点の数を超える索引なら `End`
/// - 後: 索引の示す頂点の列 — i 番目は verts[indices[i]]
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や数はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn<T>(&mut Ctx<Ddraw>, &str, Option<(u32, u32)>, Vec<T>) -> Result<Vec<T>, End>)]
pub(super) fn remap_by_indices<T: Copy>(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, indices: Option<(u32, u32)>, verts: Vec<T>) -> Result<Vec<T>, End> {
    let Some((indices, index_count)) = indices else {
        return Ok(verts);
    };
    let idx_bytes = super::super::api::read_in(ctx, api, indices, index_count.checked_mul(2).ok_or(state("索引の大きさ"))?)?;
    let mut remapped = Vec::new();
    for pair in idx_bytes.as_chunks::<2>().0 {
        let pick = usize::from(u16::from_le_bytes(*pair));
        remapped.push(*verts.get(pick).ok_or(unsupported(api, DdrawCase::IndexBeyondVertices))?);
    }
    Ok(remapped)
}

/// 頂点のバイト列を count 個の TLVERTEX として読む。
///
/// # 契約
/// - 拒む: バイトが足りなければ内部の不変条件の違反 (`End`)
/// - 後: 読んだ頂点の列
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], u32) -> Result<Vec<Vertex>, End>)]
pub(super) fn parse_vertices(bytes: &[u8], count: u32) -> Result<Vec<Vertex>, End> {
    let mut verts = Vec::new();
    for index in 0..usize::try_from(count).unwrap_or(usize::MAX) {
        let at = index.checked_mul(32).ok_or(state("頂点の番号"))?;
        let slice = bytes.get(at..at.checked_add(32).ok_or(state("頂点の大きさ"))?).ok_or(state("頂点の読み"))?;
        verts.push(vertex(slice).ok_or(state("頂点の読み"))?);
    }
    Ok(verts)
}

/// 頂点の列を線分へ分ける。
///
/// # 契約
/// - 前: primtype は LINELIST か LINESTRIP
/// - 拒む: 失敗しない
/// - 後: 描く線分 — LIST は二つごと、STRIP は隣り合う対
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn<T>(u32, &[T]) -> Vec<[T; 2]>)]
pub(super) fn segments_of<T: Copy>(primtype: u32, verts: &[T]) -> Vec<[T; 2]> {
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    let mut segments = Vec::new();
    if primtype == D3DPT_LINELIST {
        for pair in verts.as_chunks::<2>().0 {
            segments.push(*pair);
        }
    } else if primtype == D3DPT_LINESTRIP {
        for window in verts.windows(2) {
            if let [va, vb] = window {
                segments.push([*va, *vb]);
            }
        }
    }
    segments
}

/// 頂点の列を三角形へ分ける。
///
/// # 契約
/// - 前: primtype は TRIANGLELIST か TRIANGLESTRIP
/// - 拒む: 失敗しない
/// - 後: 描く三角形 — STRIP は奇数の三角形の後ろ二つを入れ替えて巻きを保つ
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn<T>(u32, &[T]) -> Vec<[T; 3]>)]
pub(super) fn triangles_of<T: Copy>(primtype: u32, verts: &[T]) -> Vec<[T; 3]> {
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    let mut triangles = Vec::new();
    if primtype == D3DPT_TRIANGLELIST {
        for triple in verts.as_chunks::<3>().0 {
            triangles.push(*triple);
        }
    } else if primtype == D3DPT_TRIANGLESTRIP && verts.len() >= 3 {
        for window in verts.windows(3) {
            let odd = triangles.len() % 2 == 1;
            if let [va, vb, vc] = window {
                if odd {
                    triangles.push([*va, *vc, *vb]);
                } else {
                    triangles.push([*va, *vb, *vc]);
                }
            }
        }
    }
    triangles
}

/// 変換済み頂点を直接使うときだけ、装置が最後のバッファを保持する。
/// XYZ は変換後の頂点を使うので、元のバッファを保持しない。
///
/// # 契約
/// - 前: this は装置、next は描画に使った頂点バッファまたは None
/// - 拒む: 参照の増減や装置の取得に失敗すると End
/// - 後: 同じバッファなら何もせず、切り替えたときは前の参照を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 古いバッファを解放する途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Option<u32>) -> Result<(), End>)]
fn bind_vertices(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, next: Option<u32>) -> Result<(), End> {
    let previous = device7(ctx.dll(), api, this)?.vertex_buffer;
    if previous == next {
        return Ok(());
    }
    if let Some(buffer) = next {
        retain(ctx, api, buffer)?;
    }
    device7_mut(ctx.dll_mut(), api, this)?.vertex_buffer = next;
    if let Some(buffer) = previous {
        drop_ref(ctx, buffer)?;
    }
    Ok(())
}

/// 縦か横が 2 のべきでないテクスチャで描いたときの答え。
const D3DERR_TEXTURE_SIZE: u32 = 0x8876_02d1;

/// 頂点の列を種類にしたがって帯へ描く。DrawPrimitive と DrawIndexedPrimitive の共有の尾部。
///
/// # 契約
/// - 拒む: 主面の描画先なら `End`
/// - 後: 描画先へプリミティブを塗り、直接使った頂点バッファを装置が保持する。縦か横が 2 のべきでないテクスチャなら何も描かず 0x887602d1
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯の読み書きや前の頂点バッファの解放の途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, &[Vertex], Option<u32>) -> Result<Reply, End>)]
pub(super) fn render(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, primtype: u32, verts: &[Vertex], buffer: Option<u32>) -> Result<Reply, End> {
    let (ddraw, core, env) = ctx.parts();
    let process = core.process;
    let dev = device7(ddraw, api, this)?;
    let cull = dev.states.get(22).copied().unwrap_or(3);
    let surface_id = dev.surface;
    // BOTHSRCALPHA (12)・BOTHINVSRCALPHA (13) を src に据えると dst の因子は据えた値に関わらず
    // 連動する (実機: d3d7blend.golden の bothsrc — dst に ZERO を据えても INVSRCALPHA で混ざる)
    let srcblend = dev.states.get(19).copied().unwrap_or(2);
    let dstblend = dev.states.get(20).copied().unwrap_or(1);
    let (srcblend, dstblend) = match srcblend {
        12 => (5, 6),
        13 => (6, 5),
        other => (other, dstblend),
    };
    let blend = raster::Blend {
        enable: dev.states.get(27).copied().unwrap_or(0) != 0,
        src: srcblend,
        dst: dstblend,
        atest: (
            dev.states.get(15).copied().unwrap_or(0) != 0,
            dev.states.get(25).copied().unwrap_or(8),
            dev.states.get(24).copied().unwrap_or(0),
        ),
    };
    let fog = raster::Fog {
        enable: dev.states.get(28).copied().unwrap_or(0) != 0,
        mode: dev.states.get(35).copied().unwrap_or(0),
        color: dev.states.get(34).copied().unwrap_or(0),
        start: dev.states.get(36).copied().unwrap_or(0),
        end: dev.states.get(37).copied().unwrap_or(0x3f80_0000),
        density: dev.states.get(38).copied().unwrap_or(0x3f80_0000),
    };
    // テクスチャのステージの設定 (段 0) — 書いたもの、無ければ既定
    let tss = |index: u32| dev.texstates.iter().find(|(at, st, _)| *at == 0 && *st == index).map_or_else(|| super::super::texstate_default(0, index), |(_, _, v)| *v);
    let stage_cfg = ((tss(1), tss(2), tss(3)), (tss(4), tss(5), tss(6)), (tss(13), tss(14)), tss(16) == 2);
    let segments = segments_of(primtype, verts);
    let triangles = triangles_of(primtype, verts);
    let tex_handle = dev.textures.iter().find(|(at, _)| *at == 0).map_or(0, |(_, h)| *h);
    if let Ok(texture) = surface(ddraw, api, tex_handle)
        && !(texture.plane.width().is_power_of_two() && texture.plane.height().is_power_of_two())
    {
        // 実機: RGB Emulation は、縦か横が 2 のべきでないテクスチャでは何も描かない (d3d7halcopy.golden の rgb.odd)。
        return Ok(Reply::Return(D3DERR_TEXTURE_SIZE));
    }
    let key_enabled = dev.states.get(41).copied().unwrap_or(0) != 0;
    let mut tex_band = None;
    if tex_handle != 0
        && let Ok(texsurf) = surface(ddraw, api, tex_handle)
        && texsurf.format() != Format::Indexed8
    {
        if texsurf.format().masks().is_none() {
            return Err(unsupported(api, DdrawCase::DrawnTextureFormat));
        }
        // 実機: COLORKEYENABLE (41) が立っていて面にキーがあれば、合うテクセルは透ける (d3d7ckey.golden)
        let key = if key_enabled { texsurf.key.map(|low| texsurf.format().keyed(low)) } else { None };
        tex_band = read_band(process, env, api, texsurf, texsurf.plane.bounds()).ok().map(|texband| (texband, texsurf.plane, texsurf.format(), key));
    }
    // 深度 — 描画先に深度の面が貼り付いていて、テスト (ステート 7) が効いていれば読む
    let zbuf_id = surface(ddraw, api, surface_id)?.zbuf();
    let zenable = dev.states.get(7).copied().unwrap_or(0) != 0;
    let zwrite = dev.states.get(14).copied().unwrap_or(1) != 0;
    let zfunc = dev.states.get(23).copied().unwrap_or(4);
    let mut zband = None;
    if zenable && let Some(zbuf) = zbuf_id && let Ok(zsurface) = surface(ddraw, api, zbuf) {
        drawn_depth(zsurface, api)?;
        let zbounds = zsurface.plane.bounds();
        zband = read_band(process, env, api, zsurface, zbounds).ok();
    }
    let target = surface(ddraw, api, surface_id)?;
    let plane = target.plane;
    let format = target.format();
    let bounds = plane.bounds();
    let mut band = read_band(process, env, api, target, bounds)?;
    for pair in &segments {
        raster::rasterize_line(&mut band.bytes, band.plane, format, &pair[0], &pair[1]);
    }
    for triple in &triangles {
        let [t0, t1, t2] = *triple;
        let Some(first) = t1.x.checked_sub(t0.x).and_then(|dx| t2.y.checked_sub(t0.y).and_then(|dy| dx.checked_mul(dy))) else { continue };
        let Some(second) = t2.x.checked_sub(t0.x).and_then(|dx| t1.y.checked_sub(t0.y).and_then(|dy| dx.checked_mul(dy))) else { continue };
        let Some(area) = first.checked_sub(second) else { continue };
        if area == 0 {
            continue;
        }
        // 実機: 既定のカリング (3) では面積が負 (時計回り) を描かない (d3d7tri.golden の intcw)
        let draw = match cull {
            1 => true,
            2 => area < 0,
            _ => area > 0,
        };
        if draw {
            let view = tex_band.as_ref().map(|(texband, texplane, texformat, key)| raster::Texture {
                bytes: texband.bytes.as_slice(),
                plane: *texplane,
                format: *texformat,
                colorop: stage_cfg.0,
                alphaop: stage_cfg.1,
                address: stage_cfg.2,
                linear: stage_cfg.3,
                key: *key,
            });
            let mut depth = zband.as_mut().map(|zb| raster::Depth { bytes: zb.bytes.as_mut_slice(), plane: zb.plane, zwrite, zfunc });
            rasterize(&mut band.bytes, band.plane, format, triple, area, raster::Pipe { texture: view.as_ref(), blend, depth: depth.as_mut(), fog });
        }
    }
    write_band(ctx, &band)?;
    if let Some(zb) = zband {
        write_band(ctx, &zb)?;
    }
    bind_vertices(ctx, api, this, buffer)?;
    Ok(Reply::Return(DD_OK))
}
