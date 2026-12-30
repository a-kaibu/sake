//! `AvSetMmThreadCharacteristicsA` と `AvRevertMmThreadCharacteristics` の処理。

use sake_core::end::Broken;
use sake_kernel32_core::thread::priority::Priority;
use sake_winapi::args::{Ansi, TaskHandle, TextIn, WordInOut};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::{AvrtCase, Entry, NAME_LIMIT, Tasks, task_of};

/// 呼んだスレッドの優先度を仕事のものにする頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lend {
    /// スレッド ID。
    pub thread: u32,
    /// 仕事の優先度。
    pub priority: Priority,
}

impl Ask for Lend {
    type Reply = ();
}

/// スレッドを仕事に入る前の優先度に戻す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GiveBack {
    /// スレッド ID。
    pub thread: u32,
}

impl Ask for GiveBack {
    type Reply = ();
}

/// 仕事の関数の借りる状態。
pub struct Mmcss<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 仕事の組。
    pub tasks: &'a mut Tasks,
    /// 呼んだスレッドの ID。記録が無ければ `None`。
    pub thread: Option<u32>,
    /// 組に入ったスレッドのうち、まだ終わっていないもの。
    pub running: Vec<u32>,
}

impl Mmcss<'_> {
    /// 呼んだスレッドの ID。
    fn caller(&self) -> Result<u32, Halt> {
        self.thread.ok_or(Halt::Broken(Broken::State("スレッドの状態が無い")))
    }
}

/// `AvSetMmThreadCharacteristicsA(仕事, 番号)`。
///
/// # 契約
/// - 拒む: [`Tasks::entry`] の拒むものと、読めない名前と番号の置き場
/// - 後: 呼んだスレッドを仕事の組に入れ、番号が 0 なら新しい組の番号を書き、[`Lend`] で優先度を仕事のものにしてハンドルを返す (最後のエラーは変えない)。拒めば NULL と [`Tasks::entry`] のエラーで、番号は書かない @test(prop_a_joined_thread_leaves_once) @test(sake::guests avrtset::the_default_host_matches_windows)
pub struct SetCharacteristics;

impl Operation for SetCharacteristics {
    type Args = (TextIn<Ansi>, WordInOut);
    type State<'a> = Mmcss<'a>;
    type Ask = Lend;
    type Next = u32;

    fn start(mut state: Mmcss<'_>, (name, index): (TextIn<Ansi>, WordInOut)) -> Result<Step<Lend, u32>, Halt> {
        let thread = state.caller()?;
        let unreadable = || Halt::Refused(AvrtCase::UnreadableTask.into());
        let task = refuse_fault(state.guest.c_string(name.va(), NAME_LIMIT), AvrtCase::UnreadableTask)?.ok_or_else(unreadable)?;
        let asked = u32::from_le_bytes(refuse_fault(state.guest.read::<4>(index.va()), AvrtCase::UnreadableIndex)?);
        let running = &state.running;
        let (entry, task) = state.tasks.entry(thread, task_of(&task), asked, |id| running.contains(&id)).map_err(refused)?;
        let (group, fresh, task) = match (entry, task) {
            (Entry::Joins { group, fresh }, Some(task)) => (group, fresh, task),
            (Entry::Joins { .. }, None) => return Err(Halt::Broken(Broken::State("名前の無い仕事の組"))),
            (Entry::Fails(error), _) => return Ok(Step::Done(Answer::fail(error, 0))),
        };
        if fresh {
            refuse_fault(state.guest.write(index.va(), &group.to_le_bytes()), AvrtCase::UnreadableIndex)?;
        }
        let handle = state.tasks.join(thread, task, group).map_err(refused)?;
        Ok(Step::Ask(Lend { thread, priority: task.priority() }, handle))
    }

    fn resume(_: Mmcss<'_>, handle: u32, (): ()) -> Result<Step<Lend, u32>, Halt> {
        Ok(Step::Done(Answer::new(handle)))
    }
}

/// `AvRevertMmThreadCharacteristics(ハンドル)`。
///
/// # 契約
/// - 拒む: 別のスレッドのハンドル
/// - 後: 呼んだスレッドのハンドルなら組から抜いて [`GiveBack`] で入る前の優先度に戻し TRUE (最後のエラーは変えない)、他は FALSE と ERROR_INVALID_HANDLE @test(prop_a_joined_thread_leaves_once) @test(sake::guests avrtset::the_default_host_matches_windows)
pub struct RevertCharacteristics;

impl Operation for RevertCharacteristics {
    type Args = (TaskHandle,);
    type State<'a> = Mmcss<'a>;
    type Ask = GiveBack;
    type Next = ();

    fn start(state: Mmcss<'_>, (handle,): (TaskHandle,)) -> Result<Step<GiveBack, ()>, Halt> {
        let thread = state.caller()?;
        if !state.tasks.part(thread, handle.get()).map_err(refused)? {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, 0)));
        }
        Ok(Step::Ask(GiveBack { thread }, ()))
    }

    fn resume(_: Mmcss<'_>, (): (), (): ()) -> Result<Step<GiveBack, ()>, Halt> {
        Ok(Step::Done(Answer::new(1)))
    }
}

/// 扱わない使い方で止める。
fn refused(case: AvrtCase) -> Halt {
    Halt::Refused(case.into())
}
