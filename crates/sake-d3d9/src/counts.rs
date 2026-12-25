//! Direct3D 8 と 9 のオブジェクトの参照と留めを変え、消えたものをゲストに返すこと。
//!
//! 数え方と消す順は [`sake_d3d9_core::common::lives`] が決める。DLL は、オブジェクトの表と、数えられないときの止まり方だけを渡す。

use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::{Ctx, DllState};
use sake_d3d9_core::common::lives::{self, Cleanup, Freed, Objects, Refused};

/// オブジェクトの表を持つ DLL の状態。
pub(crate) trait Counted: DllState + Objects<Memory = Va> {
    /// 数えられない訳 `refused` を、関数 `api` の止まり方にする。
    fn stopped(api: &'static str, refused: Refused) -> End;
}

/// 消えたオブジェクトの領域と区画を、順にゲストへ返す。
#[flux_rs::spec(fn(&mut Ctx<D>, Cleanup<Va>) -> Result<(), End>)]
fn clean<D: Counted>(ctx: &mut Ctx<'_, '_, D>, cleanup: Cleanup<Va>) -> Result<(), End> {
    for freed in cleanup.into_order() {
        match freed {
            Freed::Memory(base) => ctx.free_surface_memory(base)?,
            Freed::Object(addr) => ctx.free_com_object(addr)?,
        }
    }
    Ok(())
}

/// `this` の参照を一つ増やし、増やした後の数を返す。
///
/// # 契約
/// - 拒む: Direct3D のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 段の面ならテクスチャの、他はそのオブジェクトの参照が一つ増えた数。0 から 1 になれば持ち主の参照も増える @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 持ち主の参照を増やした後で面の参照があふれる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D, &str, u32) -> Result<u32, End>)]
pub(crate) fn retain<D: Counted>(d3d: &mut D, api: &'static str, this: u32) -> Result<u32, End> {
    lives::retain(d3d, this).map_err(|refused| D::stopped(api, refused))
}

/// `this` の参照を一つ手放し、手放した後の数を返す。0 になれば持ち主の参照を返し、留めが無ければオブジェクトを消す。
///
/// # 契約
/// - 拒む: Direct3D のオブジェクトでないか、DC を取ったままの面が消えるなら `End`
/// - 後: 段の面ならテクスチャの、他はそのオブジェクトの参照が一つ減った数。0 になれば持ち主の参照を返し、留めてあれば残し、他は中身と区画を返す @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
/// - 順序: オブジェクトを消してから持ち主の参照を返す
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D>, &str, u32) -> Result<u32, End>)]
pub(crate) fn drop_reference<D: Counted>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, this: u32) -> Result<u32, End> {
    let (left, cleanup) = lives::release(ctx.dll_mut(), this).map_err(|refused| D::stopped(api, refused))?;
    clean(ctx, cleanup)?;
    Ok(left)
}

/// オブジェクト `this` を参照の数に現れずに留める。テクスチャの段の面はテクスチャを留める。
///
/// # 契約
/// - 拒む: Direct3D のオブジェクトでなければ `End`。あふれれば `Limit(Objects)`
/// - 後: 留めが一つ増えた @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D, &str, u32) -> Result<(), End>)]
pub(crate) fn pin<D: Counted>(d3d: &mut D, api: &'static str, this: u32) -> Result<(), End> {
    lives::pin(d3d, this).map_err(|refused| D::stopped(api, refused))
}

/// オブジェクト `this` の留めを一つ外し、参照も留めも無くなれば消す。
///
/// # 契約
/// - 前: `this` は [`pin`] で留めたオブジェクト @caller
/// - 拒む: 留めが無いか、消せなければ `End`
/// - 後: 留めが一つ減り、参照も留めも無ければ中身と区画が無い @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D>, &str, u32) -> Result<(), End>)]
pub(crate) fn unpin<D: Counted>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, this: u32) -> Result<(), End> {
    let cleanup = lives::unpin(ctx.dll_mut(), this).map_err(|refused| D::stopped(api, refused))?;
    clean(ctx, cleanup)
}
