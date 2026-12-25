//! 装置の状態 ([`State`]) に値を据えることと、値の持つオブジェクトの留めの付け外し。据える方法と読む方法は [`super::numbered`]・
//! [`super::fixed`]・[`super::bind`]・[`super::constants`]・[`super::declaration`]。
//!
//! 据えた資源は、参照が 0 になっても据えている間は中身が残り、外したときに消える ([`super::object::counts::pin`])。

use super::D3d9;
use super::object::counts::{pin, unpin};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_d3d9_core::d3d9::state::objects_in;
pub(super) use sake_d3d9_core::d3d9::state::{Key, Layout, STREAMS, State, Values, Words, Z_ENABLE};

/// 状態 `now` に据えた頂点の並び。
///
/// # 契約
/// - 拒む: [`Layout::words`] の作らない語なら `End`
/// - 後: [`State::layout`] @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn layout(now: &State) -> Result<Layout, End> {
    now.layout().ok_or(state("頂点の並びでない語"))
}

/// 装置 `device` の状態 `key` に値 `words` を据える。ブロックを記録しているときは装置の値を変えず、ブロックに足す。
///
/// # 契約
/// - 拒む: 装置でないか、値の持つオブジェクトが無ければ `api` の `End`
/// - 後: 値が `words` になり、値の持つオブジェクトを留め、前の値の持つオブジェクトの留めを外した @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 留めを外して消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key, Words) -> Result<(), End>)]
pub(super) fn set_value(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, key: Key, words: Words) -> Result<(), End> {
    if let Some(object) = key.held(&words) {
        pin(ctx.dll_mut(), api, object)?;
    }
    match ctx.dll_mut().device_mut(api, device)?.state.put(key, words) {
        Some(object) => unpin(ctx, api, object),
        None => Ok(()),
    }
}

/// 装置 `device` の状態 `key` を最初の値に戻す。
///
/// # 契約
/// - 拒む: 装置でないか、前の値の持つオブジェクトを消せなければ `api` の `End`
/// - 後: 据えた値が無く、前の値の持つオブジェクトの留めを外した @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 留めを外して消す途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表から外すだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key) -> Result<(), End>)]
pub(super) fn clear_value(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, key: Key) -> Result<(), End> {
    match ctx.dll_mut().device_mut(api, device)?.state.clear(key) {
        Some(object) => unpin(ctx, api, object),
        None => Ok(()),
    }
}

/// 値 `values` の持つオブジェクトを留める。
///
/// # 契約
/// - 拒む: 無いオブジェクトを持てば `End`
/// - 後: 値の持つオブジェクトの留めが一つずつ増えた @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 途中まで留めて止まる
///
/// 篩型で絞らない: 語はどの値でも (引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, &Values) -> Result<(), End>)]
pub(super) fn keep_values(d3d: &mut D3d9, api: &'static str, values: &Values) -> Result<(), End> {
    for object in objects_in(values) {
        pin(d3d, api, object)?;
    }
    Ok(())
}

/// 値 `values` の持つオブジェクトの留めを外す。
///
/// # 契約
/// - 前: `values` は留めた値で、もうどの表にも無い @caller
/// - 拒む: 留めが無ければ `End`
/// - 後: 全ての留めを外した @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Values) -> Result<(), End>)]
pub(super) fn release_values(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, values: Values) -> Result<(), End> {
    for object in objects_in(&values) {
        unpin(ctx, api, object)?;
    }
    Ok(())
}
