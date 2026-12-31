//! 頼まれて起こした子のことを、ShellExecuteEx の SHELLEXECUTEINFO に答える (guest/runas.golden・guest/x64runas.golden)。

use kome::ProcessId;

use crate::end::End;
use crate::win::abi::{self, Guest};
use crate::win::cases::Kernel32Case;
use crate::win::env::Env;
use crate::win::word::Word;
use sake_winapi::portable::ShellExecuteAt;

/// 起こせたときの hInstApp (guest/runas.golden の plain.instance)。
pub const STARTED_INSTANCE: u32 = 0x2A;
/// 無いファイルの hInstApp (SE_ERR_FNF、guest/runas.golden の missing.instance)。
pub const MISSING_INSTANCE: u32 = 2;
/// cbSize の違う構造体の hInstApp (SE_ERR_ACCESSDENIED、guest/shellmask.golden)。
pub const DENIED_INSTANCE: u32 = 5;
/// 登録の無い動詞の hInstApp (SE_ERR_NOASSOC、guest/shellmask.golden)。
pub const UNASSOCIATED_INSTANCE: u32 = 31;

/// 起こすのを頼んだ結果として SHELLEXECUTEINFOA に書く答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 起こした (hInstApp 0x2A、hProcess はこのハンドル)。
    Started(u32),
    /// ファイルが無い (hInstApp 2、hProcess NULL)。
    Missing,
    /// 動詞の登録が無い (hInstApp 31、hProcess NULL)。
    Unassociated,
    /// cbSize が違う (hInstApp 5、hProcess は書かない)。
    Denied,
}

/// 答え `answer` の hInstApp と、書くなら hProcess の値。
///
/// # 契約
/// - 後: [`Answer::Started`] は 0x2A とそのハンドル、[`Answer::Missing`] は 2 と 0、[`Answer::Unassociated`] は 31 と 0、[`Answer::Denied`] は 5 だけ @kani(shell_execute_answer)
#[must_use]
pub const fn answer_fields(answer: Answer) -> (u32, Option<u32>) {
    match answer {
        Answer::Started(handle) => (STARTED_INSTANCE, Some(handle)),
        Answer::Missing => (MISSING_INSTANCE, Some(0)),
        Answer::Unassociated => (UNASSOCIATED_INSTANCE, Some(0)),
        Answer::Denied => (DENIED_INSTANCE, None),
    }
}

/// SHELLEXECUTEINFO `info` に答え `answer` の hInstApp と hProcess を書く。どちらも番地の幅の欄。
///
/// # 契約
/// - 拒む: 書けなければ (呼び出しのときは読めた) `ShellExecuteExA` の `Unsupported`。kome の失敗は `End`
/// - 後: [`answer_fields`] を hInstApp (32、x64 は 56) と hProcess (56、x64 は 104) へ書く (guest/runas.golden の *.instance・*.process) @test(sake::guests runas::the_default_host_matches_windows)
#[flux_rs::spec(fn(ProcessId, &mut Env, ShellExecuteAt, Answer) -> Result<(), End>)]
pub fn write_answer(process: ProcessId, env: &mut Env<'_>, info: ShellExecuteAt, answer: Answer) -> Result<(), End> {
    const API: &str = "ShellExecuteExA";
    let (instance, handle) = answer_fields(answer);
    let (instance_at, process_at) = match info.width() {
        Word::Narrow => (info.at().wrapping_add(32), info.at().wrapping_add(56)),
        Word::Wide => (info.at().wrapping_add(56), info.at().wrapping_add(104)),
    };
    for (at, value) in core::iter::once((instance_at, instance)).chain(handle.map(|handle| (process_at, handle))) {
        let bytes = match info.width() {
            Word::Narrow => value.to_le_bytes().to_vec(),
            Word::Wide => u64::from(value).to_le_bytes().to_vec(),
        };
        abi::write_bytes(process, env, at, &bytes).or_unsupported(API, Kernel32Case::UnwritableExecuteInfo)?;
    }
    Ok(())
}
