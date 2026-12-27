//! IDirect3DDevice の Pick と GetPickRecords。計算は [`sake_ddraw_core::pick`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags, Number, ValueType};
use sake::win::ctx::Ctx;
use sake_ddraw_core::execute::Step;
use sake_ddraw_core::pick::{At, answer, hits};

use super::early::{any_early, any_early_mut, set_render_state_early};
use super::execute::{Program, program};
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, read_word, read_words, write_out, write_words};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::refs::core_of;

/// 三角形の列の D3DPRIMITIVETYPE。
const TRIANGLES: u32 = 4;

/// IDirect3DDevice::Pick。実行バッファの命令を辿り (状態は装置に残り、頂点は装置の範囲に入る)、矩形の左上の画素を覆う三角形を覚える。
/// 場面の外でも呼べて、描かず、実行バッファの dsStatus は書き換えない (実機: guest/d3d1pick.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn pick(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given, view, flags, rect): (ComObject, ComObject, ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::Pick";
    let core = core_of(ctx.dll(), this.0);
    if flags.0 != 0 {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    }
    let [column, row, ..]: [u32; 4] = read_words(ctx, API, rect.get())?;
    let Program { done, .. } = program(ctx, API, (core, given.0, view.0))?;
    let at = At { column: column.cast_signed(), row: row.cast_signed() };
    let mut found = Vec::new();
    for step in done.steps {
        match step {
            Step::State(index, value) => {
                if !matches!(set_render_state_early(ctx, (ComObject(core), ValueType(index), Number(value)))?, Reply::Return(DD_OK)) {
                    return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
                }
            }
            Step::Draw { kind: TRIANGLES, offset, bytes } => {
                found.extend(hits(&bytes, offset, at).map_err(|_uneven| unsupported(API, DdrawCase::OtherExecuteBuffer))?);
            }
            Step::Draw { .. } => {}
        }
    }
    let early = any_early_mut(ctx.dll_mut(), API, core)?;
    early.executed.add(&done.made);
    early.picked = found;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice::GetPickRecords。数を返し、呼び手の数が足りるときだけ記録を書く (実機: guest/d3d1pick.golden の given の行)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_pick_records(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, records): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::GetPickRecords";
    let core = core_of(ctx.dll(), this.0);
    let found = any_early(ctx.dll(), API, core)?.picked.clone();
    let room = read_word(ctx, API, count.get())?;
    let (total, bytes) = answer(&found, room);
    write_words(ctx, API, count.get(), &[total])?;
    if records.get() != 0 && !bytes.is_empty() {
        write_out(ctx, API, records.get(), &bytes)?;
    }
    Ok(Reply::Return(DD_OK))
}
