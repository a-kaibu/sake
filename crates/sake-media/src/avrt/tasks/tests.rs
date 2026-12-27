//! タスク名の区別と、組の番号の付き方の試験。

use super::{Entry, Name, Task, Tasks, task_of};
use crate::avrt::cases::AvrtCase;
use sake::win::error::WinError;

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
        let mut live = sake_ordered::BTreeMap::new();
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
