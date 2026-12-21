//! 仮想メモリ (kernel32 の VirtualAlloc・VirtualFree・VirtualQuery・VirtualProtect) と命令のキャッシュ (FlushInstructionCache)。


use crate::win::error::WinError;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use sake_cpu::exec::Access;

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "VirtualAlloc", virtual_alloc),
    api!(Kernel32, "VirtualFree", virtual_free),
    api!(Kernel32, "VirtualQuery", virtual_query),
    api!(Kernel32, "VirtualProtect", virtual_protect),
    api!(Kernel32, "FlushInstructionCache", flush_instruction_cache),
];

#[cfg(kani)]
mod proofs;

/// # 契約
/// - 拒む: なし
/// - 後: どのプロセスのハンドル (NULL・でたらめな値・スレッドの擬似ハンドルも) と範囲 (割り当てていない番地・大きな長さも) でも TRUE。最後のエラーは変えない (Windows 実機 guest/flushic.golden)。翻訳した命令は書き込みの見張りが捨てるので、ここで捨てるものは無い @test(sake::guests flushic::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
const fn flush_instruction_cache(_: &mut Ctx<'_, '_, Kernel32>, (process, base, size): (u32, u32, u32)) -> Result<Reply, End> {
    Ok(Reply::Return(flush_answer(process, base, size)))
}

/// FlushInstructionCache の答え。
///
/// # 契約
/// - 後: どの引数でも TRUE @test(sake::guests flushic::the_default_host_matches_windows) @kani(flush_instruction_cache_true)
///
/// 篩型で絞らない: 引数はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32, u32, u32) -> u32)]
const fn flush_answer(_process: u32, _base: u32, _size: u32) -> u32 {
    TRUE
}

/// # 契約
/// - 拒む: 確保の途中の失敗
/// - 後: 確保か予約した場所。できなければ最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保の途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn virtual_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, size, kind, protect): (u32, u32, u32, u32)) -> Result<Reply, End> {
    match needs::virtual_alloc(ctx, addr, size, kind, protect)? {
        Ok(base) => Ok(Reply::Return(base)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// # 契約
/// - 拒む: 解放の途中の失敗
/// - 後: 解放して TRUE。できなければ最後のエラーを付けて FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 解放の途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn virtual_free(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, size, kind): (u32, u32, u32)) -> Result<Reply, End> {
    match needs::virtual_free(ctx, addr, size, kind)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// # 契約
/// - 拒む: Windows と形の違う確保やイメージの書き込めるページを問う
/// - 後: 長さが構造体より短ければ BAD_LENGTH、利用者の範囲の外なら INVALID_PARAMETER、NULL でない書けない受け取り先なら NOACCESS (見張りのページなら見張りを外して GUARD_PAGE_VIOLATION。guest/guard.golden の api_out) を付けて 0。そうでなければ答えを (NULL なら書かずに) 28 (最後のエラーは変えない) @test(sake::guests vquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn virtual_query(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, info, length): (u32, u32, u32)) -> Result<Reply, End> {
    if length < crate::win::kernel32::vm::BasicInfo::LEN {
        return ctx.fail(WinError::BAD_LENGTH, 0);
    }
    let answer = match needs::virtual_query(ctx, addr)? {
        Ok(answer) => answer,
        Err(error) => return ctx.fail(error, 0),
    };
    // NULL の受け取り先は、何も書かずに成功する (guest/vquery.golden の buffer.null)。
    if info != 0 && let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(info), &answer.bytes()).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault), 0);
    }
    Ok(Reply::Return(crate::win::kernel32::vm::BasicInfo::LEN))
}

/// # 契約
/// - 拒む: 権限を変える途中やメモリの操作の失敗なら `End`
/// - 後: 前の権限の受け取り先に書けなければ何も変えずに NOACCESS で FALSE (guest/vprotimg.golden の bad.null_old)。そうでなければ権限を変えて受け取り先に前の権限を書き TRUE。できなければ最後のエラーを付けて FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 権限を変える途中で止まる @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests vprotimg::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, Va)) -> Result<Reply, End>)]
fn virtual_protect(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, size, protect, old): (u32, u32, u32, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    if let Err(fault) = abi::probe(ctx.process(), ctx.env(), old, 4, Access::Write).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault), FALSE);
    }
    match needs::virtual_protect(ctx, addr, size, protect)? {
        Ok(before) => {
            match abi::write_bytes(ctx.process(), ctx.env(), old, &before.to_le_bytes()).or_raise(at)? {
                Ok(()) => Ok(Reply::Return(TRUE)),
                Err(reply) => Ok(reply),
            }
        }
        Err(error) => {
            // 実機は失敗でも受け取り先へ書く: 無効な指定は 0、確定していないページは PAGE_NOACCESS。
            let reported: u32 = match error { WinError::INVALID_ADDRESS => 1, _ => 0 };
            match abi::write_bytes(ctx.process(), ctx.env(), old, &reported.to_le_bytes()).or_raise(at)? {
                Ok(()) => ctx.fail(error, FALSE),
                Err(reply) => Ok(reply),
            }
        }
    }
}
