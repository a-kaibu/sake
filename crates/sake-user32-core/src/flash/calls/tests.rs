//! 点滅の関数の呼び出しの列の性質。ゲストのメモリは番地からバイトへの表、ウィンドウは番号からスレッドへの表。

mod clock;

use core::num::NonZeroU32;

use kome::{Instant, InstanceId, ProcessId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Hwnd, Lresult};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::FlashInfoIn;
use sake_winapi::step::{Answer, Operation, Step};

use super::{FlashWindow, FlashWindowEx, Flasher, Flashes};
use crate::flash::{Asked, Call, Seen, State, asked, plain, start, stop, tick};
use crate::send::Windows;

/// 番号からスレッドへの表。
struct Owned(BTreeMap<Hwnd, ThreadId>);

impl Windows for Owned {
    fn thread_of(&self, hwnd: Hwnd) -> Option<ThreadId> {
        self.0.get(&hwnd).copied()
    }
}

fn thread(slot: u32) -> ThreadId {
    ThreadId::saved(slot, NonZeroU32::MIN, InstanceId::new(1))
}

/// 関数の借りる状態。
fn view<'a>(flashes: &'a mut Flashes, windows: &'a Owned, (active, now): (Option<Hwnd>, u64), memory: &'a mut BTreeMap<u32, u8>) -> Flasher<'a> {
    Flasher { flashes, windows, active, now: Instant::from_nanos(now), guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

/// FLASHWINFO の番地。
const INFO: u32 = 0x5000;

/// 一つの出来事。
#[derive(Clone, Copy, Debug)]
enum Act {
    Plain { hwnd: u32, invert: bool },
    Asked { hwnd: u32, flags: u32, count: u32, size: u32, mapped: bool },
    Beat,
    Forget { hwnd: u32 },
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (1..5u32, any::<bool>()).prop_map(|(hwnd, invert)| Act::Plain { hwnd, invert }),
        (1..5u32, 0..17u32, 0..3u32, prop_oneof![9 => Just(20u32), 1 => any::<u32>()], prop::bool::weighted(0.9)).prop_map(|(hwnd, flags, count, size, mapped)| Act::Asked { hwnd, flags, count, size, mapped }),
        Just(Act::Beat),
        (1..5u32).prop_map(|hwnd| Act::Forget { hwnd }),
    ]
}

proptest! {
    /// どの列でも、関数はウィンドウごとの規則を一つずつ進めたのと同じに答え、描く枠があるときだけ一度送ってから答える。
    #[test]
    fn every_sequence_follows_the_rule_of_each_window(acts in prop::collection::vec(act(), 0..40), active in 1..5u32) {
        let windows = Owned((1..4u32).map(|hwnd| (Hwnd(hwnd), thread(1))).collect());
        let (mut flashes, mut rule) = (Flashes::default(), BTreeMap::<u32, State>::new());
        let mut now = 0u64;
        for act in acts {
            now = now.saturating_add(1_000_000_000);
            let state = |hwnd: u32, rule: &BTreeMap<u32, State>| rule.get(&hwnd).copied().unwrap_or_default();
            let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
            let (got, want, hwnd) = match act {
                Act::Plain { hwnd, invert } => {
                    let view = view(&mut flashes, &windows, (Some(Hwnd(active)), now), &mut memory);
                    let want = if hwnd < 4 { Ok(plain(state(hwnd, &rule), Call { invert, active: active == hwnd })) } else { Err(WinError::INVALID_PARAMETER) };
                    (FlashWindow::start(view, (Hwnd(hwnd), Flags(u32::from(invert)))), want, hwnd)
                }
                Act::Asked { hwnd, flags, count, size, mapped } => {
                    if mapped {
                        memory = [size, hwnd, flags, count, 0].iter().flat_map(|word| word.to_le_bytes()).zip(INFO..).map(|(byte, at)| (at, byte)).collect();
                    }
                    let view = view(&mut flashes, &windows, (Some(Hwnd(active)), now), &mut memory);
                    let was = state(hwnd, &rule);
                    let want = match asked(flags) {
                        _ if !mapped => Err(WinError::of_buffer(sake_winapi::guest::MemFault { addr: INFO, access: sake_winapi::guest::Access::Read, cause: sake_winapi::guest::Cause::NotPresent }, Side::Out)),
                        Some(Asked::Stop) if size == 20 && hwnd < 4 => Ok(stop(was, active == hwnd)),
                        Some(Asked::Flash(wants)) if size == 20 && hwnd < 4 => Ok(start(was, wants, count, active == hwnd)),
                        None | Some(Asked::Stop | Asked::Flash(_)) => Err(WinError::INVALID_PARAMETER),
                    };
                    (FlashWindowEx::start(view, (FlashInfoIn::narrow(Va::new(INFO)),)), want, hwnd)
                }
                Act::Beat => {
                    // 一度に一つずつ、どれかの点滅を打つ。
                    let running = rule.iter().filter(|(_, state)| state.run.is_some()).count();
                    let seen = |hwnd: Hwnd| Seen { active: hwnd == Hwnd(active), foreground: true };
                    prop_assert_eq!(flashes.beat(thread(2), &windows, Instant::from_nanos(now), seen), None);
                    let beaten = flashes.beat(thread(1), &windows, Instant::from_nanos(now), seen);
                    prop_assert_eq!(beaten.is_some(), running > 0);
                    if let Some((hwnd, draws)) = beaten {
                        let step = tick(state(hwnd.0, &rule), seen(hwnd));
                        prop_assert_eq!(draws, step.draws);
                        rule.insert(hwnd.0, step.next);
                    }
                    continue;
                }
                Act::Forget { hwnd } => {
                    flashes.forget(Hwnd(hwnd));
                    rule.remove(&hwnd);
                    continue;
                }
            };
            match (got.expect("止まらない"), want) {
                (Step::Done(answer), Err(error)) => prop_assert_eq!(answer, Answer::fail(error, 0)),
                (Step::Done(answer), Ok(step)) => {
                    prop_assert_eq!((answer.error, answer.value != 0, None), (None, step.returns, step.draws));
                    rule.insert(hwnd, step.next);
                }
                (Step::Ask(send, next), Ok(step)) => {
                    prop_assert_eq!((send.hwnd.0, send.message.0, Some(send.wparam.0 != 0), send.lparam.0), (hwnd, 0x86, step.draws, 0));
                    let view = view(&mut flashes, &windows, (None, now), &mut memory);
                    let done = FlashWindow::resume(view, next, Lresult(7));
                    prop_assert_eq!(done, Ok(Step::Done(next)));
                    prop_assert_eq!(next.value != 0, step.returns);
                    rule.insert(hwnd, step.next);
                }
                (Step::Ask(send, _), Err(_)) => prop_assert!(false, "断るのに送った: {:?}", send),
            }
            for hwnd in 1..5u32 {
                prop_assert_eq!(flashes.state(Hwnd(hwnd)), state(hwnd, &rule));
            }
        }
    }
}
