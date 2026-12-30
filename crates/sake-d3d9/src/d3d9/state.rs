//! まだ `Ctx` を受け取る関数が、装置の状態 ([`State`]) に値を据える窓口。据え方は [`sake_d3d9_core::d3d9::setting`]。

use super::D3d9;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::halted;
use crate::counts::clean;
use sake_d3d9_core::d3d9::setting;
pub(super) use sake_d3d9_core::d3d9::state::{Key, State, Words};

/// 装置 `device` の状態 `key` に値 `words` を据える。ブロックを記録しているときは装置の値を変えず、ブロックに足す。
///
/// # 契約
/// - 拒む: 装置でないか、値の持つオブジェクトが無ければ `api` の `End`
/// - 後: 値が `words` になり、値の持つオブジェクトを留め、前の値の持つオブジェクトの留めを外した @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key, Words) -> Result<(), End>)]
pub(super) fn set_value(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, key: Key, words: Words) -> Result<(), End> {
    match setting::set_value(&mut ctx.dll_mut().objects, device, key, words) {
        Ok(cleanup) => clean(ctx, cleanup),
        Err(halt) => Err(match halted(api, ctx.at(), halt) {
            Err(end) => end,
            Ok(_) => state("状態を据える途中で番地の例外が起きた"),
        }),
    }
}
