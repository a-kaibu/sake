use std::collections::VecDeque;

use kome::{InstanceId, Instant, ObjectId};
use proptest::prelude::*;
use sake_geom::{Point, Rect};
use sake_host::Button;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;

use super::{KeyboardFocus, Queue, Queues};
use crate::changes::{QS_ALLPOSTMESSAGE, QS_KEY, QS_MOUSEBUTTON, QS_MOUSEMOVE, QS_POSTMESSAGE, QS_SENDMESSAGE};
use crate::input::{Kind, Queued, WM_KEYDOWN, WM_KEYUP, WM_MOUSEMOVE};
use crate::message::{Msg, TickCount};
use crate::testing::thread_of;

const POSTED: u32 = QS_POSTMESSAGE | QS_ALLPOSTMESSAGE;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Held(Option<Hwnd>);

impl KeyboardFocus for Held {
    fn hwnd(self) -> Option<Hwnd> {
        self.0
    }

    fn leave(&mut self) {
        self.0 = None;
    }
}

pub(super) type Tested = Queue<u8, Held>;

pub(super) fn empty() -> Tested {
    Queue::new(ObjectId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1)), Instant::from_nanos(0))
}

pub(super) fn msg(hwnd: u32, message: u32, wparam: u64, lparam: u64) -> Msg {
    Msg { hwnd, message, wparam, lparam, time: TickCount::from_guest(0), pt: Point { x: 3, y: 4 } }
}

#[derive(Clone, Debug)]
enum Call {
    Post(u32),
    RemovePosted(usize),
    PostQuit(u32),
    ClearQuit,
    Looked,
    Receive(Vec<u8>),
    NextIncoming,
    ShowAsked,
    Forget(u32),
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![
        (0..3u32).prop_map(Call::Post),
        (0..4usize).prop_map(Call::RemovePosted),
        (0..3u32).prop_map(Call::PostQuit),
        Just(Call::ClearQuit),
        Just(Call::Looked),
        proptest::collection::vec(0..5u8, 0..3).prop_map(Call::Receive),
        Just(Call::NextIncoming),
        Just(Call::ShowAsked),
        (0..3u32).prop_map(Call::Forget),
    ]
}

#[derive(Clone, Debug)]
enum Arrival {
    Move(u32),
    Key { hwnd: u32, down: bool, key: u64, repeated: bool },
    Press(u32),
    Leave(u32),
    Aim(u32),
    Capture(u32),
    Remove(u64),
    Forget(u32),
}

fn arrival() -> impl Strategy<Value = Arrival> {
    prop_oneof![
        (1..3u32).prop_map(Arrival::Move),
        (1..3u32, any::<bool>(), 0..2u64, any::<bool>()).prop_map(|(hwnd, down, key, repeated)| Arrival::Key { hwnd, down, key, repeated }),
        (1..3u32).prop_map(Arrival::Press),
        (1..3u32).prop_map(Arrival::Leave),
        (1..3u32).prop_map(Arrival::Aim),
        (1..3u32).prop_map(Arrival::Capture),
        (0..8u64).prop_map(Arrival::Remove),
        (1..3u32).prop_map(Arrival::Forget),
    ]
}

fn entry(serial: u64, arrival: &Arrival) -> Option<Queued> {
    let (message, kind) = match *arrival {
        Arrival::Move(hwnd) => (msg(hwnd, WM_MOUSEMOVE, 0, 0), Kind::Mouse { button: None, captured: false }),
        Arrival::Key { hwnd, down, key, repeated } => {
            let lparam = if repeated { 1 << 30 | 1 } else { 1 };
            (msg(hwnd, if down { WM_KEYDOWN } else { WM_KEYUP }, key, lparam), Kind::Key { side: None, down, packet: None })
        }
        Arrival::Press(hwnd) => (msg(hwnd, 0x0201, 0, 0), Kind::Mouse { button: Some((Button::Left, true)), captured: false }),
        Arrival::Leave(hwnd) => (msg(hwnd, 0x02A3, 0, 0), Kind::Leave),
        Arrival::Aim(_) | Arrival::Capture(_) | Arrival::Remove(_) | Arrival::Forget(_) => return None,
    };
    Some(Queued { serial, message, kind, extra: 0 })
}

proptest! {
    #[test]
    fn posted_and_received_things_are_kept_in_order(calls in proptest::collection::vec(call(), 0..24)) {
        let mut queue = empty();
        let (mut posted, mut incoming) = (VecDeque::new(), VecDeque::new());
        let (mut quit, mut quitting, mut shows) = (None, false, false);
        for call in calls {
            match call {
                Call::Post(hwnd) => {
                    queue.post(msg(hwnd, 0x400, 0, 0));
                    posted.push_back(msg(hwnd, 0x400, 0, 0));
                }
                Call::RemovePosted(at) => prop_assert_eq!(queue.remove_posted(at), posted.remove(at)),
                Call::PostQuit(code) => {
                    queue.post_quit(code);
                    quit = Some(code);
                }
                Call::ClearQuit => {
                    queue.clear_quit();
                    quit = None;
                    quitting = true;
                }
                Call::Looked => {
                    queue.looked(None, Instant::from_nanos(1));
                    quitting = false;
                    shows = false;
                }
                Call::Receive(steps) => {
                    incoming.extend(steps.iter().copied());
                    queue.receive(steps);
                }
                Call::NextIncoming => prop_assert_eq!(queue.next_incoming(), incoming.pop_front()),
                Call::ShowAsked => {
                    queue.show_asked();
                    shows = true;
                }
                Call::Forget(hwnd) => {
                    queue.forget_window(hwnd);
                    posted.retain(|message: &Msg| message.hwnd != hwnd);
                }
            }
            prop_assert_eq!(queue.posted(), &posted);
            prop_assert_eq!(queue.quit(), quit);
            prop_assert_eq!(queue.incoming(), &incoming);
            let mut waiting = 0;
            if !posted.is_empty() || quit.is_some() || quitting {
                waiting |= POSTED;
            }
            if !incoming.is_empty() || shows {
                waiting |= QS_SENDMESSAGE;
            }
            prop_assert_eq!(queue.waiting(), waiting);
        }
    }

    #[test]
    fn input_is_merged_aimed_and_forgotten(arrivals in proptest::collection::vec(arrival(), 0..24)) {
        let mut queue = empty();
        let mut model: Vec<Queued> = Vec::new();
        for (serial, arrival) in (0u64..).zip(arrivals) {
            if let Some(queued) = entry(serial, &arrival) {
                queue.push_input(queued);
                let message = queued.message;
                if message.message == WM_MOUSEMOVE && model.last().is_some_and(|last| last.message.message == WM_MOUSEMOVE && last.message.hwnd == message.hwnd) {
                    model.pop();
                }
                let repeats = model.last().is_some_and(|last| {
                    message.message == WM_KEYDOWN && last.message.message == WM_KEYDOWN && last.message.hwnd == message.hwnd && last.message.wparam == message.wparam && message.lparam & (1 << 30) != 0 && last.kind == queued.kind
                });
                match model.last_mut() {
                    Some(last) if repeats => last.message.lparam = crate::keys::repeat(last.message.lparam),
                    _ => model.push(queued),
                }
            }
            match arrival {
                Arrival::Aim(hwnd) => {
                    queue.focus = Held(Some(Hwnd(hwnd)));
                    queue.aim_keys();
                    for queued in &mut model {
                        if matches!(queued.kind, Kind::Key { .. }) {
                            queued.message.hwnd = hwnd;
                        }
                    }
                }
                Arrival::Capture(hwnd) => {
                    queue.aim_buttons(Hwnd(hwnd), Rect { left: 1, top: 1, right: 9, bottom: 9 });
                    for queued in &mut model {
                        if let Kind::Mouse { button: Some(_), captured } = &mut queued.kind
                            && !*captured
                        {
                            *captured = true;
                            queued.message.hwnd = hwnd;
                            queued.message.lparam = 0x0003_0002;
                        }
                    }
                }
                Arrival::Remove(serial) => {
                    queue.remove_input(serial);
                    model.retain(|queued| queued.serial != serial);
                }
                Arrival::Forget(hwnd) => {
                    queue.forget_window(hwnd);
                    model.retain(|queued| queued.message.hwnd != hwnd);
                }
                Arrival::Move(_) | Arrival::Key { .. } | Arrival::Press(_) | Arrival::Leave(_) => {}
            }
            prop_assert_eq!(queue.input().iter().copied().collect::<Vec<_>>(), model.clone());
            let waiting = model.iter().fold(0, |bits, queued| {
                bits | match queued.kind {
                    Kind::Key { .. } => QS_KEY,
                    Kind::Mouse { button: None, .. } => QS_MOUSEMOVE,
                    Kind::Mouse { .. } | Kind::Wheel { .. } => QS_MOUSEBUTTON,
                    Kind::Leave => POSTED,
                    Kind::Raw(_) => crate::changes::QS_RAWINPUT,
                }
            });
            prop_assert_eq!(queue.waiting(), waiting);
        }
    }

    #[test]
    fn queues_follow_a_sorted_map(calls in proptest::collection::vec((0..4u32, 0..3u32), 0..24)) {
        let mut queues: Queues<u8, Held> = Queues::new();
        let mut model = BTreeMap::new();
        for (number, what) in calls {
            let thread = thread_of(number);
            match what {
                0 => {
                    let mut queue = empty();
                    queue.focus = Held(Some(Hwnd(number)));
                    queue.ime_started = number == 2;
                    prop_assert_eq!(queues.insert(thread, queue).is_some(), model.insert(number, (Some(number), number == 2)).is_some());
                }
                1 => prop_assert_eq!(queues.remove(&thread).is_some(), model.remove(&number).is_some()),
                _ => {
                    queues.forget_window(Hwnd(number));
                    for (focus, _) in model.values_mut() {
                        if *focus == Some(number) {
                            *focus = None;
                        }
                    }
                }
            }
            for other in 0..4 {
                let thread = thread_of(other);
                let expected: Option<(Option<u32>, bool)> = model.get(&other).copied();
                prop_assert_eq!(queues.contains(&thread), expected.is_some());
                prop_assert_eq!(queues.get(&thread).map(|queue| (queue.focus.0.map(|hwnd| hwnd.0), queue.ime_started)), expected);
                prop_assert_eq!(queues.get_mut(&thread).is_some(), expected.is_some());
                prop_assert_eq!(queues.any_thread(|found| found == thread), expected.is_some());
            }
            prop_assert_eq!(queues.slots().len(), model.len());
            prop_assert_eq!(queues.ime_started(), model.values().any(|(_, started)| *started));
        }
    }
}
