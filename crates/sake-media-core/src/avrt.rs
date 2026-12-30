//! 時間を守る仕事 (MMCSS)。`AvSetMmThreadCharacteristicsA` は呼んだスレッドを仕事の組に入れて優先度を上げ、
//! `AvRevertMmThreadCharacteristics` は組から抜いて元の優先度に戻す。FMOD は WASAPI へ音を足すスレッドを "Pro Audio" の組に入れる。
//!
//! sake のスレッドの進め方は優先度で変わらないので、見えるのは GetThreadPriority の答えだけ。
//! Windows 実機: guest/avrtset.golden、docs/measured/avrt.md。

use sake_core::end::Broken;
use sake_kernel32_core::thread::priority::Priority;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Ansi, TaskHandle, TextIn, WordInOut};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// avrt の、扱わない使い方。
    AvrtCase {
        EmptiedGroup = "全てのスレッドが抜けた組の番号",
        GroupOfOtherTask = "別の仕事の組の番号",
        GroupsRunOut = "仕事の組かハンドルを使い切った",
        OtherThreadsHandle = "別のスレッドが入ったときのハンドルで外す",
        RegisteredTask = "Pro Audio と Audio の他の、Windows に登録のある仕事の名前",
        SecondTaskRefused = "既に仕事に入ったスレッドの、別の理由でも拒まれる仕事",
        UnreadableIndex = "読めないか書けない組の番号の置き場",
        UnreadableTask = "NULL か読めない仕事の名前",
    }
}

/// Windows に登録のある仕事 (HKLM の Multimedia\SystemProfile\Tasks) のうち、答えを測ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Task {
    /// "Audio"。
    Audio,
    /// "Pro Audio"。
    ProAudio,
}

/// 仕事の名前の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Name {
    /// 答えを測った仕事。
    Known(Task),
    /// Windows に登録があるが、答えを測っていない仕事。
    Registered,
    /// 登録の無い名前。
    Absent,
}

/// 答えを測っていない、登録のある仕事の名前。
const REGISTERED: [&[u8]; 7] = [b"Capture", b"DisplayPostProcessing", b"Distribution", b"Games", b"Low Latency", b"Playback", b"Window Manager"];

impl Task {
    /// 組に入ったスレッドの優先度。
    ///
    /// # 契約
    /// - 後: "Pro Audio" は THREAD_PRIORITY_TIME_CRITICAL (15)、"Audio" は 13 @test(sake::guests avrtset::the_default_host_matches_windows)
    const fn priority(self) -> Priority {
        match self {
            Task::Audio => Priority::AudioTask,
            Task::ProAudio => Priority::TimeCritical,
        }
    }
}

/// 名前 `name` の仕事 (ASCII の大文字と小文字を分けない)。
///
/// # 契約
/// - 後: 測った仕事、登録のある仕事、他の名前 @test(sake::guests avrtset::the_default_host_matches_windows) @test(task_names_are_told_apart)
fn task_of(name: &[u8]) -> Name {
    if name.eq_ignore_ascii_case(b"Pro Audio") {
        Name::Known(Task::ProAudio)
    } else if name.eq_ignore_ascii_case(b"Audio") {
        Name::Known(Task::Audio)
    } else if REGISTERED.iter().any(|known| name.eq_ignore_ascii_case(known)) {
        Name::Registered
    } else {
        Name::Absent
    }
}

/// 組に入ったスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Member {
    /// スレッド ID。
    thread: u32,
    /// 組の番号。
    group: u32,
}

/// プロセスの仕事の組。
#[derive(Debug, Default, Save)]
pub struct Tasks {
    /// 作った組の仕事 (番号から)。
    groups: BTreeMap<u32, Task>,
    /// 入っているスレッド (ハンドルから)。
    members: BTreeMap<u32, Member>,
    /// 最後に渡したハンドル。
    last: u32,
}

/// 読む仕事の名前の長さの限り (登録のある名前はどれもずっと短い)。
const NAME_LIMIT: usize = 256;

/// ハンドルの間隔。
const HANDLE_STEP: u32 = 8;

/// `last` の次に渡すハンドル。
///
/// # 契約
/// - 拒む: 使い切れば `None` @kani(avrt_handles)
/// - 後: `last` より大きい、0 でないハンドル @kani(avrt_handles)
const fn next_handle(last: u32) -> Option<u32> {
    last.checked_add(HANDLE_STEP)
}

/// スレッドを組に入れる呼び出しの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    /// 入る組の番号と、新しい組か。
    Joins {
        /// 番号。
        group: u32,
        /// 新しく作る組か。
        fresh: bool,
    },
    /// 最後のエラーに書いて NULL。
    Fails(WinError),
}

impl Tasks {
    /// 組に入っているスレッドの ID。
    pub fn threads(&self) -> impl Iterator<Item = u32> {
        self.members.values().map(|member| member.thread)
    }

    /// `thread` が入っているか。
    ///
    /// # 契約
    /// - 後: `thread` のハンドルがまだ外されていなければ真 @test(groups_follow_windows)
    fn enrolled(&self, thread: u32) -> bool {
        self.members.values().any(|member| member.thread == thread)
    }

    /// `thread` を名前 `name` の仕事の、番号 `index` の組 (0 なら新しい組) に入れる答え。`alive` は、番号の指すスレッドがまだ動いているか。
    ///
    /// # 契約
    /// - 拒む: 測っていない仕事と組み合わせは `AvrtCase`
    /// - 後: 既に入っているスレッドは ERROR_THREAD_ALREADY_IN_TASK、登録の無い名前は ERROR_INVALID_TASK_NAME、渡したことの無い番号は ERROR_INVALID_TASK_INDEX。0 なら新しい番号の組、他はその番号の組 @test(groups_follow_windows) @test(sake::guests avrtset::the_default_host_matches_windows)
    fn entry<F: Fn(u32) -> bool>(&self, thread: u32, name: Name, index: u32, alive: F) -> Result<(Entry, Option<Task>), AvrtCase> {
        let task = match name {
            Name::Known(task) => Some(task),
            Name::Registered => return Err(AvrtCase::RegisteredTask),
            Name::Absent => None,
        };
        let group = match (task, self.groups.get(&index)) {
            (None, _) => Entry::Fails(WinError::INVALID_TASK_NAME),
            (Some(_), None) if index == 0 => Entry::Joins { group: u32::try_from(self.groups.len()).ok().and_then(|made| made.checked_add(1)).ok_or(AvrtCase::GroupsRunOut)?, fresh: true },
            (Some(_), None) => Entry::Fails(WinError::INVALID_TASK_INDEX),
            (Some(task), Some(made)) if task != *made => return Err(AvrtCase::GroupOfOtherTask),
            (Some(_), Some(_)) if !self.members.values().any(|member| member.group == index && alive(member.thread)) => return Err(AvrtCase::EmptiedGroup),
            (Some(_), Some(_)) => Entry::Joins { group: index, fresh: false },
        };
        match (self.enrolled(thread), group) {
            (true, Entry::Joins { .. }) => Ok((Entry::Fails(WinError::THREAD_ALREADY_IN_TASK), task)),
            (true, Entry::Fails(_)) => Err(AvrtCase::SecondTaskRefused),
            (false, entry) => Ok((entry, task)),
        }
    }

    /// `thread` を仕事 `task` の組 `group` に入れて、ハンドルを渡す。
    ///
    /// # 契約
    /// - 拒む: ハンドルを使い切れば GroupsRunOut
    /// - 後: `group` は `task` の組で、返した 0 でない新しいハンドルが `thread` を指す @test(groups_follow_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Task, u32) -> Result<u32, AvrtCase>)]
    fn join(&mut self, thread: u32, task: Task, group: u32) -> Result<u32, AvrtCase> {
        let handle = next_handle(self.last).ok_or(AvrtCase::GroupsRunOut)?;
        self.last = handle;
        self.groups.insert(group, task);
        self.members.insert(handle, Member { thread, group });
        Ok(handle)
    }

    /// `thread` がハンドル `handle` で組から抜ける。
    ///
    /// # 契約
    /// - 拒む: 別のスレッドのハンドルなら OtherThreadsHandle
    /// - 後: `thread` のハンドルなら外して真、渡していないか外したハンドルは偽 @test(groups_follow_windows) @test(sake::guests avrtset::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<bool, AvrtCase>)]
    fn part(&mut self, thread: u32, handle: u32) -> Result<bool, AvrtCase> {
        match self.members.get(&handle) {
            None => Ok(false),
            Some(member) if member.thread != thread => Err(AvrtCase::OtherThreadsHandle),
            Some(_) => Ok(self.members.remove(&handle).is_some()),
        }
    }
}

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
