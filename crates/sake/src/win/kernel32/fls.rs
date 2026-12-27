//! ファイバーごとの記憶域 (kernel32 の `FlsAlloc`・`FlsGetValue`・`FlsSetValue`・`FlsFree`)。Visual C++ 2005
//! 以降の C の実行時は起動で後始末の関数つきの番号を取り、スレッドごとの欄を置く。
//!
//! Windows 実機で測った決まり (guest/fls.golden・guest/flsorder.golden):
//! - 番号は 1 から 4079 まで (4079 個)。新しい番号は、使っている番号の最も大きいものの次 (使っていなければ 1)。
//!   放した小さい番号は、それより大きい番号を使っている間は渡さない。尽きれば FLS_OUT_OF_INDEXES と
//!   ERROR_NOT_ENOUGH_MEMORY。番号を取っても、スレッドに残った前の値は消さない。
//! - スレッドの欄は、そのスレッドが初めて `FlsSetValue` したときに作る。欄の無いスレッドの `FlsGetValue` は
//!   0 と ERROR_INVALID_PARAMETER。欄があれば、番号を使っているかに関わらず値を返して最後のエラーを 0 にする。
//! - `FlsSetValue` は番号を使っているかを確かめずに置く。範囲の外は ERROR_INVALID_PARAMETER。
//! - `FlsFree` は使っていない番号なら ERROR_INVALID_PARAMETER で FALSE。使っていれば全てのスレッドのその番号の
//!   値を消し、後始末の関数があれば 0 でない値ごとに呼んだスレッドの上で呼んでから TRUE。
//!
//! 値は番地の幅で持つ: x64 の C の実行時は、作りかけの印に幅いっぱいの -1 を置く (guest/x64fls.golden)。


use crate::end::End;
use crate::win::leaf::Loans;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Ending, FlsCleanup, FlsDone, Then};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::{Ctx, FromArg};
use crate::win::{Env, Reply, Windows};
use kome::ThreadId;
use sake_kernel32_core::thread::fls::{Cleanup, Index, Named};

/// ゲストが渡した番号 (確かめる前)。
pub struct Raw(u32);

impl Raw {
    /// ゲストが渡した値。
    #[must_use]
    pub const fn get(&self) -> u32 {
        self.0
    }
}

impl FromArg for Raw {
    /// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる
    fn from_arg(raw: u32) -> Self {
        Raw(raw)
    }
}

crate::portable_low!(Raw);

/// 番号と、スレッドごとの値。
pub(in crate::win) type Fls = sake_kernel32_core::thread::fls::Fls<ThreadId>;

/// 番号 `raw` の欄 (範囲の外は `None`)。
///
/// # 契約
/// - 拒む: 番号 0 (Windows で測っていない) は `End`
/// - 後: 1 から 4079 の番号 @test(sake::guests fls::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はゲストが決める
pub fn named(api: &'static str, raw: u32) -> Result<Option<Index>, End> {
    match Index::named(raw) {
        Named::Zero => Err(unsupported(api, Kernel32Case::FlsIndexZero)),
        Named::Slot(index) => Ok(Some(index)),
        Named::Outside => Ok(None),
    }
}

/// 呼ぶ後始末の並び。
#[must_use]
pub fn listed(cleanups: Vec<Cleanup>) -> Vec<FlsCleanup> {
    cleanups.into_iter().map(|(function, value)| FlsCleanup { function, value }).collect()
}

/// 後始末の関数を順に呼ぶ答え。全て呼んだら `done` へ進む。
#[must_use]
pub fn cleanups(mut pending: Vec<FlsCleanup>, done: FlsDone) -> Option<Reply> {
    if pending.is_empty() {
        return None;
    }
    let FlsCleanup { function, value } = pending.remove(0);
    Some(Reply::Call(Callback { target: function, args: vec![Arg::Pointer(value)], then: Then::Fls { pending, done } }))
}

/// 後始末の関数が戻った。残りを呼び、呼び終えたら `done` へ進む。
///
/// # 契約
/// - 拒む: スレッドかプロセスの終わりの続きの拒むもの
/// - 後: 残りがあれば次を呼ぶ答え。無ければ `done` の答え (値を返す・スレッドの知らせと終わり・プロセスの知らせと終わり) @test(sake::guests fls::the_default_host_matches_windows) @test(sake::guests flsexit::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 終える途中で止まる
pub(in crate::win) fn returned(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId, pending: Vec<FlsCleanup>, done: FlsDone) -> Result<Reply, End> {
    if let Some(reply) = cleanups(pending, done) {
        return Ok(reply);
    }
    match done {
        FlsDone::Return(value) => Ok(Reply::Return(value)),
        FlsDone::Fiber(record) => {
            let at = crate::win::api::At { thread, eip: 0 };
            super::fiber::release(&mut Ctx::new(win, env, at), record)
        }
        FlsDone::End(Ending::Thread(code)) => win.end_cleaned(loans, env, thread, code),
        FlsDone::End(ending @ Ending::Process(_)) => win.detach(loans, env, thread, ending),
    }
}
