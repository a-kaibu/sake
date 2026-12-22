//! ローダの錠: DLL の初期化の関数を呼ぶ間と、ゲストの DLL の読み込みと解放の間、一つのスレッドだけが持つ (guest/loaderlock.golden)。
//!
//! 持つスレッドは重ねて入れる (DllMain の中の読み込み)。他のスレッドは、錠が空くまで待ってから、呼ばれた入口か、スレッドの終わりの続きへ進む。

use kome::{Deadline, Interruptible, ObjectId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart};

use crate::end::{End, or_limit};
use crate::win::{Env, LoaderResume, Pending, Reply, Windows, state};

/// 錠の状態。
#[derive(Debug, Default)]
pub(in crate::win) struct Lock {
    /// 持つスレッドと、入った深さ。
    owner: Option<Owner>,
    /// 待っているスレッドの数。
    waiting: u32,
    /// 待つスレッドを一つ起こす合図 (初めて待たせるときに作る)。
    wake: Option<ObjectId>,
}

/// 錠を持つスレッドと、入った深さ (1 から)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Owner {
    thread: ThreadId,
    depth: u32,
}

/// 深さ `depth` (錠が空なら 0) で持つのが `mine` のスレッドが入った後の深さ。
///
/// # 契約
/// - 拒む: 他のスレッドが持つ (`depth` が 0 でなく `mine` でない) か、深さがあふれれば `None`
/// - 後: 一つ深い深さ @kani(loader_lock_depth)
///
/// 篩型で絞らない: 深さは入った数で、u32 のどの値もとりうる
#[flux_rs::spec(fn(u32, bool) -> Option<u32>)]
pub(super) const fn entered(depth: u32, mine: bool) -> Option<u32> {
    if depth != 0 && !mine { None } else { depth.checked_add(1) }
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
        let held = self.kernel32.loader.lock.owner;
        let (depth, mine) = held.map_or((0, false), |owner| (owner.depth, owner.thread == thread));
        if depth == 0 || mine {
            let depth = entered(depth, mine).ok_or(state("ローダの錠の深さがあふれた"))?;
            self.kernel32.loader.lock.owner = Some(Owner { thread, depth });
            return Ok(None);
        }
        let waiting = self.kernel32.loader.lock.waiting.checked_add(1).ok_or(state("ローダの錠を待つスレッドの数があふれた"))?;
        let wake = self.loader_wake(env)?;
        // 残った合図 (起こしたスレッドが待たずに終わった) は受け取ってから待ち直す。
        for _ in 0..2 {
            match or_limit(env.kernel.wait(thread, &[wake], WaitMode::Any, Deadline::Never, Interruptible::No))?.map_err(End::Limit)? {
                WaitStart::Blocked => {
                    self.kernel32.loader.lock.waiting = waiting;
                    return Ok(Some(Reply::Block(Pending::Loader { resume })));
                }
                WaitStart::Done(_) => {}
            }
        }
        Err(state("ローダの錠の合図が二つ残っていた"))
    }

    /// 錠が空いたことを待つスレッドへ知らせる合図。無ければ作って覚える。
    ///
    /// # 契約
    /// - 拒む: 合図を作れなければ `Limit`、kome の失敗は `End`
    /// - 後: 覚えている合図。次からは同じものを返す @test(sake::guests loaderlock::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 合図を作れないと分かった所で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env) -> Result<ObjectId, End>)]
    fn loader_wake(&mut self, env: &mut Env<'_>) -> Result<ObjectId, End> {
        let known = self.kernel32.loader.lock.wake;
        if let Some(wake) = known {
            return Ok(wake);
        }
        let wake = or_limit(env.kernel.create_object(self.core.process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
        self.kernel32.loader.lock.wake = Some(wake);
        Ok(wake)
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
        let lock = &mut self.kernel32.loader.lock;
        let owner = lock.owner.filter(|owner| owner.thread == thread).ok_or(state("持っていないローダの錠から出た"))?;
        lock.owner = match owner.depth.checked_sub(1) {
            Some(0) | None => None,
            Some(depth) => Some(Owner { thread, depth }),
        };
        self.loader_pass(env)
    }

    /// 空いた錠を待つスレッドがあれば、一つを起こす。
    ///
    /// # 契約
    /// - 拒む: 合図を送れなければ `End`
    /// - 後: 錠が空いていて待つスレッドがあれば合図を一つ置く (既に置いてあれば同じ)
    /// - 変える: env
    /// - 失敗: 変えうる env — 合図を送れないと分かった所で止まる
    #[flux_rs::spec(fn(&Self, &mut Env) -> Result<(), End>)]
    fn loader_pass(&self, env: &mut Env<'_>) -> Result<(), End> {
        let lock = &self.kernel32.loader.lock;
        if lock.owner.is_none()
            && lock.waiting != 0
            && let Some(wake) = lock.wake
        {
            env.kernel.signal(self.core.process, wake, SignalOp::Set(1))?;
        }
        Ok(())
    }

    /// 錠を待っていたスレッドが、起こされたか終わったので、待つ数から外す。
    ///
    /// # 契約
    /// - 拒む: 待つスレッドが無ければ内部の不変条件の違反
    /// - 後: 待つ数を一つ減らす
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self) -> Result<(), End>)]
    pub(in crate::win) fn loader_waited(&mut self) -> Result<(), End> {
        let lock = &mut self.kernel32.loader.lock;
        lock.waiting = lock.waiting.checked_sub(1).ok_or(state("ローダの錠を待つスレッドが無い"))?;
        Ok(())
    }

    /// スレッド `thread` が終わった。プロセスが生きていて (`alive`) 錠が空いていれば、待つスレッドを起こす (起こされたスレッドが錠に入る前に
    /// 終わったかもしれない)。
    ///
    /// # 契約
    /// - 拒む: 生きているプロセスで錠を持ったまま終わったスレッドは `Unsupported` (Windows では錠が空かない)
    /// - 後: 錠が空いていて待つスレッドがあれば合図を一つ置く
    /// - 変える: env
    /// - 失敗: 変えうる env — 合図を送れないと分かった所で止まる
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, bool) -> Result<(), End>)]
    pub(in crate::win) fn loader_thread_exited(&self, env: &mut Env<'_>, thread: ThreadId, alive: bool) -> Result<(), End> {
        if !alive {
            return Ok(());
        }
        if self.kernel32.loader.lock.owner.is_some_and(|owner| owner.thread == thread) {
            return Err(crate::win::api::unsupported("ExitThread", crate::win::cases::Kernel32Case::ThreadEndedInDllMain));
        }
        self.loader_pass(env)
    }
}
