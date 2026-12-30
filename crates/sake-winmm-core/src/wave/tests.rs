//! 開いた装置の関数の性質。装置は 8000Hz・モノラル・16 ビット (毎秒 16000 バイト)。

use std::collections::VecDeque;

use kome::{Instant, ObjectId, SignalMode, SignalSpec, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Handle, Hwnd, WaveOut};
use sake_winapi::portable::{Portable, WaveHeaderAt};
use sake_winapi::word::Word;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation, Step};

use super::control::{BreakLoop, Close, Pause, Playing, Reset, Restart, Waiting};
use super::effects::{Asked, Effect, Notice, WOM_CLOSE, WOM_DONE, advance, arguments, callback, deliver};
use super::header::{DONE, IN_QUEUE, PREPARED};
use super::headers::{UnprepareHeader, Write, wave_out_prepare_header};
use super::open::{Notify, Route};
use super::opened::Wave;
use super::pcm::{Pcm, WaveFormat};
use super::position::GetPosition;
use super::queue::Device;
use crate::testing::Window;
use crate::volume::Loudness;

/// 開いている HWAVEOUT と閉じた HWAVEOUT。
const OPEN: u32 = 0x100;
const CLOSED: u32 = 0x102;
/// WAVEHDR と MMTIME とバッファの番地。
const HEADER: u32 = Window::BASE;
const TIME: u32 = Window::BASE.checked_add(0x40).unwrap();
const DATA: u32 = Window::BASE.checked_add(0x80).unwrap();

struct Setup {
    window: Window,
    waves: BTreeMap<u32, Wave>,
    loudness: Loudness,
    now: Instant,
}

fn ids() -> (ThreadId, ObjectId) {
    let (mut kernel, process, thread) = crate::testing::kernel();
    let wake = kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)).unwrap();
    (thread, wake)
}

fn pcm() -> Pcm {
    Pcm::new(WaveFormat { tag: 1, channels: 1, rate: 8000, avg: 16000, block: 2, bits: 16 }).unwrap()
}

impl Setup {
    fn new(notify: Notify) -> Self {
        let (service, wake) = ids();
        let mut waves = BTreeMap::new();
        for (handle, closed) in [(OPEN, false), (CLOSED, true)] {
            waves.insert(handle, Wave { device: Device::new(pcm()), route: Route::Device, notify, service, wake, calls: VecDeque::new(), closed, width: Word::Narrow });
        }
        Self { window: Window::default(), waves, loudness: Loudness::default(), now: Instant::ZERO }
    }

    fn view(&mut self) -> Playing<'_> {
        Playing { guest: Guest::sole(&mut self.window), waves: &mut self.waves, loudness: &mut self.loudness, now: self.now }
    }

    fn word(&mut self, at: u32) -> u32 {
        Guest::sole(&mut self.window).words::<1>(Va::new(at)).unwrap()[0]
    }

    /// 長さ `len` バイトの WAVEHDR を、フラグ `flags` で置く。
    fn header(&mut self, len: u32, flags: u32) {
        Guest::sole(&mut self.window).write_words(Va::new(HEADER), &[DATA, len, 0, 0, flags, 0]).unwrap();
    }

    fn write(&mut self, len: u32) -> Step<Asked, Waiting> {
        self.header(len, PREPARED);
        Write::start(self.view(), (WaveOut(OPEN), WaveHeaderAt::narrow(Va::new(HEADER)), DataLength(32))).unwrap()
    }

    fn wave(&self) -> &Wave {
        self.waves.get(&OPEN).unwrap()
    }
}

/// 起こすことを集めて、終わりの値を返す。手続きの呼び出しは数えて進む。
fn finish<O>(setup: &mut Setup, mut step: Step<Asked, Waiting>) -> (u32, Vec<Effect>, usize)
where
    O: for<'a> Operation<State<'a> = Playing<'a>, Ask = Asked, Next = Waiting>,
{
    let (mut effects, mut calls) = (Vec::new(), 0);
    loop {
        match step {
            Step::Done(answer) => return (answer.value, effects, calls),
            Step::Ask(asked, next) => {
                match asked {
                    Asked::Effects(more) => effects.extend(more),
                    Asked::Call(_) => calls = calls.checked_add(1).unwrap(),
                }
                step = O::resume(setup.view(), next, ()).unwrap();
            }
        }
    }
}

fn notifies() -> impl Strategy<Value = Notify> {
    prop_oneof![
        Just(Notify::Nothing),
        any::<u32>().prop_map(|handle| Notify::Event(Handle(handle))),
        any::<u32>().prop_map(|hwnd| Notify::Window(Hwnd(hwnd))),
        any::<u32>().prop_map(Notify::Thread),
        (1..u32::MAX, any::<u64>()).prop_map(|(proc_addr, instance)| Notify::Function { proc_addr, instance }),
    ]
}

/// フレーム数。
fn frames() -> impl Strategy<Value = u32> {
    1u32..64
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn prop_each_notify_has_its_effect(notify in notifies(), message in any::<u32>(), handle in any::<u32>(), param in any::<u32>()) {
        let notice = Notice { message, handle, param };
        let expected = match notify {
            Notify::Nothing | Notify::Function { .. } => None,
            Notify::Event(event) => Some(Effect::Event(event)),
            Notify::Thread(number) => Some(Effect::Thread(number, notice)),
            Notify::Window(hwnd) => Some(Effect::Window(hwnd, notice)),
        };
        prop_assert_eq!(deliver(notify, notice), expected);
    }

    #[test]
    fn prop_the_callback_takes_the_notice(proc_addr in any::<u32>(), instance in any::<u64>(), message in any::<u32>(), handle in any::<u32>(), param in any::<u32>()) {
        let notice = Notice { message, handle, param };
        prop_assert_eq!(callback(Notify::Event(Handle(proc_addr)), notice), None);
        let invoke = callback(Notify::Function { proc_addr, instance }, notice).unwrap();
        let [handle, message, param, zero] = [handle, message, param, 0].map(sake_winapi::invoke::Argument::Value);
        let args = vec![handle, message, sake_winapi::invoke::Argument::LongPtr(instance), param, zero];
        prop_assert_eq!(invoke.target, proc_addr);
        prop_assert_eq!(&invoke.args, &args);
        prop_assert_eq!(arguments(notice, instance), args);
    }

    #[test]
    fn prop_advancing_marks_returned_headers_and_plays_their_bytes(frames in frames(), notify in notifies(), byte in any::<u8>()) {
        let mut setup = Setup::new(notify);
        let len = frames.checked_mul(2).unwrap();
        Guest::sole(&mut setup.window).write(Va::new(DATA), &[byte; 128]).unwrap();
        let _ = setup.write(len);
        let now = Instant::from_nanos(1_000_000_000);
        let wave = setup.waves.get_mut(&OPEN).unwrap();
        let (_, effects) = advance(wave, &mut Guest::sole(&mut setup.window), Handle(OPEN), now).unwrap();
        let played: Vec<u8> = effects.iter().filter_map(|effect| match effect { Effect::Play { bytes, .. } => Some(bytes.clone()), Effect::Close { .. } | Effect::Wake(_) | Effect::Event(_) | Effect::Thread(..) | Effect::Window(..) => None }).flatten().collect();
        prop_assert_eq!(played, vec![byte; usize::try_from(len).unwrap()]);
        let flags = setup.word(HEADER.checked_add(16).unwrap());
        prop_assert_eq!(flags & (DONE | IN_QUEUE), DONE);
        let notice = Notice { message: WOM_DONE, handle: OPEN, param: HEADER };
        if let Notify::Function { .. } = notify {
            prop_assert_eq!(setup.wave().calls.front().copied(), Some((WOM_DONE, HEADER)));
            prop_assert!(effects.contains(&Effect::Wake(setup.wave().wake)));
        } else {
            prop_assert_eq!(effects.iter().any(|effect| Some(effect) == deliver(notify, notice).as_ref()), deliver(notify, notice).is_some());
        }
    }

    #[test]
    fn prop_closing_calls_the_function_after_the_effects(notify in notifies()) {
        let mut setup = Setup::new(notify);
        let step = Close::start(setup.view(), (WaveOut(OPEN),)).unwrap();
        let (value, effects, calls) = finish::<Close>(&mut setup, step);
        prop_assert_eq!(value, 0);
        prop_assert!(setup.wave().closed);
        let closes = effects.contains(&Effect::Close { stream: OPEN });
        prop_assert!(closes);
        prop_assert!(effects.contains(&Effect::Wake(setup.wave().wake)));
        prop_assert_eq!(calls, usize::from(matches!(notify, Notify::Function { .. })));
        let notice = Notice { message: WOM_CLOSE, handle: OPEN, param: 0 };
        prop_assert_eq!(effects.iter().any(|effect| Some(effect) == deliver(notify, notice).as_ref()), deliver(notify, notice).is_some());
    }

    #[test]
    fn prop_functions_refuse_an_unopened_device(handle in prop_oneof![Just(CLOSED), Just(0u32), 0x200u32..0x300]) {
        let mut setup = Setup::new(Notify::Nothing);
        let (at, size) = (WaveHeaderAt::narrow(Va::new(HEADER)), DataLength(32));
        let refused = Step::Done(sake_winapi::step::Answer::new(5));
        prop_assert_eq!(Close::start(setup.view(), (WaveOut(handle),)).unwrap(), refused.clone());
        prop_assert_eq!(Pause::start(setup.view(), (WaveOut(handle),)).unwrap(), refused.clone());
        prop_assert_eq!(Restart::start(setup.view(), (WaveOut(handle),)).unwrap(), refused.clone());
        prop_assert_eq!(Reset::start(setup.view(), (WaveOut(handle),)).unwrap(), refused.clone());
        prop_assert_eq!(BreakLoop::start(setup.view(), (WaveOut(handle),)).unwrap(), refused.clone());
        prop_assert_eq!(Write::start(setup.view(), (WaveOut(handle), at, size)).unwrap(), refused.clone());
        prop_assert_eq!(UnprepareHeader::start(setup.view(), (WaveOut(handle), at, size)).unwrap(), refused.clone());
        prop_assert_eq!(GetPosition::start(setup.view(), (WaveOut(handle), Va::new(TIME), DataLength(12))).unwrap(), refused);
        prop_assert_eq!(wave_out_prepare_header(setup.view(), (WaveOut(handle), at, size)).unwrap().value, 5);
        prop_assert!(setup.window.written().is_empty());
    }

    #[test]
    fn prop_control_functions_answer_and_wake(frames in frames()) {
        let mut setup = Setup::new(Notify::Nothing);
        let _ = setup.write(frames.checked_mul(2).unwrap());
        let step = Pause::start(setup.view(), (WaveOut(OPEN),)).unwrap();
        let (value, effects, _) = finish::<Pause>(&mut setup, step);
        prop_assert_eq!(value, 0);
        prop_assert_eq!(effects.last(), Some(&Effect::Wake(setup.wave().wake)));
        let step = Restart::start(setup.view(), (WaveOut(OPEN),)).unwrap();
        prop_assert_eq!(finish::<Restart>(&mut setup, step).0, 0);
        let step = BreakLoop::start(setup.view(), (WaveOut(OPEN),)).unwrap();
        prop_assert_eq!(finish::<BreakLoop>(&mut setup, step).0, 0);
        let step = Close::start(setup.view(), (WaveOut(OPEN),)).unwrap();
        prop_assert_eq!(finish::<Close>(&mut setup, step).0, 33);
    }

    #[test]
    fn prop_reset_returns_every_queued_buffer(frames in frames()) {
        let mut setup = Setup::new(Notify::Thread(7));
        let _ = setup.write(frames.checked_mul(2).unwrap());
        let step = Reset::start(setup.view(), (WaveOut(OPEN),)).unwrap();
        let (value, effects, _) = finish::<Reset>(&mut setup, step);
        prop_assert_eq!(value, 0);
        prop_assert!(!setup.wave().device.busy());
        prop_assert_eq!(setup.word(HEADER.checked_add(16).unwrap()) & (DONE | IN_QUEUE), DONE);
        let posted = effects.contains(&Effect::Thread(7, Notice { message: WOM_DONE, handle: OPEN, param: HEADER }));
        prop_assert!(posted);
    }

    #[test]
    fn prop_preparing_and_unpreparing_flip_the_prepared_flag(flags in 0u32..4) {
        let flags = flags & DONE;
        let mut setup = Setup::new(Notify::Nothing);
        setup.header(64, flags);
        let args = (WaveOut(OPEN), WaveHeaderAt::narrow(Va::new(HEADER)), DataLength(32));
        prop_assert_eq!(wave_out_prepare_header(setup.view(), args).unwrap().value, 0);
        prop_assert_eq!(setup.word(HEADER.checked_add(16).unwrap()), flags | PREPARED);
        let step = UnprepareHeader::start(setup.view(), args).unwrap();
        prop_assert_eq!(finish::<UnprepareHeader>(&mut setup, step).0, 0);
        prop_assert_eq!(setup.word(HEADER.checked_add(16).unwrap()), flags);
    }

    #[test]
    fn prop_writing_queues_prepared_buffers(frames in frames()) {
        let mut setup = Setup::new(Notify::Nothing);
        setup.header(frames.checked_mul(2).unwrap(), 0);
        let args = (WaveOut(OPEN), WaveHeaderAt::narrow(Va::new(HEADER)), DataLength(32));
        prop_assert_eq!(Write::start(setup.view(), args).unwrap(), Step::Done(sake_winapi::step::Answer::new(34)));
        let step = setup.write(frames.checked_mul(2).unwrap());
        let (value, effects, _) = finish::<Write>(&mut setup, step);
        prop_assert_eq!(value, 0);
        prop_assert!(setup.wave().device.queued(HEADER));
        prop_assert_eq!(setup.word(HEADER.checked_add(16).unwrap()) & IN_QUEUE, IN_QUEUE);
        prop_assert_eq!(effects.last(), Some(&Effect::Wake(setup.wave().wake)));
    }

    #[test]
    fn prop_the_position_is_what_the_device_played(frames in 1u32..2000, millis in 0u64..300) {
        let mut setup = Setup::new(Notify::Nothing);
        let len = frames.checked_mul(2).unwrap();
        let _ = setup.write(len);
        setup.now = Instant::from_nanos(millis.checked_mul(1_000_000).unwrap());
        Guest::sole(&mut setup.window).write_words(Va::new(TIME), &[4]).unwrap();
        let step = GetPosition::start(setup.view(), (WaveOut(OPEN), Va::new(TIME), DataLength(12))).unwrap();
        prop_assert_eq!(finish::<GetPosition>(&mut setup, step).0, 0);
        prop_assert_eq!(setup.word(TIME), 4);
        prop_assert_eq!(u64::from(setup.word(TIME.checked_add(4).unwrap())), u64::from(len).min(millis.checked_mul(16).unwrap()));
    }
}

proptest! {
    #[test]
    fn prop_the_wide_header_keeps_its_flags_behind_the_pointers(flags in 0u32..2) {
        let mut setup = Setup::new(Notify::Nothing);
        let wave = setup.waves.get_mut(&OPEN).unwrap();
        wave.width = Word::Wide;
        Guest::sole(&mut setup.window).write_words(Va::new(HEADER), &[DATA, 0, 64, 0, 0, 0, flags, 0, 0, 0, 0, 0]).unwrap();
        let header = WaveHeaderAt::from_slot(u64::from(HEADER), Word::Wide).unwrap();
        prop_assert_eq!(wave_out_prepare_header(setup.view(), (WaveOut(OPEN), header, DataLength(48))).unwrap().value, 0);
        prop_assert_eq!(setup.word(HEADER.checked_add(24).unwrap()), flags | PREPARED);
    }
}
