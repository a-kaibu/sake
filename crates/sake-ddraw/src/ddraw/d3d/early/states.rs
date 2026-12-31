//! 実行バッファとピックが置く状態。

use sake::win::kernel32::vm::ended;
use sake::win::args::{ComObject, Number, ValueType};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake_ddraw_core::device7::early::set_render_state_early;

use crate::ddraw::Ddraw;
use crate::ddraw::surface::surfaces;

/// 装置 `core` の状態 `index` を `value` にして、IDirect3DDevice3::SetRenderState の戻り値を返す。
pub(in crate::ddraw) fn set_state(ctx: &mut Ctx<'_, '_, Ddraw>, core: u32, (index, value): (u32, u32)) -> Result<u32, End> {
    const API: &str = "IDirect3DDevice3::SetRenderState";
    let answer = set_render_state_early(surfaces(ctx), (ComObject(core), ValueType(index), Number(value))).map_err(|halt| ended(API, halt))?;
    Ok(answer.value)
}
