//! スレッドの説明 (kernel32 の `SetThreadDescription`・`GetThreadDescription`)。Rust の実行時はスレッドの初めに名前を付ける
//! (rg.exe)。
//!
//! 答えは HRESULT で、NTSTATUS に FACILITY_NT_BIT を足した値 (成功は 0x10000000)。最後のエラーは変えない
//! (guest/threadname.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::alloc::Blocks;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{Roster, lost, refused};
use crate::counts::{Cells, Padded};
use crate::thread::access::{Asking, CURRENT_PROCESS, QUERY_ANY, SET_ANY, thread_id};

/// HRESULT_FROM_NT の足すビット。
const FACILITY_NT: u32 = 0x1000_0000;
const STATUS_ACCESS_DENIED: u32 = 0xC000_0022;
const STATUS_INVALID_HANDLE: u32 = 0xC000_0008;
const STATUS_NO_MEMORY: u32 = 0xC000_0017;
const STATUS_NAME_TOO_LONG: u32 = 0xC000_0106;
const STATUS_OBJECT_TYPE_MISMATCH: u32 = 0xC000_0024;
/// 説明の単位の数の上限 (UNICODE_STRING の長さは 16 ビットのバイト数で、終わりの 0 を含めて収める)。
const UNITS_MAX: usize = 0x7FFE;
/// Windows の返すブロックが、短い説明でも持つ文字の単位の数。ブロックは UNICODE_STRING の大きさ、文字、終わりの 0 の分を取り、文字の分はこれより小さくしない
/// (LocalSize に出る。guest/threadname.golden)。
const UNITS_LEAST: usize = 64;

/// 説明の関数の触る所。
pub trait Describing: Roster {
    /// 呼んだプロセスのメモリとヒープ。
    fn heap(&mut self) -> &mut dyn Blocks;
}

/// 呼んだプロセスのメモリ。
fn guest(state: &mut dyn Describing) -> Guest<'_> {
    let heap = state.heap();
    let process = heap.process();
    Guest::new(heap, process)
}

/// 文字が `bytes` バイトの説明を返すブロックの大きさ: UNICODE_STRING (番地の幅の二つ分) と、文字 (少なくとも
/// [`UNITS_LEAST`] 単位) と、終わりの 0 の分。
fn block_size(word: Word, bytes: usize) -> Option<u32> {
    // UNICODE_STRING の大きさに終わりの 0 の 2 バイトを足した分。
    let besides = match word {
        Word::Narrow => 10,
        Word::Wide => 18,
    };
    u32::try_from((Padded { len: bytes, least: Cells { count: UNITS_LEAST, width: 2 }.bytes(), more: besides }).total()?).ok()
}

/// NTSTATUS `status` の HRESULT。
const fn result(status: u32) -> Answer {
    Answer::new(status | FACILITY_NT)
}

/// ハンドル `handle` が `right` のどれかの権利で指すスレッドの番号。指さなければ、権利が無ければ STATUS_ACCESS_DENIED、
/// スレッドでない物のハンドル (呼んだプロセスの疑似ハンドルも) なら STATUS_OBJECT_TYPE_MISMATCH、どれも指さなければ
/// STATUS_INVALID_HANDLE。
fn named(state: &dyn Describing, handle: Handle, right: u32) -> Result<Result<u32, u32>, Halt> {
    let object = state.object(handle);
    let id = thread_id(handle, object, Asking { caller: state.caller()?, right }).map_err(refused)?;
    Ok(id.map_err(|error| {
        if error == WinError::ACCESS_DENIED {
            STATUS_ACCESS_DENIED
        } else if handle == CURRENT_PROCESS || object.is_some() {
            STATUS_OBJECT_TYPE_MISMATCH
        } else {
            STATUS_INVALID_HANDLE
        }
    }))
}

/// `SetThreadDescription(ハンドル, 名前)`。NULL の名前は空の説明。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは扱わない使い方、スレッドの記録が無ければ内部の障害
/// - 後: 名前を覚えて成功の HRESULT。使えないハンドルと長すぎる名前は失敗の HRESULT、読めない名前は access violation @test(a_description_is_read_back) @test(sake::guests threadname::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_thread_description(state: &mut dyn Describing, (handle, name): (Handle, Va)) -> Result<Answer, Halt> {
    let id = match named(state, handle, SET_ANY)? {
        Ok(id) => id,
        Err(status) => return Ok(result(status)),
    };
    let units = if name.get() == 0 {
        Vec::new()
    } else {
        // 読めない所のある名前は、終わりを探して読んだ所でアクセス違反になる。
        match guest(state).wide_string(name, UNITS_MAX.saturating_add(1))? {
            Some(units) => units,
            None => return Ok(result(STATUS_NAME_TOO_LONG)),
        }
    };
    state.records().describe(id, units).ok_or(lost("説明を置くスレッドの記録が無い"))?;
    Ok(result(0))
}

/// `GetThreadDescription(ハンドル, 指し先の出力先)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは扱わない使い方、スレッドの記録が無いかヒープの覚えの失敗なら内部の障害
/// - 後: 説明と 0 を初めに入れた LocalAlloc のブロック (大きさは [`block_size`]) を作り、指し先を書いて成功の HRESULT。使えないハンドルと取れないブロックは失敗の HRESULT で指し先は NULL、書けない出力先は access violation @test(a_description_is_read_back) @test(sake::guests threadname::the_default_host_matches_windows) @test(sake::guests x64threadname::the_default_host_matches_windows)
/// - 失敗: 変えうる 状態 — ブロックを取った後で止まる
///
/// # Errors
/// 上の拒むもの。
pub fn get_thread_description(state: &mut dyn Describing, (handle, out): (Handle, WordOut)) -> Result<Answer, Halt> {
    // 失敗のときも出力先は NULL になる。
    guest(state).write(out.at(), &out.encoded(0))?;
    let id = match named(state, handle, QUERY_ANY)? {
        Ok(id) => id,
        Err(status) => return Ok(result(status)),
    };
    let mut bytes: Vec<u8> = state.records().description(id).ok_or(lost("説明を読むスレッドの記録が無い"))?.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let len = block_size(out.width(), bytes.len()).ok_or(lost("説明の長さ"))?;
    bytes.extend([0, 0]);
    let Some(block) = state.heap().take(len, false)? else { return Ok(result(STATUS_NO_MEMORY)) };
    guest(state).write(Va::new(block), &bytes)?;
    guest(state).write(out.at(), &out.encoded(block))?;
    Ok(result(0))
}
