//! d3dcompiler_47 が他の DLL とプロセス全体に頼むこと。d3dcompiler_47 の処理の関数が自分の状態 ([`super::D3dcompiler`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_cpu::exec::Access;

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest as _, GuestError};
use sake::win::api;
use sake::win::ctx::Ctx;
use sake::win::state;

use super::D3dcompiler;

/// kernel32 の関数 `name` の、ゲストから呼べる入口の番地。
///
/// # 契約
/// - 拒む: 入口が尽きたら `Unsupported`、kernel32 に無い名前なら `End`
/// - 後: 同じ関数なら同じ番地 @test(sake::guests d3dfiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
///
/// 篩型で絞らない: 名前はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str) -> Result<u32, End>)]
pub(super) fn kernel(ctx: &mut Ctx<'_, '_, D3dcompiler>, name: &'static str) -> Result<u32, End> {
    ctx.function_address(api::Dll::Kernel32, name)
}

/// ゲストの番地 `at` から `size` バイト。読めることを確かめてから入れ物を取るので、大きさがどれだけ大きくてもよい。
///
/// # 契約
/// - 拒む: 範囲のどこかを読めなければ `Fault`
/// - 後: 番地からのバイト @test(sake::guests d3dpremix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地と大きさはどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32, u32) -> Result<Vec<u8>, GuestError>)]
pub(super) fn bytes(ctx: &mut Ctx<'_, '_, D3dcompiler>, at: u32, size: u32) -> Result<Vec<u8>, GuestError> {
    let (at, size) = (Va::new(at), host_len(size));
    abi::probe(ctx.process(), ctx.env(), at, size, Access::Read)?;
    abi::read_vec(ctx.process(), ctx.env(), at, size)
}

/// 0 で終わるゲストの文字列 `at`。NULL なら空。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え
/// - 後: 0 の前のバイト @test(sake::guests d3dpremix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn c_text(ctx: &mut Ctx<'_, '_, D3dcompiler>, at: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    if at == 0 {
        return Ok(Ok(Vec::new()));
    }
    let read = abi::read_c_string(ctx.process(), ctx.env(), Va::new(at), usize::MAX).or_raise(ctx.at())?;
    Ok(match read {
        Ok(text) => Ok(text.ok_or(state("終わりの無い文字列"))?),
        Err(reply) => Err(reply),
    })
}

/// 0 で終わるゲストの UTF-16 の文字列 `at` を終わりまで読めるかを確かめる。NULL は読まない。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え
/// - 後: NULL か、0 の終わりまで読める @test(sake::guests d3dcompargs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32) -> Result<Result<(), Reply>, End>)]
pub(super) fn wide_ends(ctx: &mut Ctx<'_, '_, D3dcompiler>, at: u32) -> Result<Result<(), Reply>, End> {
    if at == 0 {
        return Ok(Ok(()));
    }
    let read = abi::read_wide(ctx.process(), ctx.env(), Va::new(at), usize::MAX).or_raise(ctx.at())?;
    Ok(read.map(|_| ()))
}
