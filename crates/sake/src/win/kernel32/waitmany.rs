//! 複数の対象の待ち (kernel32 の WaitForMultipleObjects・WaitForMultipleObjectsEx)。
//!
//! Windows 実機 (guest/waitmany.golden) で測った規則:
//! - 数は 1 から 64。0 と 65 は、待ち方に依らず ERROR_INVALID_PARAMETER で WAIT_FAILED (count.*)。
//! - ハンドルは前から順に確かめ、最初の待てないハンドルの誤りで WAIT_FAILED (シグナルの対象が前にあっても、closed.any・null.any)。
//! - 「どれか」は、シグナルの最も前の対象の位置を返し、その対象だけを取る (any.both)。同じ対象は二度あってもよい (twice.any)。
//! - 「全て」は、全てが同時にシグナルのときだけ全てを取る。揃わなければどれも取らない (all.one.0)。同じ対象が二度あれば
//!   ERROR_INVALID_PARAMETER (twice.all)。
//! - mutex は自分が持っていればシグナルで、取るたびに持った数が増える。捨てられた mutex を取れば、「どれか」は
//!   WAIT_ABANDONED + 位置 (abandoned.any)、「全て」は WAIT_ABANDONED (abandoned.all)。
//! - 済んだ待ちと期限切れは最後のエラーを変えない。

use sake_kernel32_core::wait::many;
use kome::{ObjectId, ThreadId};

use crate::end::End;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::mutex::MutexKey;

/// 待ちの中身 (待たせたスレッドの続きは [`Kernel32::many_waits`] に置く)。
pub type ManyWait = many::Wait<ObjectId, MutexKey>;

/// 待ちの続きを忘れ、mutex を待つスレッドの数から除く (待ちが解けたか、待ったまま終わった)。
///
/// # 契約
/// - 拒む: 待つスレッドの数が 0 なら `state` の失敗
/// - 後: `thread` の続きを返して表から消え、その mutex を待つ数が一つずつ減る。続きが無ければ `None` @test(sake::guests waitmany::the_default_host_matches_windows)
pub fn forget(kernel32: &mut Kernel32, thread: ThreadId) -> Result<Option<ManyWait>, End> {
    let Some(wait) = kernel32.many_waits.remove(&thread) else { return Ok(None) };
    for target in &wait.targets {
        if let Some(key) = target.mutex {
            kernel32.mutexes.left_waiting(key).map_err(crate::win::state)?;
        }
    }
    Ok(Some(wait))
}
