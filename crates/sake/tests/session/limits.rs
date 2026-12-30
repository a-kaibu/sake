//! 背圧・入力の上限・停止と、起動の失敗。

use std::num::NonZeroUsize;
use kome::{Duration, Instant};
use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::host::{InputEvent};
use sake::run::{CodePage, Options, Reference};
use sake::run::{Pause, Slice, Wait};
use sake::session::{Advanced, Flow, Refused, Started};
use sake_windows::Session;
use sake_testkit::{GUI, GUI_EXIT, HEADLESS};
use crate::tools::*;

/// 出力が上限まで溜まると進まず、取り出すと進む。
#[test]
fn a_full_backlog_holds_the_guest_until_drained() {
    let flow = Flow { outputs: NonZeroUsize::MIN, ..Flow::default() };
    let mut session = start(GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() }, flow);
    let mut backlogs = 0u32;
    let mut taken = Vec::new();
    let ended = loop {
        session = match session.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) {
            Advanced::Ended(ended) => break ended,
            Advanced::Paused(session, pause) => {
                assert_eq!(pause, Pause::Backlog);
                backlogs = backlogs.saturating_add(1);
                let before = session.status();
                assert_eq!(before.outputs, 1);
                // 取り出さずに進めても、命令は一つも実行しない。
                let Advanced::Paused(mut session, again) = session.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) else { panic!("溜まったまま終わった") };
                assert_eq!(again, Pause::Backlog);
                assert_eq!(session.status(), before);
                taken.push(session.output().unwrap());
                assert_eq!(session.output(), None);
                session
            }
        };
    };
    assert_eq!(ended.outcome.end, End::Exited { code: GUI_EXIT, exception: None });
    taken.extend(ended.outputs);
    let (outcome, expected) = reference(GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() });
    assert_eq!(ended.outcome, outcome);
    same_outputs(&taken, &expected);
    assert!(backlogs >= 2, "{backlogs}");
}

#[test]
fn inputs_are_refused_when_full_or_backwards() {
    let flow = Flow { inputs: NonZeroUsize::MIN.saturating_add(1), ..Flow::default() };
    let mut session = start(GUI, FakeHost::new(Behavior::default()), quiet(), flow);
    let event = InputEvent::Move { x: 120, y: 120 };
    let late = Instant::from_nanos(3_000_000_000);
    assert_eq!(session.input(late, event.clone()), Ok(()));
    assert_eq!(session.input(Instant::from_nanos(1), event.clone()), Err(Refused::Backwards { last: late }));
    assert_eq!(session.input(late, event.clone()), Ok(()));
    assert_eq!(session.input(late, event), Err(Refused::Full));
    assert_eq!(session.status().inputs, 2);
}

#[test]
fn cancelling_ends_with_the_state_so_far() {
    let session = start(HEADLESS, host(Behavior { latency: Duration::from_nanos(50_000_000), ..Behavior::default() }), Options::default(), Flow::default());
    let Advanced::Paused(session, pause) = session.advance(Slice { steps: 1, wait: Wait::Return }) else { panic!("終わった") };
    assert!(matches!(pause, Pause::Budget | Pause::Idle { .. }), "{pause:?}");
    let status = session.status();
    assert!(status.steps >= 1);
    let ended = session.cancel();
    assert_eq!(ended.outcome.end, End::Cancelled);
    assert_eq!((ended.outcome.steps, ended.outcome.time), (status.steps, status.time));
}

#[test]
fn a_broken_image_ends_at_start() {
    match Session::start(FakeHost::new(Behavior::default()), Reference, &b"MZ"[..], Options::default(), Flow::default()) {
        Started::Ended(ended) => assert!(matches!(ended.outcome.end, End::BadImage(_)), "{:?}", ended.outcome),
        Started::Running(session) => panic!("動いた: {session:?}"),
    }
}
