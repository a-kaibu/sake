//! 頂点の読みと、core の描画の呼び出し。

use sake_ddraw_core::buffers::Run;
pub(super) use sake_ddraw_core::draw::render::Drawing;
use sake_ddraw_core::draw::Shown;
use sake_ddraw_core::vertices::{picked, unpicked, vertices};
use sake_num::Clamped;
use sake_raster::soft3d::vertex::Vertex;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::vm::ended;
use sake::win::api::unsupported;
use sake::win::{Reply, state};
use crate::ddraw::Ddraw;
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::surface::surfaces;

/// 索引で頂点を並べ替える — 実機は範囲外の索引で落ちるので、超える索引は扱えない使い方とする。
/// `indices` はゲストの番地と 16 ビットの索引の数。無ければ頂点をそのまま返す。二つ目は索引が一度も指さない頂点。
#[flux_rs::spec(fn<T>(&mut Ctx<Ddraw>, &str, Option<(u32, u32)>, Vec<T>) -> Result<(Vec<T>, Vec<T>), End>)]
pub(super) fn remap_by_indices<T: Copy>(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, indices: Option<(u32, u32)>, verts: Vec<T>) -> Result<(Vec<T>, Vec<T>), End> {
    let Some((indices, index_count)) = indices else {
        return Ok((verts, Vec::new()));
    };
    let idx_bytes = super::super::api::read_in(ctx, api, indices, Run { count: index_count, stride: 2 }.bytes().ok_or(state("索引の大きさ"))?)?;
    let ordered = picked(&verts, &idx_bytes).ok_or(unsupported(api, DdrawCase::IndexBeyondVertices))?;
    Ok((ordered, unpicked(&verts, &idx_bytes)))
}

/// 頂点のバイト列を count 個の TLVERTEX として読む。
pub(super) fn parse_vertices(bytes: &[u8], count: u32) -> Result<Vec<Vertex>, End> {
    vertices(bytes, usize::clamped(count)).ok_or(state("頂点の読み"))
}

/// 図形を描画先へ描き、画面に見せて、壊れた本体を返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Drawing) -> Result<Reply, End>)]
pub(super) fn render(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, drawing: Drawing) -> Result<Reply, End> {
    let mut shown = Shown::default();
    let value = sake_ddraw_core::draw::render::render(&mut surfaces(ctx), this, drawing, &mut shown).map_err(|halt| ended(api, halt))?;
    crate::ddraw::shown::carry_out(ctx, shown)?;
    Ok(Reply::Return(value))
}
