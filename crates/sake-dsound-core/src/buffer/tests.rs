//! バッファの方法と状態の性質。

mod playing;

use kome::Instant;
use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation, Step};

use super::controls::{SetPan, SetVolume, get_frequency, get_pan, get_volume};
use super::queries::{get_caps, get_current_position, get_format, get_status};
use super::{Buffers, buffer, coop_level, resolve};
use crate::access::{Control, controllable, primary_access};
use crate::cases::DsoundCase;
use crate::frame::FrameLen;
use crate::object::{Kind, Object, Stage, Version};
use crate::result::{DS_OK, DSERR_CONTROLUNAVAIL, E_INVALIDARG};
use crate::state::{Buffer, Device, Play};
use crate::wave::{Pcm, Wave};
use crate::bytes::{u16_at, u32_at};
use crate::lock;

/// バッファのオブジェクト。
const BUFFER: u32 = 0x10;
/// その IUnknown の facade。
const FACADE: u32 = 0x20;
/// 装置。
const DEVICE: u32 = 0x30;
/// 出力先。
const OUT: u32 = 0x1000;
/// 二つめの出力先。
const SECOND: u32 = 0x1100;

/// 8000 Hz・1 チャンネル・8 ビットの、`bytes` バイトのバッファ。
fn plain(flags: u32, bytes: u32) -> Buffer {
    Buffer {
        version: Version::Seven,
        primary: None,
        flags,
        bytes: FrameLen::covering(bytes, 1).unwrap(),
        wave: Wave::pcm(Pcm { rate: 8000, channels: 1, bits: 8 }),
        memory: None,
        fallback: crate::creation::desc::Fallback::Silent,
        volume: -100,
        pan: 200,
        freq: 0,
        playing: None,
        output: None,
        pos: 0,
        notifications: Vec::new(),
        notify_cursor: 0,
        notify_total: 0,
        notify_scan_time: Instant::from_nanos(0),
        notify_was_playing: false,
        notify_looping: false,
        notify_object: None,
        notify_hold: false,
        notify_service: None,
        held: Vec::new(),
    }
}

fn objects(buffer: Buffer, level: u32) -> BTreeMap<u32, Object> {
    let device = Device { version: Version::Seven, stage: Stage::Ready, coop_level: level, coop_hwnd: 0, primary_kept: None };
    let mut objects = BTreeMap::new();
    for (at, kind) in [(BUFFER, Kind::Buffer(Box::new(buffer))), (FACADE, Kind::BufferUnknown { buffer: BUFFER }), (DEVICE, Kind::Device(device))] {
        objects.insert(at, Object { refs: 1, kind });
    }
    objects
}

fn memory() -> BTreeMap<u32, u8> {
    (OUT..).take(512).map(|at| (at, 0xCC)).collect()
}

fn view<'a>(memory: &'a mut BTreeMap<u32, u8>, objects: &'a mut BTreeMap<u32, Object>, nanos: u64) -> Buffers<'a> {
    Buffers { guest: Guest::sole(memory), objects, now: Instant::from_nanos(nanos), cursor_locked: Box::leak(Box::default()) }
}

fn word(memory: &mut BTreeMap<u32, u8>, at: u32) -> u32 {
    let [word] = Guest::sole(memory).words(Va::new(at)).unwrap();
    word
}

proptest! {
    /// facade を通した答えは、本体の答えと同じ。
    #[test]
    fn prop_a_facade_answers_like_its_buffer(flags in any::<u32>()) {
        let mut all = objects(plain(flags, 64), 0);
        prop_assert_eq!(resolve(&all, FACADE), Ok(BUFFER));
        prop_assert_eq!(buffer(&all, FACADE).map(|found| found.flags), Ok(flags));
        let mut own = memory();
        let mut through = memory();
        let own_answer = get_volume(view(&mut own, &mut all, 0), (ComObject(BUFFER), Va::new(OUT)));
        let facade_answer = get_volume(view(&mut through, &mut all, 0), (ComObject(FACADE), Va::new(OUT)));
        prop_assert_eq!(own_answer, facade_answer);
        prop_assert_eq!(own, through);
    }

    #[test]
    fn prop_only_buffers_answer(this in any::<u32>(), value in any::<u32>()) {
        prop_assume!(this != BUFFER && this != FACADE);
        let mut all = objects(plain(0xE0, 64), 0);
        let mut memory = memory();
        let case = if this == DEVICE { DsoundCase::NotSoundBuffer } else { DsoundCase::NotDirectSoundObject };
        prop_assert_eq!(buffer(&all, this).map(|_| ()), Err(Halt::Refused(case.into())));
        let level = SetVolume::start(view(&mut memory, &mut all, 0), (ComObject(this), Number(0)));
        prop_assert!(level.is_err());
        let pan = SetPan::start(view(&mut memory, &mut all, 0), (ComObject(this), Number(value % 10001)));
        prop_assert!(pan.is_err());
    }

    #[test]
    fn prop_controls_are_read_back(flags in any::<u32>()) {
        let mut all = objects(plain(flags, 64), 0);
        let cases = [(Control::Volume, -100_i32), (Control::Pan, 200), (Control::Frequency, 8000)];
        for (control, expected) in cases {
            let get = match control {
                Control::Volume => get_volume,
                Control::Pan => get_pan,
                Control::Frequency => get_frequency,
            };
            let mut memory = memory();
            let answer = get(view(&mut memory, &mut all, 0), (ComObject(BUFFER), Va::new(OUT))).unwrap();
            let allowed = controllable(flags, control);
            prop_assert_eq!(answer.value, if allowed { DS_OK } else { DSERR_CONTROLUNAVAIL });
            prop_assert_eq!(word(&mut memory, OUT), if allowed { u32::from_le_bytes(expected.to_le_bytes()) } else { 0xCCCC_CCCC });
            let null = get(view(&mut memory, &mut all, 0), (ComObject(BUFFER), Va::new(0))).unwrap();
            prop_assert_eq!(null.value, E_INVALIDARG);
        }
    }

    #[test]
    fn prop_levels_are_stored_after_the_output_advances(flags in any::<u32>(), value in -12000_i32..12000, pan in any::<bool>()) {
        let mut all = objects(plain(flags, 64), 0);
        let mut memory = memory();
        let args = (ComObject(FACADE), Number(u32::from_le_bytes(value.to_le_bytes())));
        let step = if pan {
            SetPan::start(view(&mut memory, &mut all, 0), args)
        } else {
            SetVolume::start(view(&mut memory, &mut all, 0), args)
        };
        let in_range = if pan { (-10000..=10000).contains(&value) } else { (-10000..=0).contains(&value) };
        let control = if pan { Control::Pan } else { Control::Volume };
        match step.unwrap() {
            Step::Done(answer) => {
                prop_assert!(!in_range || !controllable(flags, control));
                prop_assert_eq!(answer.value, if in_range { DSERR_CONTROLUNAVAIL } else { E_INVALIDARG });
            }
            Step::Ask(advance, change) => {
                prop_assert_eq!(advance, crate::buffer::playback::Playback::Advance(smallvec::smallvec![BUFFER]));
                let resumed = if pan {
                    SetPan::resume(view(&mut memory, &mut all, 0), change, ())
                } else {
                    SetVolume::resume(view(&mut memory, &mut all, 0), change, ())
                };
                prop_assert!(matches!(resumed, Ok(Step::Done(answer)) if answer.value == DS_OK));
                let changed = buffer(&all, BUFFER).unwrap();
                prop_assert_eq!(if pan { changed.pan } else { changed.volume }, value);
            }
        }
    }

    /// 尋ねる方法は、バッファの大きさ・位置・状態を時計の通りに書く。
    #[test]
    fn prop_the_queries_report_the_buffer(flags in any::<u32>(), bytes in 100_u32..100_000, millis in 0_u32..20_000, looping in any::<bool>()) {
        let mut playing = plain(flags, bytes);
        playing.playing = Some(Play { anchor: Instant::from_nanos(0), base: 0, looping });
        let nanos = u64::from(millis) * 1_000_000;
        let now = Instant::from_nanos(nanos);
        let (position, write, on) = (playing.seen_position(now), playing.write_position(now), playing.is_playing(now));
        prop_assert!(position < bytes && write < bytes);
        prop_assert_eq!(on, looping || u64::from(millis) * 8 < u64::from(bytes));
        prop_assert_eq!(playing.position(now) <= bytes, true);
        let mut all = objects(playing, 0);
        let mut memory = memory();
        prop_assert_eq!(get_current_position(view(&mut memory, &mut all, nanos), (ComObject(BUFFER), Va::new(OUT), Va::new(SECOND))).unwrap().value, DS_OK);
        prop_assert_eq!(word(&mut memory, OUT), position);
        prop_assert_eq!(word(&mut memory, SECOND), write);
        prop_assert_eq!(get_status(view(&mut memory, &mut all, nanos), (ComObject(BUFFER), Va::new(OUT))).unwrap().value, DS_OK);
        prop_assert_eq!(word(&mut memory, OUT), u32::from(on) | if on && looping { 4 } else { 0 });
        Guest::sole(&mut memory).write_words(Va::new(OUT), &[20]).unwrap();
        prop_assert_eq!(get_caps(view(&mut memory, &mut all, nanos), (ComObject(BUFFER), Va::new(OUT))).unwrap().value, DS_OK);
        let caps: [u32; 3] = Guest::sole(&mut memory).words(Va::new(OUT)).unwrap();
        prop_assert_eq!(caps, [20, crate::caps::caps_flags(flags), bytes]);
    }

    #[test]
    fn prop_a_primary_position_needs_write_access(level in 0_u32..6, keep_device in any::<bool>()) {
        let mut primary = plain(0, 64);
        primary.primary = Some(DEVICE);
        let mut all = objects(primary, level);
        if !keep_device {
            all.remove(&DEVICE);
        }
        let mut memory = memory();
        let answer = get_current_position(view(&mut memory, &mut all, 0), (ComObject(BUFFER), Va::new(OUT), Va::new(0)));
        if keep_device {
            let expected = primary_access(level).map_or(DS_OK, |access| access.lock);
            prop_assert_eq!(answer.unwrap().value, expected);
            prop_assert_eq!(word(&mut memory, OUT) == 0, expected == DS_OK);
        } else {
            prop_assert_eq!(coop_level(&all, DEVICE), Err(Halt::Refused(DsoundCase::PrimaryOutlivesDevice.into())));
            prop_assert!(answer.is_err());
        }
    }

    #[test]
    fn prop_the_format_is_copied_out_when_it_fits(size in 0_u32..40) {
        let mut all = objects(plain(0, 64), 0);
        let mut memory = memory();
        let answer = get_format(view(&mut memory, &mut all, 0), (ComObject(BUFFER), Va::new(OUT), DataLength(size), Va::new(SECOND))).unwrap();
        prop_assert_eq!(answer.value, if size >= 18 { DS_OK } else { E_INVALIDARG });
        prop_assert_eq!(word(&mut memory, SECOND), if size >= 18 { 18 } else { 0xCCCC_CCCC });
    }

    /// 欄は小さい端で読み、足りなければ 0。
    #[test]
    fn prop_fields_are_read_little_endian(bytes in proptest::collection::vec(0u8.., 0..12), at in 0_usize..14) {
        let tail = bytes.get(at..).unwrap_or(&[]);
        prop_assert_eq!(u16_at(&bytes, at), tail.first_chunk::<2>().map_or(0, |chunk| u16::from_le_bytes(*chunk)));
        prop_assert_eq!(u32_at(&bytes, at), tail.first_chunk::<4>().map_or(0, |chunk| u32::from_le_bytes(*chunk)));
    }

    /// 同じメモリのバッファの錠だけが見える。ループは再生中の設定で決まる。
    #[test]
    fn prop_a_buffer_shows_its_locks_and_loop(memory in proptest::option::of((0_u32..4, 0_u32..4)), other in proptest::option::of((0_u32..4, 0_u32..4)), looping in proptest::option::of(any::<bool>())) {
        let mut held = plain(0, 64);
        held.memory = memory;
        held.playing = looping.map(|looping| Play { anchor: Instant::from_nanos(0), base: 0, looping });
        prop_assert_eq!(held.is_looping(), looping == Some(true));
        let taken = held.hold(&[], lock::Held { at: 0x100, len: 4 });
        prop_assert!(taken);
        let kind = Kind::Buffer(Box::new(held));
        prop_assert_eq!(kind.held_on(other).len(), usize::from(memory == other));
    }
}
