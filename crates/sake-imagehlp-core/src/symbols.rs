//! dbghelp のシンボルの処理の始めと終わり、options、番地のモジュール。動きは guest/dbgsym.golden。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt};

use crate::cases::ImagehlpCase;

/// 現在のプロセスを表す疑似ハンドル。
const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
/// 始めの options (SYMOPT_UNDNAME)。
const FIRST_OPTIONS: u32 = 2;
/// プログラムの使う番地の終わり。後ろは互換層の DLL の番地。
const USER_LAST: u64 = 0x7FFF_FFFF;

/// SymInitialize で、読み込んだモジュールを取り込んだか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Invaded {
    /// 取り込んだ。
    Loaded,
    /// 取り込んでいない。
    Nothing,
}

/// プロセスの dbghelp の状態。
#[derive(Debug, Save)]
pub struct Sessions {
    options: u32,
    /// SymInitialize したプロセスのハンドル。
    opened: BTreeMap<u32, Invaded>,
}

impl Default for Sessions {
    fn default() -> Self {
        Self { options: FIRST_OPTIONS, opened: BTreeMap::new() }
    }
}

/// 番地を含む、読み込んだモジュールを引く口。
pub trait Images {
    /// 番地 `at` を含む、実行ファイルかゲストの DLL の像の基底。
    fn base_at(&self, at: u32) -> Option<u32>;
}

/// シンボルの関数が借りるもの。
pub struct Symbols<'a, I> {
    /// プロセスの状態。
    pub sessions: &'a mut Sessions,
    /// 読み込んだモジュール。
    pub images: I,
}

/// 扱うプロセスのハンドルか確かめる。
fn own(Handle(process): Handle) -> Result<u32, Halt> {
    if process == CURRENT_PROCESS { Ok(process) } else { Err(Halt::Refused(ImagehlpCase::OtherProcessSymbols.into())) }
}

/// `SymSetOptions(options)`: options を替えて、新しい options を返す。
///
/// # 契約
/// - 後: 次の SymGetOptions は渡した値 @test(the_sessions_follow_a_set_model) @test(sake::guests dbgsym::the_default_host_matches_windows)
///
/// # Errors
///
/// 返さない。
pub fn sym_set_options<I: Images>(state: Symbols<'_, I>, (options,): (Flags,)) -> Result<Answer, Halt> {
    state.sessions.options = options.0;
    Ok(Answer::new(options.0))
}

/// `SymGetOptions()`。
///
/// # 契約
/// - 後: 最後に替えた値か、始めの値 @test(the_sessions_follow_a_set_model)
///
/// # Errors
///
/// 返さない。
pub fn sym_get_options<I: Images>(state: Symbols<'_, I>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.sessions.options))
}

/// `SymInitialize(プロセス, 探す道, 取り込むか)`。探す道はシンボルのファイルを読むときに使う。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル
/// - 後: 初めてなら TRUE で最後のエラーは 0、二度目は FALSE で ERROR_INVALID_PARAMETER @test(the_sessions_follow_a_set_model) @test(sake::guests dbgsym::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn sym_initialize<I: Images>(state: Symbols<'_, I>, (process, _path, invade): (Handle, Va, Flags)) -> Result<Answer, Halt> {
    let process = own(process)?;
    if state.sessions.opened.contains_key(&process) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    state.sessions.opened.insert(process, if invade.0 == 0 { Invaded::Nothing } else { Invaded::Loaded });
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// `SymCleanup(プロセス)`。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル
/// - 後: 始めていれば終えて TRUE、いなければ FALSE で ERROR_INVALID_HANDLE @test(the_sessions_follow_a_set_model)
///
/// # Errors
///
/// 上の拒むもの。
pub fn sym_cleanup<I: Images>(state: Symbols<'_, I>, (process,): (Handle,)) -> Result<Answer, Halt> {
    Ok(match state.sessions.opened.remove(&own(process)?) {
        Some(_) => Answer::fail(WinError::SUCCESS, 1),
        None => Answer::fail(WinError::INVALID_HANDLE, 0),
    })
}

/// `SymGetModuleBase64(プロセス, 番地)`: 番地を含むモジュールの基底。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、互換層の DLL の番地
/// - 後: 始めていなければ 0 で ERROR_INVALID_HANDLE。取り込んだモジュールに無い番地は 0、あれば基底で、最後のエラーは 0
///   @test(the_sessions_follow_a_set_model) @test(sake::guests dbgsym::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn sym_get_module_base<I: Images>(state: Symbols<'_, I>, (process, address): (Handle, LargeInteger)) -> Result<Answer, Halt> {
    let Some(invaded) = state.sessions.opened.get(&own(process)?) else { return Ok(Answer::wide(Some(WinError::INVALID_HANDLE), 0)) };
    let base = match (invaded, u32::try_from(address.0)) {
        // 32 ビットに収まらない番地にはモジュールが無い。
        (Invaded::Nothing, _) | (Invaded::Loaded, Err(_)) => None,
        (Invaded::Loaded, Ok(at)) => {
            let found = state.images.base_at(at);
            if found.is_none() && address.0 > USER_LAST {
                return Err(Halt::Refused(ImagehlpCase::BuiltinImage.into()));
            }
            found
        }
    };
    Ok(Answer::wide(Some(WinError::SUCCESS), base.map(u64::from).absent(Absent::NotFound, 0)))
}
