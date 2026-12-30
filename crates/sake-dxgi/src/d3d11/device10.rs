//! ID3D10Device の描画の段の方法のうち、引数か返す面が ID3D11DeviceContext と違うもの。
//!
//! 同じ引数のものは仮想関数の表から直ちの文脈の方法をそのまま呼ぶ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_d3d11_core::faces::Face;
use super::bind::{pointers};
use super::query::get_predication;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{face, put_words};

/// 出力先 `out` の `count` 個のポインタ (NULL の出力先は無いもの) を、面 `shown` の番地に差し替える。
///
/// # 契約
/// - 拒む: 読み書きできない番地か、オブジェクトでないポインタなら `End`
/// - 後: NULL でないポインタは同じオブジェクトの面 `shown`。参照の数は変えない @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (u32, u32), Face) -> Result<(), End>)]
fn reface(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (out, count): (u32, u32), shown: Face) -> Result<(), End> {
    if out == 0 {
        return Ok(());
    }
    let mut shows = Vec::new();
    for this in pointers(ctx, api, out, count)? {
        if this == 0 {
            shows.push(0);
        } else {
            let id = ctx.dll().id(api, this)?;
            shows.push(face(ctx, id, shown)?);
        }
    }
    put_words(ctx, api, Va::new(out), shows)
}

/// ID3D10Device1::GetPredication。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 条件の D3D10 の面 (参照を一つ増やす) か NULL と、その値 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_predication10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, value): (ComObject, Va, Va)) -> Result<Reply, End> {
    let reply = get_predication(ctx, (this, out, value))?;
    reface(ctx, "ID3D10Device1::GetPredication", (out.get(), 1), Face::D3d10Query)?;
    Ok(reply)
}
