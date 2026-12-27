//! 仮想メモリ (kernel32 の VirtualAlloc・VirtualFree・VirtualQuery・VirtualProtect) と命令のキャッシュ (FlushInstructionCache)。


use sake::win::portable::ByteSize;
use sake::win::args::{DataLength, Number, Protection};
use sake::win::error::{Side, WinError};
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::Reply;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::needs;
use sake_cpu::exec::Access;

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "VirtualAlloc", portable virtual_alloc),
    api!(Kernel32, "VirtualFree", portable virtual_free),
    api!(Kernel32, "VirtualQuery", virtual_query),
    api!(Kernel32, "VirtualProtect", portable virtual_protect),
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength)) -> Result<Reply, End>)]
const fn flush_instruction_cache(_: &mut Ctx<'_, '_, Kernel32>, (process, base, size): (Handle, Va, DataLength)) -> Result<Reply, End> {
    Ok(Reply::Return(flush_answer(process.0, base.get(), size.0)))
}

/// FlushInstructionCache の答え。
///
/// # 契約
/// - 後: どの引数でも TRUE @test(sake::guests flushic::the_default_host_matches_windows) @kani(flush_instruction_cache_true)
///
/// 篩型で絞らない: 引数はゲストの値で、u32 の全ての値をとる
const fn flush_answer(_process: u32, _base: u32, _size: u32) -> u32 {
    TRUE
}

/// 確保か予約した場所。できなければ最後のエラーを付けて 0。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, ByteSize, Number, Protection)) -> Result<Reply, End>)]
pub(crate) fn virtual_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, size, kind, protect): (Va, ByteSize, Number, Protection)) -> Result<Reply, End> {
    match needs::virtual_alloc(ctx, addr, DataLength(size.0), kind, protect)? {
        Ok(base) => Ok(Reply::Return(base)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// 解放して TRUE。できなければ最後のエラーを付けて FALSE。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, ByteSize, Number)) -> Result<Reply, End>)]
pub(crate) fn virtual_free(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, size, kind): (Va, ByteSize, Number)) -> Result<Reply, End> {
    match needs::virtual_free(ctx, addr, DataLength(size.0), kind)? {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
pub(crate) fn virtual_query(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, info, length): (Va, Va, DataLength)) -> Result<Reply, End> {
    if length.0 < sake::win::kernel32::vm::BasicInfo::LEN {
        return ctx.fail(WinError::BAD_LENGTH, 0);
    }
    let answer = match needs::virtual_query(ctx, addr.get())? {
        Ok(answer) => answer,
        Err(error) => return ctx.fail(error, 0),
    };
    // NULL の受け取り先は、何も書かずに成功する (guest/vquery.golden の buffer.null)。
    if info.get() != 0 && let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), info, &answer.bytes()).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault, Side::Out), 0);
    }
    Ok(Reply::Return(sake::win::kernel32::vm::BasicInfo::LEN))
}

/// # 契約
/// - 拒む: 権限を変える途中やメモリの操作の失敗なら `End`
/// - 後: 前の権限の受け取り先に書けなければ何も変えずに NOACCESS で FALSE (guest/vprotimg.golden の bad.null_old)。そうでなければ権限を変えて受け取り先に前の権限を書き TRUE。できなければ最後のエラーを付けて FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 権限を変える途中で止まる @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests vprotimg::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, ByteSize, Protection, Va)) -> Result<Reply, End>)]
pub(crate) fn virtual_protect(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, size, protect, old): (Va, ByteSize, Protection, Va)) -> Result<Reply, End> {
    if let Err(fault) = abi::probe(ctx.process(), ctx.env(), old, 4, Access::Write).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE);
    }
    match needs::virtual_protect(ctx, addr, DataLength(size.0), protect)? {
        Ok(before) => {
            match ctx.write_or_raise(old, &before.to_le_bytes())? {
                Ok(()) => Ok(Reply::Return(TRUE)),
                Err(reply) => Ok(reply),
            }
        }
        Err((error, reported)) => {
            // 実機は失敗でも受け取り先へ書く (書く値は vm が決める)。
            match ctx.write_or_raise(old, &reported.to_le_bytes())? {
                Ok(()) => ctx.fail(error, FALSE),
                Err(reply) => Ok(reply),
            }
        }
    }
}
