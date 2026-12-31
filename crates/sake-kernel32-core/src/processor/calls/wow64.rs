//! WOW64 の問い合わせ (`IsWow64Process`・`IsWow64Process2`)。

use sake_winapi::guest::{OrFault, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::{Processors, refused};
use crate::cases::Kernel32Case;
use crate::handles::{Handle, Object};

/// 現在のプロセスの疑似ハンドル。
const CURRENT_PROCESS: Handle = Handle(0xFFFF_FFFF);
/// PROCESS_QUERY_LIMITED_INFORMATION (Windows 実機 guest/wow64.golden で開いたハンドルの権利)。
const QUERY_LIMITED_INFORMATION: u32 = 0x1000;
/// IMAGE_FILE_MACHINE_I386。
const MACHINE_I386: u16 = 0x014C;
/// IMAGE_FILE_MACHINE_UNKNOWN (WOW64 でないプロセス)。
const MACHINE_UNKNOWN: u16 = 0;
/// IMAGE_FILE_MACHINE_AMD64。
const MACHINE_AMD64: u16 = 0x8664;

/// IsWow64Process が問われたプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// 自分のプロセス (疑似ハンドルか、PROCESS_QUERY_LIMITED_INFORMATION で開いたハンドル)。
    Own,
    /// NULL のハンドル。
    Null,
}

impl Target {
    /// IsWow64Process が `*wow64` に書く値。
    ///
    /// # 契約
    /// - 後: 自分のプロセスは 1 (64 ビットの Windows の 32 ビットのプロセス)、NULL のハンドルは 0 (guest/wow64.golden の pseudo・opened・null) @test(sake::guests wow64::the_default_host_matches_windows) @kani(processor_wow64_answer)
    pub(super) const fn wow64(self) -> u32 {
        match self {
            Self::Own => TRUE,
            Self::Null => FALSE,
        }
    }
}

/// ハンドル `handle` の問われたプロセス。
///
/// # 契約
/// - 拒む: PROCESS_QUERY_LIMITED_INFORMATION の無い自分のプロセスのハンドル、子のプロセスのハンドル、プロセスでないハンドル・無いハンドル (測っていない)
/// - 後: 疑似ハンドルと権利のあるハンドルは自分、NULL は NULL @test(only_our_process_and_null_are_answered) @test(sake::guests wow64::the_default_host_matches_windows)
fn target(state: &Processors<'_>, handle: Handle) -> Result<Target, Halt> {
    if handle == CURRENT_PROCESS {
        return Ok(Target::Own);
    }
    if handle.0 == 0 {
        return Ok(Target::Null);
    }
    match state.handles.get(handle) {
        Some(Object::Process(access)) if access & QUERY_LIMITED_INFORMATION != 0 => Ok(Target::Own),
        Some(Object::Process(_)) => Err(refused(Kernel32Case::WithoutQueryLimitedInformation)),
        Some(Object::ChildProcess(_)) => Err(refused(Kernel32Case::ChildProcessWow64)),
        Some(
            Object::Null
            | Object::Pipe(_)
            | Object::ConsoleOutput(_)
            | Object::File(_)
            | Object::Event(_)
            | Object::Thread(_)
            | Object::Mutex(_)
            | Object::Semaphore(_)
            | Object::Timer(_)
            | Object::Change(_)
            | Object::Port(_) | Object::Shared(_)
            | Object::ChildThread(_)
            | Object::Token(..)
            | Object::Socket(_)
            | Object::Section(..)
            | Object::Snapshot(_)
            | Object::Directory(_)
            | Object::Key(..)
            | Object::Desktop
            | Object::Station,
        )
        | None => Err(refused(Kernel32Case::Wow64NotProcess)),
    }
}

/// 出力先に書けなければ扱わないとして止める (測っていない)。
pub(super) fn put(state: &mut Processors<'_>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    state.guest.write(out, bytes).or_fault()?.map_err(|_| refused(Kernel32Case::UnwritableOut))
}

/// `IsWow64Process(プロセスのハンドル, 答えの出力先)`。
///
/// # Errors
///
/// `target` の拒むハンドルと書けない出力先は扱わない。
///
/// # 契約
/// - 後: 自分のプロセスと NULL のハンドルなら答えを書いて TRUE で、最後のエラーを変えない (guest/wow64.golden) @test(only_our_process_and_null_are_answered) @test(sake::guests wow64::the_default_host_matches_windows)
pub fn is_wow64_process(mut state: Processors<'_>, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    let answer = target(&state, handle)?.wow64();
    put(&mut state, out, &answer.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `IsWow64Process2(プロセスのハンドル, プロセスの機械の出力先, OS の機械の出力先 (NULL 可))`。
///
/// # Errors
///
/// x64 のプログラムからの呼び出し (測っていない)、`target` の拒むハンドル、書けない出力先は扱わない。
///
/// # 契約
/// - 後: 自分のプロセスは i386、NULL のハンドルは 0 を書き、OS の出力先があれば AMD64 を書いて TRUE。最後のエラーは変えない (guest/numaspin.golden の wow2) @test(only_our_process_and_null_are_answered) @test(sake::guests numaspin::the_default_host_matches_windows)
pub fn is_wow64_process2(mut state: Processors<'_>, (handle, machine, native): (Handle, Va, Va)) -> Result<Answer, Halt> {
    if state.word == Word::Wide {
        return Err(refused(Kernel32Case::WideWow64Machine));
    }
    let own = match target(&state, handle)? {
        Target::Own => MACHINE_I386,
        Target::Null => MACHINE_UNKNOWN,
    };
    put(&mut state, machine, &own.to_le_bytes())?;
    if native.get() != 0 {
        put(&mut state, native, &MACHINE_AMD64.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}
