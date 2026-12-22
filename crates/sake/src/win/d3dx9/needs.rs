//! d3dx9 が他の DLL とプロセス全体に頼むこと。d3dx9 の処理の関数が自分の状態 ([`super::D3dx9`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::d3dcompiler::blob;

use super::D3dx9;

/// `bytes` を中身にした参照 1 の ID3DXBuffer (ID3DBlob と同じオブジェクト) を作り、出力先 `out` (NULL なら作らない) へ書く。
///
/// # 契約
/// - 拒む: 区画かヒープのブロックを取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: `out` が NULL でなければ、`bytes` を持つ新しい ID3DXBuffer のポインタを書いた @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
pub(super) fn put_buffer(ctx: &mut Ctx<'_, '_, D3dx9>, out: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    if out.get() == 0 {
        return Ok(Ok(()));
    }
    let at = ctx.at();
    let (win, env) = ctx.whole();
    blob::put(&mut Ctx::new(win, env, at), out, bytes)
}
