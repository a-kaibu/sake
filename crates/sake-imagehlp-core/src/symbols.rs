//! dbghelp のシンボルの処理の始めと終わり、options、番地のモジュール。動きは guest/dbgsym.golden。

#[cfg(test)]
pub(crate) mod tests;

use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::cases::ImagehlpCase;

/// 現在のプロセスを表す疑似ハンドル。
const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
/// 始めの options (SYMOPT_UNDNAME)。
const FIRST_OPTIONS: u32 = 2;
/// プログラムの使う番地の終わり。後ろは互換層の DLL の番地。
const USER_LAST: u64 = 0x7FFF_FFFF;
/// 探す道の長さの上限。
const PATH_LIMIT: usize = 4096;

/// SymInitialize で、読み込んだモジュールを取り込んだか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Invaded {
    /// 取り込んだ。
    Loaded,
    /// 取り込んでいない。
    Nothing,
}

/// SymInitialize した一つのプロセス。
#[derive(Debug, Save)]
struct Session {
    invaded: Invaded,
    /// 渡されたシンボルを探す道 (`;` 区切り)。
    search: Vec<u8>,
}

/// プロセスの dbghelp の状態。
#[derive(Debug, Save)]
pub struct Sessions {
    options: u32,
    /// SymInitialize したプロセスのハンドル。
    opened: BTreeMap<u32, Session>,
    /// SymFunctionTableAccess64 が返すレコードの置き場。
    pub(crate) record: Option<u32>,
}

impl Default for Sessions {
    fn default() -> Self {
        Self { options: FIRST_OPTIONS, opened: BTreeMap::new(), record: None }
    }
}

impl Sessions {
    /// SymInitialize したプロセスがあるか。
    pub(crate) const fn opened_any(&self) -> bool {
        !self.opened.is_empty()
    }

    /// SYMOPT_UNDNAME が立っているか。
    pub(crate) const fn undecorates(&self) -> bool {
        self.options & 2 != 0
    }
}

/// シンボルの関数が借りるもの。
pub trait Debugging {
    /// プロセスの状態。
    fn sessions(&mut self) -> &mut Sessions;
    /// 番地 `at` を含む、実行ファイルかゲストの DLL の像の基底。
    fn base_at(&mut self, at: u32) -> Option<u32>;
    /// 呼んだプロセスのメモリとヒープ。
    fn memory(&mut self) -> &mut dyn Blocks;
    /// プログラムの番地の幅。
    fn word(&mut self) -> Word;
    /// 像 `base` のシンボルのファイル `pdb` が、探す道 `search` のどこかにあるか。
    ///
    /// # Errors
    ///
    /// 扱わない形の名前。
    fn symbol_file(&mut self, base: u32, pdb: &[u8], search: &[u8]) -> Result<bool, Halt>;
}

/// `state` の呼んだプロセスのメモリ。
pub(crate) fn guest(state: &mut impl Debugging) -> Guest<'_> {
    let memory = state.memory();
    let process = memory.process();
    Guest::new(memory, process)
}

/// 扱うプロセスのハンドルか確かめる。
fn own(Handle(process): Handle) -> Result<u32, Halt> {
    if process == CURRENT_PROCESS { Ok(process) } else { Err(Halt::Refused(ImagehlpCase::OtherProcessSymbols.into())) }
}

/// 番地を引いた結果。
pub(crate) enum Located {
    /// SymInitialize していない。
    Unopened,
    /// 取り込んだモジュールに無い。
    Nowhere,
    /// 番地と、それを含む像の基底と、探す道。
    Module { at: u32, base: u32, search: Vec<u8> },
}

/// プロセス `process` の取り込んだモジュールで番地 `address` を引く。
///
/// # Errors
///
/// 他のプロセス、互換層の DLL の番地。
pub(crate) fn locate(state: &mut impl Debugging, process: Handle, address: LargeInteger) -> Result<Located, Halt> {
    let process = own(process)?;
    let Some(session) = state.sessions().opened.get(&process) else { return Ok(Located::Unopened) };
    // 32 ビットに収まらない番地にはモジュールが無い。
    let (Invaded::Loaded, Ok(at)) = (session.invaded, u32::try_from(address.0)) else { return Ok(Located::Nowhere) };
    let search = session.search.clone();
    match state.base_at(at) {
        Some(base) => Ok(Located::Module { at, base, search }),
        None if address.0 > USER_LAST => Err(Halt::Refused(ImagehlpCase::BuiltinImage.into())),
        None => Ok(Located::Nowhere),
    }
}

/// `SymSetOptions(options)`: options を替えて、新しい options を返す。
///
/// # 契約
/// - 後: 次の SymGetOptions は渡した値 @test(the_sessions_follow_a_set_model) @test(sake::guests dbgsym::the_default_host_matches_windows)
///
/// # Errors
///
/// 返さない。
pub fn sym_set_options<D: Debugging>(mut state: D, (options,): (Flags,)) -> Result<Answer, Halt> {
    state.sessions().options = options.0;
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
pub fn sym_get_options<D: Debugging>(mut state: D, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.sessions().options))
}

/// `SymInitialize(プロセス, 探す道, 取り込むか)`。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、4096 バイト以上の道
/// - 後: 初めてなら TRUE で最後のエラーは 0、二度目は FALSE で ERROR_INVALID_PARAMETER @test(the_sessions_follow_a_set_model) @test(sake::guests dbgsym::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読めない道。
pub fn sym_initialize<D: Debugging>(mut state: D, (process, path, invade): (Handle, Va, Flags)) -> Result<Answer, Halt> {
    let process = own(process)?;
    if state.sessions().opened.contains_key(&process) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let search = match path.get() {
        0 => Vec::new(),
        _ => guest(&mut state).c_string(path, PATH_LIMIT)?.ok_or(Halt::Refused(ImagehlpCase::LongSearchPath.into()))?,
    };
    let invaded = if invade.0 == 0 { Invaded::Nothing } else { Invaded::Loaded };
    state.sessions().opened.insert(process, Session { invaded, search });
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
pub fn sym_cleanup<D: Debugging>(mut state: D, (process,): (Handle,)) -> Result<Answer, Halt> {
    let process = own(process)?;
    Ok(match state.sessions().opened.remove(&process) {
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
pub fn sym_get_module_base<D: Debugging>(mut state: D, (process, address): (Handle, LargeInteger)) -> Result<Answer, Halt> {
    let base = match locate(&mut state, process, address)? {
        Located::Unopened => return Ok(Answer::wide(Some(WinError::INVALID_HANDLE), 0)),
        Located::Nowhere => None,
        Located::Module { base, .. } => Some(base),
    };
    Ok(Answer::wide(Some(WinError::SUCCESS), base.map(u64::from).absent(Absent::NotFound, 0)))
}
