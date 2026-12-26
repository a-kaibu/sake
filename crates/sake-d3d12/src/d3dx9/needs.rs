//! d3dx9 が他の DLL とプロセス全体に頼むこと。d3dx9 の処理の関数が自分の状態 ([`super::D3dx9`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_cpu::f80::F80;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3dx9::cases::D3dx9Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::heap;
use crate::d3dcompiler::blob;
use sake::win::state;

pub use sake_float::Floats;
pub use sake::win::float::thread;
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
    blob::put(&mut ctx.beside(), out, bytes)
}

/// 呼んだスレッドの浮動小数点の計算の環境 (MXCSR の丸め方と x87 の制御語)。
///
/// # 契約
/// - 拒む: どちらかの例外を隠していなければ `End` ([`D3dx9Case::UnmaskedFloats`])
/// - 後: スレッドの丸め方と精度の、例外の起きていない環境 @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn floats(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str) -> Result<Floats, End> {
    thread::environment(ctx)?.ok_or(unsupported(api, D3dx9Case::UnmaskedFloats))
}

/// 呼んだスレッドの xmm5 と xmm6 の上の二つの欄 (単精度のビット)。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 欄の順に、xmm5 の二つと xmm6 の二つ @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 欄はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>) -> Result<[u32; 4], End>)]
pub(super) fn upper_lanes(ctx: &mut Ctx<'_, '_, D3dx9>) -> Result<[u32; 4], End> {
    let [.., fifth, sixth, _] = thread::cpu(ctx)?.sse.xmm;
    let upper = |register: u128| {
        let [_, _, _, _, _, _, _, _, a, b, c, d, e, f, g, h] = register.to_le_bytes();
        [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])]
    };
    let ([a, b], [c, d]) = (upper(fifth), upper(sixth));
    Ok([a, b, c, d])
}

/// 単精度の値 `bits` を、呼んだスレッドの x87 の登録に積む (float を返す関数の答え)。
///
/// # 契約
/// - 拒む: 積む先が空きでなければ `End`
/// - 後: ST(0) が `bits` の値 @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ビットはどの値でも (登録の値に全て収まる)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32) -> Result<(), End>)]
pub(super) fn push_single(ctx: &mut Ctx<'_, '_, D3dx9>, bits: u32) -> Result<(), End> {
    let fpu = &mut thread::cpu(ctx)?.fpu;
    if !fpu.room() {
        return Err(state("float を返す x87 の登録に空きが無い"));
    }
    fpu.push(F80::from_f32_bits(bits).value);
    Ok(())
}

/// プロセスのヒープから `size` バイトのブロックを取る (中身は前の持ち主のまま)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 頼まれた大きさの、8 バイトの境のブロックの先頭 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (確かめて取るだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, D3dx9>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// [`heap_alloc`] で取ったブロック `start` をプロセスのヒープへ返す。
///
/// # 契約
/// - 前: `start` は [`heap_alloc`] が返して空けていないブロック @caller
/// - 拒む: ゲストが先に解放していれば内部の不変条件の違反
/// - 後: ブロックを空いた範囲に戻した @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックでなければ止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32) -> Result<(), End>)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, D3dx9>, start: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::return_bytes(&mut Ctx::new(win, env, at), start, "ID3DXMatrixStack の行列のブロック")
}
