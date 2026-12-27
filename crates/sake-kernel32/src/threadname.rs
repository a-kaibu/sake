//! スレッドの説明 (kernel32 の `SetThreadDescription`・`GetThreadDescription`)。Rust の実行時はスレッドの初めに名前を付ける
//! (rg.exe)。
//!
//! 答えは HRESULT で、NTSTATUS に FACILITY_NT_BIT を足した値 (成功は 0x10000000)。最後のエラーは変えない
//! (guest/threadname.golden)。

use sake_kernel32_core::counts::Cells;
use sake_kernel32_core::counts::Padded;
use sake::win::portable::WordOut;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use crate::priority::{QUERY_ANY, SET_ANY, thread_id};
use sake::win::kernel32::{Kernel32, heap, needs};
use sake::win::state;
use sake::win::word::Word;

/// スレッドの説明の関数。
pub static APIS: [Api; 2] = [api!(Kernel32, "SetThreadDescription", portable set_thread_description), api!(Kernel32, "GetThreadDescription", portable get_thread_description)];

/// HRESULT_FROM_NT の足すビット。
const FACILITY_NT: u32 = 0x1000_0000;
const STATUS_ACCESS_DENIED: u32 = 0xC000_0022;
const STATUS_INVALID_HANDLE: u32 = 0xC000_0008;
const STATUS_NO_MEMORY: u32 = 0xC000_0017;
const STATUS_NAME_TOO_LONG: u32 = 0xC000_0106;
const STATUS_OBJECT_TYPE_MISMATCH: u32 = 0xC000_0024;
/// 呼んだプロセスの疑似ハンドル。
const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
/// 説明の単位の数の上限 (UNICODE_STRING の長さは 16 ビットのバイト数で、終わりの 0 を含めて収める)。
const UNITS_MAX: usize = 0x7FFE;
/// Windows の返すブロックが、短い説明でも持つ文字の単位の数。ブロックは UNICODE_STRING の大きさ、文字、終わりの 0 の分を取り、文字の分はこれより小さくしない
/// (LocalSize に出る。guest/threadname.golden)。
const UNITS_LEAST: usize = 64;

/// 文字が `bytes` バイトの説明を返すブロックの大きさ。
///
/// # 契約
/// - 後: UNICODE_STRING (番地の幅の二つ分) と、文字 (少なくとも [`UNITS_LEAST`] 単位) と、終わりの 0 の分 @test(sake::guests threadname::the_default_host_matches_windows) @test(sake::guests x64threadname::the_default_host_matches_windows)
fn block_size(word: Word, bytes: usize) -> Option<u32> {
    // UNICODE_STRING の大きさに終わりの 0 の 2 バイトを足した分。
    let besides = match word {
        Word::Narrow => 10,
        Word::Wide => 18,
    };
    u32::try_from((Padded { len: bytes, least: Cells { count: UNITS_LEAST, width: 2 }.bytes(), more: besides }).total()?).ok()
}

/// NTSTATUS `status` の HRESULT。
///
/// # 契約
/// - 後: FACILITY_NT_BIT を足した値 @test(sake::guests threadname::the_default_host_matches_windows)
const fn result(status: u32) -> u32 {
    status | FACILITY_NT
}

/// ハンドル `handle` の使えない理由 `error` ([`thread_id`] の拒み方) の HRESULT。
///
/// # 契約
/// - 後: 権利が無ければ STATUS_ACCESS_DENIED、スレッドでない物のハンドル (呼んだプロセスの疑似ハンドルも) なら STATUS_OBJECT_TYPE_MISMATCH、どれも指さなければ STATUS_INVALID_HANDLE の HRESULT @test(sake::guests threadname::the_default_host_matches_windows)
fn refused(ctx: &Ctx<'_, '_, Kernel32>, handle: Handle, error: WinError) -> Reply {
    let status = if error == WinError::ACCESS_DENIED {
        STATUS_ACCESS_DENIED
    } else if handle.0 == CURRENT_PROCESS || ctx.core().handles.get(handle).is_some() {
        STATUS_OBJECT_TYPE_MISMATCH
    } else {
        STATUS_INVALID_HANDLE
    };
    Reply::Return(result(status))
}

/// `SetThreadDescription(ハンドル, 名前)`。NULL の名前は空の説明。
///
/// # 契約
/// - 拒む: スレッドの記録が無いか、kome の失敗なら `End`
/// - 後: 名前を覚えて成功の HRESULT。使えないハンドルと長すぎる名前は失敗の HRESULT、読めない名前はアクセス違反の返事 @test(sake::guests threadname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読めない理由を覚える
fn set_thread_description(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, name): (Handle, Va)) -> Result<Reply, End> {
    let id = match thread_id(ctx, "SetThreadDescription", handle, SET_ANY)? {
        Ok(id) => id,
        Err(error) => return Ok(refused(ctx, handle, error)),
    };
    let units = if name.get() == 0 {
        Vec::new()
    } else {
        // 読めない所のある名前は、終わりを探して読んだ所でアクセス違反になる。
        let at = ctx.at();
        match abi::read_wide(ctx.process(), ctx.env(), name, UNITS_MAX.saturating_add(1)).or_raise(at)? {
            Ok(Some(read)) => read.units().to_vec(),
            Ok(None) => return Ok(Reply::Return(result(STATUS_NAME_TOO_LONG))),
            Err(reply) => return Ok(reply),
        }
    };
    needs::describe_thread(ctx, id, units).ok_or(state("説明を置くスレッドの記録が無い"))?;
    Ok(Reply::Return(result(0)))
}

/// `GetThreadDescription(ハンドル, 指し先の出力先)`。
///
/// # 契約
/// - 拒む: スレッドの記録が無いか、kome の失敗なら `End`
/// - 後: 説明と 0 を初めに入れた LocalAlloc のブロック (大きさは [`block_size`]) を作り、指し先を書いて成功の HRESULT。使えないハンドルと取れないブロックは失敗の HRESULT、書けない出力先はアクセス違反の返事 @test(sake::guests threadname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
fn get_thread_description(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, out): (Handle, WordOut)) -> Result<Reply, End> {
    // 失敗のときも出力先は NULL になる。
    if let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(0))? {
        return Ok(reply);
    }
    let id = match thread_id(ctx, "GetThreadDescription", handle, QUERY_ANY)? {
        Ok(id) => id,
        Err(error) => return Ok(refused(ctx, handle, error)),
    };
    let mut bytes: Vec<u8> = needs::thread_description(ctx, id).ok_or(state("説明を読むスレッドの記録が無い"))?.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let len = block_size(needs::word(ctx), bytes.len()).ok_or(state("説明の長さ"))?;
    bytes.extend([0, 0]);
    let Some(block) = heap::alloc_bytes(ctx, len, false)? else { return Ok(Reply::Return(result(STATUS_NO_MEMORY))) };
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &bytes).or_fault()?.map_err(|_| state("取ったブロックへ書けない"))?;
    if let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(block))? {
        return Ok(reply);
    }
    Ok(Reply::Return(result(0)))
}
