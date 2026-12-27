//! 装置の状態へ値を据え、値の持つオブジェクトを留めることと外すこと ([`sake_d3d9_core::d3d8::bound`]) を、描画と Reset から呼ぶ。

use sake::end::End;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Halt, halted};
pub(super) use sake_d3d9_core::d3d8::state::{Key, State, Values};
use sake_d3d9_core::d3d8::bound;

use super::D3d8;
use crate::counts::clean;

/// 関数 `api` の止まり方 `halt`。
pub(super) fn ended(ctx: &Ctx<'_, '_, D3d8>, api: &'static str, halt: Halt) -> End {
    match halted(api, ctx.at(), halt) {
        Err(end) => end,
        Ok(_) => state("番地に触れない所の止まり方"),
    }
}

/// 装置 `device` の状態 `key` に値 `words` を据える ([`bound::set_value`])。
///
/// # 契約
/// - 拒む: 装置でないか、値の持つオブジェクトが無ければ `api` の `End`
/// - 後: 値が `words` になり、消えた物を返した @test(sake::guests d3d8state::the_default_host_matches_windows)
pub(super) fn set_value(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, device: u32, key: Key, words: Vec<u32>) -> Result<(), End> {
    let freed = bound::set_value(&mut ctx.dll_mut().objects, ComObject(device), key, words).map_err(|halt| ended(ctx, api, halt))?;
    clean(ctx, freed)
}

/// 値 `values` の持つオブジェクトの留めを外す ([`bound::release_values`])。
///
/// # 契約
/// - 前: `values` は留めた値で、もうどの表にも無い @caller
/// - 拒む: 留めが無ければ `End`
/// - 後: 全ての留めを外し、消えた物を返した @test(sake::guests d3d8reset::the_default_host_matches_windows)
pub(super) fn release_values<I: IntoIterator<Item = (Key, Vec<u32>)>>(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, values: I) -> Result<(), End> {
    let freed = bound::release_values(&mut ctx.dll_mut().objects, values).map_err(|halt| ended(ctx, api, halt))?;
    clean(ctx, freed)
}
