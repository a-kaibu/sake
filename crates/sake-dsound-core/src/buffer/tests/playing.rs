//! 再生・停止・位置・周波数・錠・形式の方法の性質。

use kome::Instant;
use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_winapi::portable::{WordOut};
use sake_winapi::args::{ComObject, DataLength, Flags, Number, Offset, Reserved};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::{BUFFER, FACADE, OUT, SECOND, memory, objects, plain, view, word};
use crate::buffer::formats::{Primary, described, describes_buffer, initialize, read_wave, restore, set_format};
use crate::buffer::locking::{Lock, unlock};
use crate::buffer::playback::Playback;
use crate::buffer::playing::{Play, SetCurrentPosition, SetFrequency, Stop};
use crate::buffer::{Buffers, buffer};
use crate::object::Object;
use crate::result::{DS_OK, DSERR_ALLOCATED, DSERR_ALREADYINITIALIZED, DSERR_CONTROLUNAVAIL, DSERR_INVALIDCALL, DSERR_PRIOLEVELNEEDED, E_INVALIDARG};
use crate::state::Play as Playing;
use crate::wave::{Pcm, Wave};

/// バッファのメモリの番地。
const DATA: u32 = 0x8000;
/// 形式の置き場。
const FORMAT: u32 = 0x1180;

/// 再生中のバッファ (8000 バイト/秒、メモリつき、出力は開いている)。
fn sounding(bytes: u32, looping: bool) -> BTreeMap<u32, Object> {
    let mut one = plain(0xE0, bytes);
    one.memory = Some((DATA, bytes));
    one.playing = Some(Playing { anchor: Instant::from_nanos(0), base: 0, looping });
    one.output = Some(0);
    objects(one, 0)
}

/// 頼みが無くなるまで進め、頼みと答えを返す。
fn run<O>(all: &mut BTreeMap<u32, Object>, guest: &mut BTreeMap<u32, u8>, nanos: u64, args: O::Args) -> (Vec<Playback>, Answer)
where
    O: for<'a> Operation<State<'a> = Buffers<'a>, Ask = Playback>,
{
    let mut asked = Vec::new();
    let mut step = O::start(view(guest, all, nanos), args).unwrap();
    loop {
        match step {
            Step::Done(answer) => return (asked, answer),
            Step::Ask(ask, next) => {
                asked.push(ask);
                step = O::resume(view(guest, all, nanos), next, ()).unwrap();
            }
        }
    }
}

proptest! {
    #[test]
    fn prop_playing_asks_for_the_output(reserved in 0_u32..2, priority in 0_u32..2, flags in 0_u32..4) {
        let mut all = objects(plain(0, 64), 0);
        let mut guest = memory();
        let args = (ComObject(BUFFER), Reserved(reserved), Number(priority), Flags(flags));
        let (asked, answer) = run::<Play>(&mut all, &mut guest, 5, args);
        if reserved == 0 && priority == 0 && flags <= 1 {
            prop_assert_eq!(answer.value, DS_OK);
            prop_assert_eq!(asked, vec![Playback::Sync(BUFFER), Playback::Started(BUFFER)]);
            prop_assert_eq!(buffer(&all, BUFFER).unwrap().playing.map(|play| play.looping), Some(flags == 1));
        } else {
            prop_assert_eq!(answer.value, E_INVALIDARG);
            prop_assert!(asked.is_empty());
        }
    }

    #[test]
    fn prop_stopping_keeps_the_position(millis in 0_u32..100, looping in any::<bool>()) {
        let mut all = sounding(800, looping);
        let mut guest = memory();
        let nanos = u64::from(millis) * 1_000_000;
        let seen = buffer(&all, BUFFER).unwrap().seen_position(Instant::from_nanos(nanos));
        let (asked, answer) = run::<Stop>(&mut all, &mut guest, nanos, (ComObject(FACADE),));
        prop_assert_eq!(answer.value, DS_OK);
        prop_assert_eq!(asked, vec![Playback::Sync(BUFFER), Playback::Stopped { target: BUFFER, was_playing: true }]);
        let stopped = buffer(&all, BUFFER).unwrap();
        prop_assert!(stopped.playing.is_none());
        prop_assert_eq!(stopped.pos, seen);
    }

    #[test]
    fn prop_seeking_moves_to_the_frame(position in 0_u32..1000, millis in 0_u32..100) {
        let mut all = sounding(800, true);
        let mut guest = memory();
        let nanos = u64::from(millis) * 1_000_000;
        let (asked, answer) = run::<SetCurrentPosition>(&mut all, &mut guest, nanos, (ComObject(BUFFER), Offset(position)));
        let moved = buffer(&all, BUFFER).unwrap();
        if position < 800 {
            prop_assert_eq!(answer.value, DS_OK);
            prop_assert_eq!(moved.pos, position);
            prop_assert_eq!(moved.output, Some(u64::from(position)));
            prop_assert_eq!(moved.position(Instant::from_nanos(nanos)), position);
            prop_assert_eq!(asked.len(), 2);
        } else {
            prop_assert_eq!(answer.value, E_INVALIDARG);
            prop_assert!(asked.is_empty());
        }
    }

    /// 出力を開いていなければ何も変えず、開いていれば移動先のフレームの頭から。
    #[test]
    fn prop_seeking_moves_only_an_open_output(position in 0_u32..1000, open in any::<bool>()) {
        let mut one = plain(0, 1000);
        one.pos = position;
        one.output = open.then_some(7);
        one.seek_output();
        prop_assert_eq!(one.output, open.then_some(u64::from(position)));
    }

    #[test]
    fn prop_a_new_frequency_keeps_the_position(frequency in 0_u32..300_000, millis in 0_u32..100, controllable in any::<bool>()) {
        let mut all = sounding(800, true);
        if !controllable {
            let mut one = plain(0, 800);
            one.memory = Some((DATA, 800));
            all = objects(one, 0);
        }
        let mut guest = memory();
        let nanos = u64::from(millis) * 1_000_000;
        let now = Instant::from_nanos(nanos);
        let before = buffer(&all, BUFFER).unwrap().position(now);
        let (asked, answer) = run::<SetFrequency>(&mut all, &mut guest, nanos, (ComObject(BUFFER), Number(frequency)));
        let tuned = buffer(&all, BUFFER).unwrap();
        if frequency != 0 && !(100..=200_000).contains(&frequency) {
            prop_assert_eq!(answer.value, E_INVALIDARG);
        } else if !controllable {
            prop_assert_eq!(answer.value, DSERR_CONTROLUNAVAIL);
        } else {
            prop_assert_eq!(answer.value, DS_OK);
            prop_assert_eq!(tuned.freq, frequency);
            prop_assert_eq!(tuned.position(now), before);
            let same = frequency == 0 || frequency == 8000;
            prop_assert_eq!(asked.last(), Some(&if same { Playback::Poke(BUFFER) } else { Playback::Reopen(BUFFER) }));
        }
    }

    #[test]
    fn prop_a_lock_splits_at_the_end(offset in 0_u32..64, length in 1_u32..=64) {
        let mut all = sounding(64, true);
        let mut guest = memory();
        let outs = [OUT, OUT + 4, SECOND, SECOND + 4].map(Va::new);
        let [first, second] = [outs[0], outs[2]].map(WordOut::narrow);
        let args = (ComObject(BUFFER), Offset(offset), DataLength(length), first, outs[1], second, outs[3], Flags(0));
        let (asked, answer) = run::<Lock>(&mut all, &mut guest, 0, args);
        prop_assert_eq!(answer.value, DS_OK);
        prop_assert_eq!(asked, vec![Playback::Advance(smallvec::smallvec![BUFFER])]);
        let first = length.min(64_u32.saturating_sub(offset));
        prop_assert_eq!([word(&mut guest, OUT), word(&mut guest, OUT + 4)], [DATA.saturating_add(offset), first]);
        let second = length.saturating_sub(first);
        prop_assert_eq!([word(&mut guest, SECOND), word(&mut guest, SECOND + 4)], [if second == 0 { 0 } else { DATA }, second]);
        let (_, again) = run::<Lock>(&mut all, &mut guest, 0, args);
        prop_assert_eq!(again.value, E_INVALIDARG);
    }

    #[test]
    fn prop_unlocking_frees_the_range(offset in 0_u32..64, length in 1_u32..=32) {
        let mut all = sounding(64, true);
        let mut guest = memory();
        let outs = [OUT, OUT + 4, SECOND, SECOND + 4].map(Va::new);
        let [first, second] = [outs[0], outs[2]].map(WordOut::narrow);
        let args = (ComObject(BUFFER), Offset(offset), DataLength(length), first, outs[1], second, outs[3], Flags(0));
        run::<Lock>(&mut all, &mut guest, 0, args);
        let at = Va::new(word(&mut guest, OUT));
        let rest = Va::new(word(&mut guest, SECOND));
        let free = (ComObject(BUFFER), at, DataLength(0), rest, DataLength(0));
        prop_assert_eq!(unlock(view(&mut guest, &mut all, 0), free).unwrap().value, DS_OK);
        prop_assert!(buffer(&all, BUFFER).unwrap().held.is_empty());
    }

    #[test]
    fn prop_a_primary_lock_needs_write_access(level in 0_u32..4, flags in 0_u32..4) {
        let mut primary = plain(0, 64);
        primary.primary = Some(super::DEVICE);
        let mut all = objects(primary, level);
        let mut guest = memory();
        let outs = [OUT, OUT + 4, SECOND, SECOND + 4].map(Va::new);
        let [first, second] = [outs[0], outs[2]].map(WordOut::narrow);
        let args = (ComObject(BUFFER), Offset(0), DataLength(4), first, outs[1], second, outs[3], Flags(flags));
        let (asked, answer) = run::<Lock>(&mut all, &mut guest, 0, args);
        prop_assert!(asked.is_empty());
        prop_assert_eq!(answer.value, if crate::lock::mode(flags).is_some() { DSERR_PRIOLEVELNEEDED } else { E_INVALIDARG });
        prop_assert_eq!(word(&mut guest, SECOND), 0);
    }

    #[test]
    fn prop_a_wave_is_read_from_memory(rate in 100_u32..200_000, channels in 1_u16..3) {
        let wave = Wave::pcm(Pcm { rate, channels, bits: 16 });
        let mut guest = memory();
        Guest::sole(&mut guest).write(Va::new(FORMAT), &wave.bytes()).unwrap();
        prop_assert_eq!(read_wave(&mut Guest::sole(&mut guest), Va::new(FORMAT)), Ok(wave));
    }

    #[test]
    fn prop_a_description_needs_a_format_and_size(primary in any::<bool>(), bytes in any::<u32>(), wfx in 0_u32..2) {
        let expected = if primary { bytes == 0 && wfx == 0 } else { wfx != 0 && (4..=0x0FFF_FFFF).contains(&bytes) };
        prop_assert_eq!(described(Primary(primary), bytes, Va::new(wfx)), expected);
    }

    #[test]
    fn prop_initialize_checks_the_description(bytes in 0_u32..8, ds in 0_u32..2) {
        let mut all = objects(plain(0, 64), 0);
        let mut guest = memory();
        Guest::sole(&mut guest).write_words(Va::new(OUT), &[36, 0, bytes, 0, FORMAT]).unwrap();
        prop_assert_eq!(describes_buffer(&mut Guest::sole(&mut guest), Va::new(OUT)), Ok(bytes >= 4));
        let answer = initialize(view(&mut guest, &mut all, 0), (ComObject(BUFFER), ComObject(ds), Va::new(OUT))).unwrap();
        prop_assert_eq!(answer.value, if ds != 0 && bytes >= 4 { DSERR_ALREADYINITIALIZED } else { E_INVALIDARG });
        prop_assert_eq!(restore(view(&mut guest, &mut all, 0), (ComObject(BUFFER),)).unwrap().value, DS_OK);
    }

    #[test]
    fn prop_a_primary_format_needs_write_access(level in 0_u32..4, channels in 1_u16..4, primary in any::<bool>()) {
        let mut one = plain(0, 64);
        one.primary = primary.then_some(super::DEVICE);
        let mut all = objects(one, level);
        let mut guest = memory();
        let wave = Wave::pcm(Pcm { rate: 22050, channels, bits: 16 });
        Guest::sole(&mut guest).write(Va::new(FORMAT), &wave.bytes()).unwrap();
        let answer = set_format(view(&mut guest, &mut all, 0), (ComObject(BUFFER), Va::new(FORMAT))).unwrap();
        let expected = if !primary {
            DSERR_INVALIDCALL
        } else if level < 2 {
            DSERR_PRIOLEVELNEEDED
        } else if channels > 2 {
            DSERR_ALLOCATED
        } else {
            DS_OK
        };
        prop_assert_eq!(answer.value, expected);
        prop_assert_eq!(buffer(&all, BUFFER).unwrap().wave == wave, expected == DS_OK);
    }
}
