//! 応えないウィンドウの判定 (user32 の `IsHungAppWindow`)。
//!
//! Windows 実機 (guest/hungwin.golden) で測った規則: ウィンドウのスレッドが、列を最後に読んでから 5 秒を過ぎれば TRUE。列に何かが
//! 残るかも、ウィンドウが見えるかも関わらない。
//! - 列を読むのは GetMessageA と PeekMessageA (空でも、取り除かなくても)、WaitMessage と MsgWaitForMultipleObjects の始まりと終わり。
//!   一度も読んでいなければ、列を作ったときから数える。SendMessageA・PostMessageA・DefWindowProcA は数えない。
//! - 列を待っている間 (GetMessageA・WaitMessage・MsgWaitForMultipleObjects) は、何秒でも FALSE。
//! - デスクトップは FALSE (guest/deskinfo.golden)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。他は最後のエラーを変えない。

#[cfg(kani)]
mod proofs;

use kome::Instant;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::state;
use crate::win::user32::User;

/// 応えないウィンドウの関数。
pub static APIS: [Api; 1] = [api!(User32, "IsHungAppWindow", is_hung_app_window)];

/// 列を読まないスレッドが応えないとされるまでのナノ秒。
const PATIENCE: u64 = 5_000_000_000;
/// 列を待っている間の、最後に読んだ時刻 (どの時刻も、これより後にならない)。
const FOREVER: Instant = Instant::from_nanos(u64::MAX);

/// スレッドが列を最後に読んだ時。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    /// 最後に読んだと分かっている時刻。
    from: Instant,
    /// 境界を出ずに答える PeekMessageA ([`super::peek`]) が、まだ読んでいたかもしれない終わりの時刻 (無ければ `from` と同じ)。
    to: Instant,
}

impl Read {
    /// 時刻 `now` に読んだ (列を作ったときも)。
    ///
    /// # 契約
    /// - 後: 待っておらず、`now` から 5 秒までは応える @kani(user_hung_after_five_seconds)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Instant) -> Read)]
    pub const fn at(now: Instant) -> Read {
        Read { from: now, to: now }
    }

    /// 列を待ち始めた。
    ///
    /// # 契約
    /// - 後: 次に [`Read::at`] で替えるまで応える @kani(user_hung_after_five_seconds)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Read))]
    pub const fn wait(&mut self) {
        *self = Read::at(FOREVER);
    }

    /// 境界を出ずに答える PeekMessageA が、時刻 `now` まで読んでいたかもしれない。
    ///
    /// # 契約
    /// - 後: 最後に読んだのは前に分かっている時刻から `now` までのどこか。待っているなら変えない @kani(user_hung_after_five_seconds)
    /// - 変える: self.to
    ///
    /// 篩型で絞らない: 時刻はどの値でも (大きい方を覚えるだけ)
    #[flux_rs::spec(fn(&mut Read, Instant))]
    pub fn skimmed_until(&mut self, now: Instant) {
        self.to = self.to.max(now);
    }

    /// 時刻 `now` に応えないか。
    ///
    /// # 契約
    /// - 拒む: 最後に読んだ時が 5 秒の前か後か分からなければ `None`
    /// - 後: 待っているか、最後に読んでから 5 秒までなら偽、5 秒を過ぎていれば真 @kani(user_hung_after_five_seconds) @test(sake::guests hungwin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Read, Instant) -> Option<bool>)]
    #[must_use]
    pub fn hung(&self, now: Instant) -> Option<bool> {
        let silent = |since: Instant| now.nanos().saturating_sub(since.nanos()) > PATIENCE;
        let (longest, shortest) = (silent(self.from), silent(self.to));
        (longest == shortest).then_some(longest)
    }
}

/// # 契約
/// - 拒む: 境界を出ずに答える PeekMessageA の後で最後に読んだ時が分からなければ `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: ウィンドウのスレッドが応えないか ([`Read::hung`])。デスクトップは FALSE。最後のエラーは変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests hungwin::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn is_hung_app_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    if hwnd == super::desktop::DESKTOP {
        return Ok(Reply::Return(FALSE));
    }
    let thread = match super::api::window_or_fail(ctx, hwnd, FALSE)? {
        Ok(window) => window.thread,
        Err(reply) => return Ok(reply),
    };
    let queue = ctx.dll().queues.get(&thread).ok_or(state("ウィンドウのスレッドの列が無い"))?;
    let hung = queue.read.hung(ctx.now()).ok_or(unsupported("IsHungAppWindow", User32Case::HungAfterQuietPeeks))?;
    Ok(Reply::Return(u32::from(hung)))
}
