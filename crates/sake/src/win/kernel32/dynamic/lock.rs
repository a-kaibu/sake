//! 一つのスレッドだけが持ち、重ねて入れる錠と、ローダの錠: DLL の初期化の関数を呼ぶ間と、ゲストの DLL の読み込みと解放の間、一つのスレッドだけが持つ (guest/loaderlock.golden)。
//!
//! 持つスレッドは重ねて入れる (DllMain の中の読み込み)。他のスレッドは、錠が空くまで待ってから、呼ばれた入口か、スレッドの終わりの続きへ進む。
//! 同じ錠を HeapLock のヒープの錠も使う。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use kome::{Deadline, Interruptible, ObjectId, ProcessId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart};

use crate::end::{End, or_limit};
use crate::win::{Env, LoaderResume, Pending, Reply, Windows, state};

/// 錠の状態。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Lock {
    /// 持つスレッドと、入った深さ。
    #[save(1)]
    owner: Option<Owner>,
    /// 待っているスレッドの数。
    #[save(2)]
    waiting: u32,
    /// 待つスレッドを一つ起こす合図 (初めて待たせるときに作る)。
    #[save(3)]
    wake: Option<ObjectId>,
}

/// 錠を持つスレッドと、入った深さ (1 から)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Owner {
    #[save(1)]
    thread: ThreadId,
    #[save(2)]
    depth: u32,
}

/// 深さ `depth` (錠が空なら 0) で持つのが `mine` のスレッドが入った後の深さ。
///
/// # 契約
/// - 拒む: 他のスレッドが持つ (`depth` が 0 でなく `mine` でない) か、深さがあふれれば `None`
/// - 後: 一つ深い深さ @kani(loader_lock_depth)
///
/// 篩型で絞らない: 深さは入った数で、u32 のどの値もとりうる
pub(super) const fn entered(depth: u32, mine: bool) -> Option<u32> {
    if depth != 0 && !mine { None } else { depth.checked_add(1) }
}

impl Lock {
    /// 持つのが `thread` でない誰かか。
    ///
    /// # 契約
    /// - 後: 他のスレッドが持っていれば真 @test(sake::guests heaplock::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: スレッドはどれでも
    pub(in crate::win) fn held_by_other(&self, thread: ThreadId) -> bool {
        self.owner.is_some_and(|owner| owner.thread != thread)
    }

    /// 持つのが `thread` か。
    ///
    /// # 契約
    /// - 後: `thread` が持っていれば真 @test(sake::guests heaplock::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: スレッドはどれでも
    pub(in crate::win) fn held_by(&self, thread: ThreadId) -> bool {
        self.owner.is_some_and(|owner| owner.thread == thread)
    }

    /// 待つスレッドがあるか。
    ///
    /// # 契約
    /// - 後: 待つ数が 0 でなければ真 @test(sake::guests heaplock::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数は持っている値だけを見る
    pub(in crate::win) const fn awaited(&self) -> bool {
        self.waiting != 0
    }

    /// `thread` が一つ深く入る。他のスレッドが持つか深さがあふれれば、何も変えず `None`。
    ///
    /// # 契約
    /// - 拒む: 他のスレッドが持つか深さがあふれれば `None` で何も変えない
    /// - 後: `thread` が一つ深く持つ @test(sake::guests loaderlock::the_default_host_matches_windows) @test(sake::guests heaplock::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 深さは入った数で、u32 のどの値もとりうる
    pub(in crate::win) fn enter(&mut self, thread: ThreadId) -> Option<()> {
        let (depth, mine) = self.owner.map(|owner| (owner.depth, owner.thread == thread)).absent(Absent::Omitted, (0, false));
        let depth = entered(depth, mine)?;
        self.owner = Some(Owner { thread, depth });
        Some(())
    }

    /// `thread` が一つ出る。持っていなければ何も変えず `None`。
    ///
    /// # 契約
    /// - 拒む: `thread` が持っていなければ `None` で何も変えない
    /// - 後: 深さを一つ減らし、0 になれば空ける @test(sake::guests loaderlock::the_default_host_matches_windows) @test(sake::guests heaplock::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 深さは入った数で、u32 のどの値もとりうる
    pub(in crate::win) fn leave(&mut self, thread: ThreadId) -> Option<()> {
        let owner = self.owner.filter(|owner| owner.thread == thread)?;
        self.owner = match owner.depth.checked_sub(1) {
            Some(0) | None => None,
            Some(depth) => Some(Owner { thread, depth }),
        };
        Some(())
    }

    /// `thread` を、空くまで待たせる。
    ///
    /// # 契約
    /// - 前: 他のスレッドが持っている @caller
    /// - 拒む: 待つ数があふれれば内部の不変条件の違反、合図を作れなければ `Limit`、kome の失敗は `End`
    /// - 後: 待つ数を一つ足し、スレッドは止まる @test(sake::guests loaderlock::the_default_host_matches_windows) @test(sake::guests heaplock::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 合図を作った後で止まる
    pub(in crate::win) fn block(&mut self, env: &mut Env<'_>, process: ProcessId, thread: ThreadId) -> Result<(), End> {
        let waiting = self.waiting.checked_add(1).ok_or(state("錠を待つスレッドの数があふれた"))?;
        let wake = if let Some(wake) = self.wake {
            wake
        } else {
            let wake = or_limit(env.kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
            self.wake = Some(wake);
            wake
        };
        // 残った合図 (起こしたスレッドが待たずに終わった) は受け取ってから待ち直す。
        for _ in 0..2 {
            match or_limit(env.kernel.wait(thread, &[wake], WaitMode::Any, Deadline::Never, Interruptible::No))?.map_err(End::Limit)? {
                WaitStart::Blocked => {
                    self.waiting = waiting;
                    return Ok(());
                }
                WaitStart::Done(_) => {}
            }
        }
        Err(state("錠の合図が二つ残っていた"))
    }

    /// 空いていて待つスレッドがあれば、一つを起こす。
    ///
    /// # 契約
    /// - 拒む: 合図を送れなければ `End`
    /// - 後: 空いていて待つ数が 0 でなければ合図を一つ送る @test(sake::guests loaderlock::the_default_host_matches_windows) @test(sake::guests heaplock::the_default_host_matches_windows)
    /// - 変える: env
    pub(in crate::win) fn pass(&self, env: &mut Env<'_>, process: ProcessId) -> Result<(), End> {
        if self.owner.is_none()
            && self.waiting != 0
            && let Some(wake) = self.wake
        {
            env.kernel.signal(process, wake, SignalOp::Set(1))?;
        }
        Ok(())
    }

    /// 待っていたスレッドが起こされたので、待つ数から外す。
    ///
    /// # 契約
    /// - 拒む: 待つスレッドが無ければ内部の不変条件の違反
    /// - 後: 待つ数を一つ減らす @test(sake::guests loaderlock::the_default_host_matches_windows) @test(sake::guests heaplock::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win) fn waited(&mut self) -> Result<(), End> {
        self.waiting = self.waiting.checked_sub(1).ok_or(state("錠を待つスレッドが無い"))?;
        Ok(())
    }
}

impl Windows {
    /// スレッド `thread` がローダの錠に入る。他のスレッドが持っていれば、空くまで待つ答えを返し、空いたら `resume` から続ける。
    ///
    /// # 契約
    /// - 拒む: 深さか待つ数があふれれば内部の不変条件の違反、合図を作れなければ `Limit`、kome の失敗は `End`
    /// - 後: 空いているか自分が持っていれば一つ深く入って `None`。他のスレッドが持っていれば待つ数を足して、スレッドを止める答え @test(sake::guests loaderlock::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 合図を作った後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, LoaderResume) -> Result<Option<Reply>, End>)]
    pub(in crate::win) fn loader_enter(&mut self, env: &mut Env<'_>, thread: ThreadId, resume: LoaderResume) -> Result<Option<Reply>, End> {
        let process = self.core.process;
        let lock = &mut self.own.kernel32.loader.lock;
        if !lock.held_by_other(thread) {
            lock.enter(thread).ok_or(state("ローダの錠の深さがあふれた"))?;
            return Ok(None);
        }
        lock.block(env, process, thread)?;
        Ok(Some(Reply::Block(Pending::Loader { resume })))
    }

    /// スレッド `thread` がローダの錠から一つ出る。空けば、待つスレッドの一つを起こす。
    ///
    /// # 契約
    /// - 拒む: `thread` が持っていなければ内部の不変条件の違反、合図を送れなければ `End`
    /// - 後: 深さを一つ減らし、0 になれば空ける。待つスレッドがあれば合図を一つ送る @test(sake::guests loaderlock::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 空けた後で合図を送れずに止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId) -> Result<(), End>)]
    pub(in crate::win) fn loader_leave(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        self.own.kernel32.loader.lock.leave(thread).ok_or(state("持っていないローダの錠から出た"))?;
        self.own.kernel32.loader.lock.pass(env, self.core.process)
    }

    /// 錠を待っていたスレッドが、起こされたか終わったので、待つ数から外す。
    #[flux_rs::spec(fn(&mut Self) -> Result<(), End>)]
    pub(in crate::win) fn loader_waited(&mut self) -> Result<(), End> {
        self.own.kernel32.loader.lock.waited()
    }

    /// スレッド `thread` が終わった。プロセスが生きていて (`alive`) 錠が空いていれば、待つスレッドを起こす (起こされたスレッドが錠に入る前に
    /// 終わったかもしれない)。
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, bool) -> Result<(), End>)]
    pub(in crate::win) fn loader_thread_exited(&self, env: &mut Env<'_>, thread: ThreadId, alive: bool) -> Result<(), End> {
        if !alive {
            return Ok(());
        }
        if self.own.kernel32.loader.lock.held_by(thread) {
            return Err(crate::win::api::unsupported("ExitThread", crate::win::cases::Kernel32Case::ThreadEndedInDllMain));
        }
        self.own.kernel32.loader.lock.pass(env, self.core.process)
    }
}
