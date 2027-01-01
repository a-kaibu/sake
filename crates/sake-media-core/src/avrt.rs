//! 時間を守る仕事 (MMCSS)。`AvSetMmThreadCharacteristicsA` は呼んだスレッドを仕事の組に入れて優先度を上げ、
//! `AvRevertMmThreadCharacteristics` は組から抜いて元の優先度に戻す。FMOD は WASAPI へ音を足すスレッドを "Pro Audio" の組に入れる。
//!
//! sake のスレッドの進め方は優先度で変わらないので、見えるのは GetThreadPriority の答えだけ。
//! Windows 実機: guest/avrtset.golden、docs/measured/avrt.md。

use sake_kernel32_core::thread::priority::Priority;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;

pub use self::calls::{GiveBack, Lend, Mmcss, RevertCharacteristics, SetCharacteristics};

mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// avrt の、扱わない使い方。
    AvrtCase {
        GroupsRunOut = "仕事の組かハンドルを使い切った",
        OtherThreadsHandle = "別のスレッドが入ったときのハンドルで外す",
        RegisteredTask = "Windows Server に登録の無い \"Low Latency\" の仕事",
        UnreadableIndex = "読めないか書けない組の番号の置き場",
        UnreadableTask = "NULL か読めない仕事の名前",
    }
}

/// Windows に登録のある仕事 (HKLM の Multimedia\SystemProfile\Tasks) のうち、答えを測ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Task {
    /// "Audio"。
    Audio,
    /// "Capture"。
    Capture,
    /// "DisplayPostProcessing"。
    DisplayPostProcessing,
    /// "Distribution"。
    Distribution,
    /// "Games"。
    Games,
    /// "Playback"。
    Playback,
    /// "Window Manager"。
    WindowManager,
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

/// 答えを測った仕事の名前。
const KNOWN: [(&[u8], Task); 8] = [
    (b"Audio", Task::Audio),
    (b"Capture", Task::Capture),
    (b"DisplayPostProcessing", Task::DisplayPostProcessing),
    (b"Distribution", Task::Distribution),
    (b"Games", Task::Games),
    (b"Playback", Task::Playback),
    (b"Pro Audio", Task::ProAudio),
    (b"Window Manager", Task::WindowManager),
];

impl Task {
    /// 組に入ったスレッドの優先度。
    ///
    /// # 契約
    /// - 後: "Pro Audio" は THREAD_PRIORITY_TIME_CRITICAL (15)、"Audio" は 13 @test(sake::guests avrtset::the_default_host_matches_windows)。他の仕事は 11 から 18 @test(sake::guests avrttasks::the_default_host_matches_windows)
    const fn priority(self) -> Priority {
        match self {
            Task::Games => Priority::Mmcss11,
            Task::Playback => Priority::Mmcss12,
            Task::Audio | Task::Distribution => Priority::Mmcss13,
            Task::Capture | Task::WindowManager => Priority::Mmcss14,
            Task::DisplayPostProcessing => Priority::Mmcss18,
            Task::ProAudio => Priority::TimeCritical,
        }
    }
}

/// 名前 `name` の仕事 (ASCII の大文字と小文字を分けない)。
///
/// # 契約
/// - 後: 測った仕事、登録のある仕事、他の名前 @test(sake::guests avrtset::the_default_host_matches_windows) @test(task_names_are_told_apart)
fn task_of(name: &[u8]) -> Name {
    for (known, task) in KNOWN {
        if name.eq_ignore_ascii_case(known) {
            return Name::Known(task);
        }
    }
    if name.eq_ignore_ascii_case(b"Low Latency") { Name::Registered } else { Name::Absent }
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
    /// - 拒む: 測っていない仕事は `AvrtCase`
    /// - 後: 登録の無い名前は ERROR_INVALID_TASK_NAME。渡したことの無い番号、別の仕事の組、全て抜けた組の番号は ERROR_INVALID_TASK_INDEX。入れるはずの組でも、既に入っているスレッドは ERROR_THREAD_ALREADY_IN_TASK。0 なら新しい番号の組、他はその番号の組 @test(groups_follow_windows) @test(sake::guests avrtset::the_default_host_matches_windows) @test(sake::guests avrttasks::the_default_host_matches_windows)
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
            (Some(task), Some(made)) if task != *made => Entry::Fails(WinError::INVALID_TASK_INDEX),
            (Some(_), Some(_)) if !self.members.values().any(|member| member.group == index && alive(member.thread)) => Entry::Fails(WinError::INVALID_TASK_INDEX),
            (Some(_), Some(_)) => Entry::Joins { group: index, fresh: false },
        };
        match group {
            Entry::Joins { .. } if self.enrolled(thread) => Ok((Entry::Fails(WinError::THREAD_ALREADY_IN_TASK), task)),
            entry @ (Entry::Joins { .. } | Entry::Fails(_)) => Ok((entry, task)),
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
