//! 時間を守る仕事 (MMCSS)。`AvSetMmThreadCharacteristicsA` は呼んだスレッドを仕事の組に入れて優先度を上げ、
//! `AvRevertMmThreadCharacteristics` は組から抜いて元の優先度に戻す。FMOD は WASAPI へ音を足すスレッドを "Pro Audio" の組に入れる。
//!
//! sake のスレッドの進め方は優先度で変わらないので、見えるのは GetThreadPriority の答えだけ。
//! Windows 実機: guest/avrtset.golden、docs/measured/avrt.md。

use std::collections::BTreeMap;

use crate::end::End;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::{Ansi, TaskHandle, TextIn, WordInOut};
use crate::win::cases::AvrtCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::priority::Priority;
use crate::win::kernel32::sync::caller;
use crate::win::{Reply, state};

use super::Avrt;

/// 仕事の関数。
pub static APIS: [Api; 2] = [
    api!(Avrt, "AvSetMmThreadCharacteristicsA", typed av_set_mm_thread_characteristics_a),
    api!(Avrt, "AvRevertMmThreadCharacteristics", typed av_revert_mm_thread_characteristics),
];

/// Windows に登録のある仕事 (HKLM の Multimedia\SystemProfile\Tasks) のうち、答えを測ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
///
/// 篩型で絞らない: 名前はどのバイト列でも (表と比べるだけ)
#[flux_rs::spec(fn(&[u8]) -> Name)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Member {
    /// スレッド ID。
    thread: u32,
    /// 組の番号。
    group: u32,
}

/// プロセスの仕事の組。
#[derive(Debug, Default)]
pub(super) struct Tasks {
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
///
/// 篩型で絞らない: ハンドルはどの値でも (足すだけ)
#[flux_rs::sig(fn(u32) -> Option<u32>)]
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
    /// `thread` が入っているか。
    ///
    /// # 契約
    /// - 後: `thread` のハンドルがまだ外されていなければ真 @test(groups_follow_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    fn enrolled(&self, thread: u32) -> bool {
        self.members.values().any(|member| member.thread == thread)
    }

    /// `thread` を名前 `name` の仕事の、番号 `index` の組 (0 なら新しい組) に入れる答え。`alive` は、番号の指すスレッドがまだ動いているか。
    ///
    /// # 契約
    /// - 拒む: 測っていない仕事と組み合わせは `AvrtCase`
    /// - 後: 既に入っているスレッドは ERROR_THREAD_ALREADY_IN_TASK、登録の無い名前は ERROR_INVALID_TASK_NAME、渡したことの無い番号は ERROR_INVALID_TASK_INDEX。0 なら新しい番号の組、他はその番号の組 @test(groups_follow_windows) @test(sake::guests avrtset::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn<F>(&Self, u32, Name, u32, F) -> Result<(Entry, Option<Task>), AvrtCase>)]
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
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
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
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<bool, AvrtCase>)]
    fn part(&mut self, thread: u32, handle: u32) -> Result<bool, AvrtCase> {
        match self.members.get(&handle) {
            None => Ok(false),
            Some(member) if member.thread != thread => Err(AvrtCase::OtherThreadsHandle),
            Some(_) => Ok(self.members.remove(&handle).is_some()),
        }
    }
}

/// `AvSetMmThreadCharacteristicsA(仕事, 番号)`。
///
/// # 契約
/// - 拒む: [`Tasks::entry`] の拒むものと、読めない名前と番号の置き場は `Unsupported`
/// - 後: 呼んだスレッドを仕事の組に入れて優先度を仕事のものにし、番号が 0 なら新しい組の番号を書き、ハンドルを返す (最後のエラーは変えない)。拒めば NULL と [`Tasks::entry`] のエラーで、番号は書かない @test(sake::guests avrtset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Avrt>, (TextIn<Ansi>, WordInOut)) -> Result<Reply, End>)]
fn av_set_mm_thread_characteristics_a(ctx: &mut Ctx<'_, '_, Avrt>, (name, index): (TextIn<Ansi>, WordInOut)) -> Result<Reply, End> {
    const API: &str = "AvSetMmThreadCharacteristicsA";
    let process = ctx.process();
    let thread = caller(ctx, ctx.thread())?;
    let Some(task) = abi::read_c_string(process, ctx.env(), name.va(), NAME_LIMIT).or_unsupported(API, AvrtCase::UnreadableTask)? else { return Err(unsupported(API, AvrtCase::UnreadableTask)) };
    let mut asked = [0; 4];
    abi::read_into(process, ctx.env(), index.va(), &mut asked).or_unsupported(API, AvrtCase::UnreadableIndex)?;
    let asked = u32::from_le_bytes(asked);
    let (entry, task) = ctx.dll().tasks.entry(thread, task_of(&task), asked, |id| ctx.core().records.thread(id).is_some()).map_err(|case| unsupported(API, case))?;
    let (group, fresh, task) = match (entry, task) {
        (Entry::Joins { group, fresh }, Some(task)) => (group, fresh, task),
        (Entry::Joins { .. }, None) => return Err(state("名前の無い仕事の組")),
        (Entry::Fails(error), _) => return ctx.fail(error, 0),
    };
    if fresh {
        abi::write_u32(process, ctx.env(), index.va(), group).or_unsupported(API, AvrtCase::UnreadableIndex)?;
    }
    let handle = ctx.dll_mut().tasks.join(thread, task, group).map_err(|case| unsupported(API, case))?;
    ctx.parts().1.records.lend_priority(thread, task.priority()).ok_or(state("仕事に入るスレッドの記録が無い"))?;
    Ok(Reply::Return(handle))
}

/// `AvRevertMmThreadCharacteristics(ハンドル)`。
///
/// # 契約
/// - 拒む: 別のスレッドのハンドルは `Unsupported`
/// - 後: 呼んだスレッドのハンドルなら組から抜いて、入る前の優先度に戻し TRUE (最後のエラーは変えない)、他は FALSE と ERROR_INVALID_HANDLE @test(sake::guests avrtset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Avrt>, (TaskHandle,)) -> Result<Reply, End>)]
fn av_revert_mm_thread_characteristics(ctx: &mut Ctx<'_, '_, Avrt>, (handle,): (TaskHandle,)) -> Result<Reply, End> {
    let thread = caller(ctx, ctx.thread())?;
    if !ctx.dll_mut().tasks.part(thread, handle.get()).map_err(|case| unsupported("AvRevertMmThreadCharacteristics", case))? {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    ctx.parts().1.records.return_priority(thread).ok_or(state("仕事から抜けるスレッドの記録が無い"))?;
    Ok(Reply::Return(TRUE))
}

#[cfg(test)]
mod tests {
    use super::{Entry, Name, Task, Tasks, task_of};
    use crate::win::cases::AvrtCase;
    use crate::win::error::WinError;

    /// 仕事の名前は大文字と小文字を分けず、測っていない登録のある名前と、登録の無い名前を分ける。
    #[test]
    fn task_names_are_told_apart() {
        assert_eq!(task_of(b"pro audio"), Name::Known(Task::ProAudio));
        assert_eq!(task_of(b"AUDIO"), Name::Known(Task::Audio));
        assert_eq!(task_of(b"games"), Name::Registered);
        for absent in [&b""[..], b"No Such Task", b"Pro Audio "] {
            assert_eq!(task_of(absent), Name::Absent);
        }
    }

    proptest::proptest! {
        /// どの順で入っては抜けても、スレッドは一つの組にしか入らず、ハンドルは渡したスレッドだけが一度だけ外せる。
        #[test]
        fn handles_follow_a_model(steps in proptest::collection::vec((0u32..4, proptest::bool::ANY, 0usize..8), 0..64)) {
            let mut tasks = Tasks::default();
            let mut given: Vec<u32> = Vec::new();
            let mut live = std::collections::BTreeMap::new();
            for (thread, enter, pick) in steps {
                if enter {
                    let entry = tasks.entry(thread, Name::Known(Task::ProAudio), 0, |_| true);
                    if live.values().any(|&member| member == thread) {
                        proptest::prop_assert_eq!(entry, Ok((Entry::Fails(WinError::THREAD_ALREADY_IN_TASK), Some(Task::ProAudio))));
                    } else if let Ok((Entry::Joins { group, .. }, _)) = entry {
                        let handle = tasks.join(thread, Task::ProAudio, group);
                        proptest::prop_assert!(handle.is_ok_and(|handle| handle != 0 && !given.contains(&handle)));
                        given.extend(handle);
                        live.extend(handle.map(|handle| (handle, thread)));
                    } else {
                        proptest::prop_assert!(false, "入れるはずのスレッドが入れない: {:?}", entry);
                    }
                } else if let Some(&handle) = given.get(pick) {
                    let expected = match live.get(&handle) {
                        None => Ok(false),
                        Some(&owner) if owner != thread => Err(AvrtCase::OtherThreadsHandle),
                        Some(_) => Ok(true),
                    };
                    proptest::prop_assert_eq!(tasks.part(thread, handle), expected);
                    if expected == Ok(true) {
                        live.remove(&handle);
                    }
                }
                proptest::prop_assert_eq!(tasks.enrolled(thread), live.values().any(|&member| member == thread));
            }
        }
    }

    /// 番号 0 は新しい組、生きた組の番号は同じ組、入っているスレッドは二度入れず、抜けたハンドルはもう効かない。
    #[test]
    fn groups_follow_windows() -> Result<(), AvrtCase> {
        let known = Name::Known(Task::ProAudio);
        let task = Some(Task::ProAudio);
        let alive = |_: u32| true;
        let mut tasks = Tasks::default();
        assert_eq!(tasks.entry(1, known, 9, alive)?, (Entry::Fails(WinError::INVALID_TASK_INDEX), task));
        assert_eq!(tasks.entry(1, Name::Absent, 0, alive)?, (Entry::Fails(WinError::INVALID_TASK_NAME), None));
        assert_eq!(tasks.entry(1, known, 0, alive)?, (Entry::Joins { group: 1, fresh: true }, task));
        let first = tasks.join(1, Task::ProAudio, 1)?;
        assert_eq!(tasks.entry(1, known, 1, alive)?, (Entry::Fails(WinError::THREAD_ALREADY_IN_TASK), task));
        assert_eq!(tasks.entry(1, Name::Absent, 0, alive), Err(AvrtCase::SecondTaskRefused));
        assert_eq!(tasks.entry(2, known, 1, alive)?, (Entry::Joins { group: 1, fresh: false }, task));
        assert_eq!(tasks.entry(2, known, 1, |_| false), Err(AvrtCase::EmptiedGroup));
        assert_eq!(tasks.entry(2, Name::Known(Task::Audio), 1, alive), Err(AvrtCase::GroupOfOtherTask));
        assert_eq!(tasks.entry(2, known, 0, alive)?, (Entry::Joins { group: 2, fresh: true }, task));
        assert_eq!(tasks.entry(2, Name::Registered, 0, alive), Err(AvrtCase::RegisteredTask));
        let second = tasks.join(2, Task::ProAudio, 1)?;
        assert_ne!(first, second);
        assert_eq!(tasks.part(1, second), Err(AvrtCase::OtherThreadsHandle));
        assert!(tasks.part(1, first)?);
        assert!(!tasks.part(1, first)?);
        assert!(!tasks.part(1, 0)?);
        assert_eq!(tasks.entry(1, known, 1, alive)?, (Entry::Joins { group: 1, fresh: false }, task));
        Ok(())
    }
}

#[cfg(kani)]
mod proofs;
