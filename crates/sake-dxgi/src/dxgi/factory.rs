//! dxgi.dll の関数 (CreateDXGIFactory・CreateDXGIFactory1)。

use sake::guest::Va;
use super::object::{Kind, hand_out, place, release};
use super::Dxgi;
use sake_d3d11_core::watches::Watches;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;

/// 実装している dxgi の関数。
pub static APIS: [Api; 2] = [
    api!(Dxgi, "CreateDXGIFactory", create_dxgi_factory),
    api!(Dxgi, "CreateDXGIFactory1", create_dxgi_factory1),
];

/// 新しい工場の、`iid` に答える面を `out` へ書く。
///
/// # 契約
/// - 拒む: 測っていない IID、書けない出力先なら `End`
/// - 後: 答える面があれば参照 1 で S_OK、無ければ工場を作らず E_NOINTERFACE で NULL を書く @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, bool, (Va, Va)) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, first: bool, (iid, out): (Va, Va)) -> Result<Reply, End> {
    let id = place(ctx.dll_mut(), Kind::Factory { first, watches: Watches::default() }, Vec::new(), Vec::new())?;
    ctx.dll_mut().retain(id)?;
    ctx.mark(sake::win::companions::Deed::Factory);
    let reply = hand_out(ctx, api, id, (iid, out))?;
    release(ctx, id)?;
    Ok(reply)
}

/// CreateDXGIFactory — IDXGIFactory1 に答えない工場。
///
/// # 契約
/// - 拒む: 測っていない IID、書けない出力先なら `End`
/// - 後: 答える面があれば参照 1 で S_OK、無ければ E_NOINTERFACE で NULL を書く @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (Va, Va)) -> Result<Reply, End>)]
fn create_dxgi_factory(ctx: &mut Ctx<'_, '_, Dxgi>, args: (Va, Va)) -> Result<Reply, End> {
    create(ctx, "CreateDXGIFactory", false, args)
}

/// CreateDXGIFactory1。
///
/// # 契約
/// - 拒む: 測っていない IID、書けない出力先なら `End`
/// - 後: 答える面があれば参照 1 で S_OK、無ければ E_NOINTERFACE で NULL を書く @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (Va, Va)) -> Result<Reply, End>)]
fn create_dxgi_factory1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (Va, Va)) -> Result<Reply, End> {
    create(ctx, "CreateDXGIFactory1", true, args)
}
