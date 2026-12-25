//! 頼まれて起こした子のことを、ShellExecuteExA の SHELLEXECUTEINFOA に答える (guest/runas.golden)。

use kome::ProcessId;

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::cases::Kernel32Case;
use crate::win::env::Env;

/// hInstApp の欄の位置。
const INSTANCE_AT: u32 = 32;
/// hProcess の欄の位置。
const PROCESS_AT: u32 = 56;
/// 起こせたときの hInstApp (guest/runas.golden の plain.instance)。
const STARTED_INSTANCE: u32 = 0x2A;
/// 無いファイルの hInstApp (SE_ERR_FNF、guest/runas.golden の missing.instance)。
const MISSING_INSTANCE: u32 = 2;

/// 起こすのを頼んだ結果として SHELLEXECUTEINFOA に書く答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 起こした (hInstApp 0x2A、hProcess はこのハンドル)。
    Started(u32),
    /// ファイルが無い (hInstApp 2、hProcess NULL)。
    Missing,
}

/// 答え `answer` の hInstApp と hProcess の値。
///
/// # 契約
/// - 後: [`Answer::Started`] は 0x2A とそのハンドル、[`Answer::Missing`] は 2 と 0 @kani(shell_execute_answer)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[must_use]
pub const fn answer_fields(answer: Answer) -> (u32, u32) {
    match answer {
        Answer::Started(handle) => (STARTED_INSTANCE, handle),
        Answer::Missing => (MISSING_INSTANCE, 0),
    }
}

/// SHELLEXECUTEINFOA `info` に答え `answer` の hInstApp と hProcess を書く。
///
/// # 契約
/// - 拒む: 書けなければ (呼び出しのときは読めた) `ShellExecuteExA` の `Unsupported`。kome の失敗は `End`
/// - 後: [`answer_fields`] の二つを hInstApp (32) と hProcess (56) へ書く (guest/runas.golden の *.instance・*.process) @test(sake::guests runas::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, Answer) -> Result<(), End>)]
pub fn write_answer(process: ProcessId, env: &mut Env<'_>, info: Va, answer: Answer) -> Result<(), End> {
    const API: &str = "ShellExecuteExA";
    let (instance, handle) = answer_fields(answer);
    abi::write_bytes(process, env, info.wrapping_add(INSTANCE_AT), &instance.to_le_bytes()).or_unsupported(API, Kernel32Case::UnwritableExecuteInfo)?;
    abi::write_bytes(process, env, info.wrapping_add(PROCESS_AT), &handle.to_le_bytes()).or_unsupported(API, Kernel32Case::UnwritableExecuteInfo)
}
