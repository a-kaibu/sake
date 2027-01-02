//! スレッドの置き場の待ち (`SetThreadpoolWait`) に置けるハンドルの判定。置き場の残りは sake の kernelbase.dll (guest/crt/threadpool.c) がゲストの中で持つ。

use sake_winapi::args::Handle;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::wait::handles::{Lookup, Unwaitable, Waitable};

/// スレッドの置き場の待ちが断るときの例外に入る、無いハンドルの状態 (STATUS_INVALID_HANDLE)。
const STATUS_INVALID_HANDLE: u32 = 0xC000_0008;

/// 写像と、待つ権利の無いスレッドのハンドルの状態 (STATUS_ACCESS_DENIED)。
const STATUS_ACCESS_DENIED: u32 = 0xC000_0022;

/// ミューテックスのハンドルの状態 (guest/tptimer.golden の wait.mutex)。
const STATUS_MUTANT_REFUSED: u32 = 0xC000_00F1;

/// 待てる中身 `target` を、スレッドの置き場の待ちに置けない状態 (0 なら置ける)。扱わない中身は `Err`。
pub(super) const fn refusal(target: Waitable) -> Result<u32, Kernel32Case> {
    match target {
        Waitable::Object(_) => Ok(0),
        Waitable::Mutex(_) => Ok(STATUS_MUTANT_REFUSED),
        Waitable::Ourselves => Err(Kernel32Case::WaitProcess),
        Waitable::Failed(Unwaitable::Missing) => Ok(STATUS_INVALID_HANDLE),
        Waitable::Failed(Unwaitable::Section | Unwaitable::Forbidden) => Ok(STATUS_ACCESS_DENIED),
        Waitable::Refused(case) => Err(case),
    }
}

/// `WaitRefusal(handle)`: kernelbase.dll の SetThreadpoolWait だけが呼ぶ、`handle` を待ちに置けない状態。
///
/// # 契約
/// - 拒む: 疑似ハンドルと、[`Lookup::opened`] が扱わない使い方とするハンドル
/// - 後: 合図は 0、mutex は 0xC00000F1、無いハンドルは STATUS_INVALID_HANDLE、写像と、待つ権利の無いスレッドのハンドルは STATUS_ACCESS_DENIED。最後のエラーは変えない @test(a_pool_wait_tells_every_handle_apart) @test(sake::guests tptimer::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方か、ハンドルの指すスレッドの記録が無い内部の障害。
pub fn wait_refusal(lookup: Lookup<'_>, (handle,): (Handle,)) -> Result<Answer, Halt> {
    crate::wait::signals::real(handle)?;
    refusal(lookup.opened(handle)?).map(Answer::new).map_err(|case| Halt::Refused(case.into()))
}
