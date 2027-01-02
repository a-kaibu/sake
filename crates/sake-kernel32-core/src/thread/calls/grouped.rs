//! スレッドのプロセッサ グループごとの割り当て (kernel32 の `GetThreadGroupAffinity`)。

#[cfg(test)]
mod tests;

use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Roster, lost, refused};
use crate::thread::access::{Asking, QUERY_ANY, thread_id};
use crate::word::{FALSE, TRUE};

/// グループの割り当てを書くスレッドの一覧。
pub trait Grouped: Roster {
    /// 呼んだプロセスの記憶。
    fn guest(&mut self) -> Guest<'_>;
}

/// `GetThreadGroupAffinity(スレッド, GROUP_AFFINITY の置き場)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは扱わない使い方。置き場に書けなければ例外
/// - 後: 使えるハンドルなら、そのスレッドの割り当て、グループ 0、予約の 0 を書いて TRUE で、最後のエラーを変えない。他はそのエラーで FALSE @test(the_group_is_the_first) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_thread_group_affinity(state: &mut dyn Grouped, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    let asking = Asking { caller: state.caller()?, right: QUERY_ANY };
    let id = match thread_id(handle, state.object(handle), asking).map_err(refused)? {
        Ok(id) => id,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let mask = state.records().placement(id).ok_or(lost("スレッドのハンドルに記録が無い"))?.mask();
    let [a, b, c, d] = mask.value().to_le_bytes();
    state.guest().write(out, &[a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0])?;
    Ok(Answer::new(TRUE))
}
