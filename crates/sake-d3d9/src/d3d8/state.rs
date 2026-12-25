//! 装置の状態へ値を据え、値の持つオブジェクトを留めることと外すこと。番号と値の表は [`sake_d3d9_core::d3d8::state`]。

use super::D3d8;
use super::object::{pin, unpin};
use sake::end::End;
use sake::win::ctx::Ctx;
pub(super) use sake_d3d9_core::d3d8::state::{Key, RENDER_STATES, STAGE_COUNT, STAGE_STATES, STREAMS, State, Values, full_view};

/// 装置 `device` の状態 `key` に値 `words` を据える。塊を記録しているときは装置の値を変えず、塊に足す。
///
/// # 契約
/// - 拒む: 装置でないか、値の持つオブジェクトが無ければ `api` の `End`
/// - 後: 値が `words` になり、値の持つオブジェクトを留め、前の値の持つオブジェクトの留めを外した @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 留めを外して消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Key, Vec<u32>) -> Result<(), End>)]
pub(super) fn set_value(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, device: u32, key: Key, words: Vec<u32>) -> Result<(), End> {
    if let Some(object) = key.held(&words) {
        pin(ctx.dll_mut(), api, object)?;
    }
    let old = ctx.dll_mut().device_mut(api, device)?.state.put(key, words);
    release_values(ctx, api, old.map(|words| (key, words)))
}

/// 値 `values` の持つオブジェクトの留めを外す。
///
/// # 契約
/// - 前: `values` は留めた値で、もうどの表にも無い @caller
/// - 拒む: 留めが無ければ `End`
/// - 後: 全ての留めを外した @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, I) -> Result<(), End>)]
pub(super) fn release_values<I: IntoIterator<Item = (Key, Vec<u32>)>>(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, values: I) -> Result<(), End> {
    for (key, words) in values {
        if let Some(object) = key.held(&words) {
            unpin(ctx, api, object)?;
        }
    }
    Ok(())
}
