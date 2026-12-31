use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_cpu::sse::Mxcsr;
use sake_float::Floats;
use sake_winapi::word::Word;

use super::build::Build;
use super::{Arguments, Memory, Setup, Stop, calculate};

const HANDLE: u32 = 0x100;
const LISTENER: u32 = 0x200;
const EMITTER: u32 = 0x300;
const SETTINGS: u32 = 0x400;
const MATRIX: u32 = 0x1000;
const DELAYS: u32 = 0x2000;

/// 語の表。`left` 回より後の読み書きは失敗する。
struct Words {
    words: BTreeMap<u32, u32>,
    written: Vec<u32>,
    left: usize,
}

impl Words {
    fn spend(&mut self) -> Result<(), ()> {
        self.left = self.left.checked_sub(1).ok_or(())?;
        Ok(())
    }
}

impl Memory for Words {
    type Fault = ();

    fn read<const N: usize>(&mut self, at: u32) -> Result<[u32; N], ()> {
        self.spend()?;
        let mut words = [0; N];
        for (word, at) in words.iter_mut().zip((at..).step_by(4)) {
            *word = self.words.get(&at).copied().ok_or(())?;
        }
        Ok(words)
    }

    fn write(&mut self, at: u32, word: u32) -> Result<(), ()> {
        self.spend()?;
        self.words.insert(at, word);
        self.written.push(at);
        Ok(())
    }
}

/// ステレオの聴き手と、一つのチャンネルの音源。
fn scene(position: [f32; 3], channels: u32) -> Words {
    let mut words = BTreeMap::new();
    let mut put = |at: u32, values: &[u32]| words.extend((at..).step_by(4).zip(values.iter().copied()));
    put(HANDLE, &Setup { mask: 3, speed: 343.5_f32.to_bits() }.handle());
    let one = 1.0_f32.to_bits();
    put(LISTENER, &[0, 0, one, 0, one, 0, 0, 0, 0, 0, 0, 0, 0]);
    put(EMITTER, &[0, 0, 0, one, 0, one, 0]);
    put(EMITTER + 28, &position.map(f32::to_bits));
    put(EMITTER + 40, &[0, 0, 0]);
    put(EMITTER + 0x34, &[0, 0, channels, 0, DELAYS, 0, 0, 0, 0, 0, one, one]);
    put(SETTINGS, &[MATRIX, DELAYS, channels, 2]);
    put(SETTINGS + 16, &[0; 9]);
    put(MATRIX, &[0; 16]);
    put(DELAYS, &[0; 8]);
    Words { words, written: Vec::new(), left: usize::MAX }
}

/// 旗 `flags` が書いてよい番地。
fn allowed(flags: u32, at: u32) -> bool {
    let field = |offset: u32| at == SETTINGS.wrapping_add(offset);
    field(0x24)
        || (flags & 1 != 0 && (MATRIX..MATRIX + 64).contains(&at))
        || (flags & 2 != 0 && (DELAYS..DELAYS + 8).contains(&at))
        || (flags & 4 != 0 && field(0x10))
        || (flags & 8 != 0 && field(0x14))
        || (flags & 0x10 != 0 && field(0x18))
        || (flags & 0x20 != 0 && (field(0x1C) || field(0x28) || field(0x2C)))
        || (flags & 0x40 != 0 && field(0x20))
}

/// 電源投入の後の丸め方と制御語。
fn floats() -> Floats {
    Floats::new(Mxcsr::INIT.mode(), 0x037F)
}

fn arguments(flags: u32) -> Arguments {
    Arguments { handle: HANDLE, listener: LISTENER, emitter: EMITTER, flags, settings: SETTINGS, width: Word::Narrow }
}

fn build(sse2: bool) -> Build {
    if sse2 { Build::Sse2 } else { Build::X87 }
}

proptest! {
    #[test]
    fn prop_the_wide_redirect_without_a_low_speaker_writes_far(x in -100.0_f32..100.0, z in -100.0_f32..100.0) {
        let mut memory = scene([x, 0.0, z], 1);
        let asked = Arguments { width: Word::Wide, ..arguments(0x20001) };
        let (done, _) = calculate(&mut memory, Build::Sse2, floats(), asked);
        prop_assert!(matches!(done, Err(Stop::Outside(_))));
    }

    #[test]
    fn only_the_asked_fields_are_written(x in -100.0_f32..100.0, y in -100.0_f32..100.0, z in -100.0_f32..100.0, flags in 0_u32..0x80, sse2: bool) {
        let mut memory = scene([x, y, z], 1);
        let (done, _) = calculate(&mut memory, build(sse2), floats(), arguments(flags));
        prop_assert!(done.is_ok());
        prop_assert!(memory.written.iter().all(|at| allowed(flags, *at)), "{:x?}", memory.written);
    }

    #[test]
    fn a_fault_stops_the_calculation(x in -100.0_f32..100.0, z in -100.0_f32..100.0, flags in 0_u32..0x80, sse2: bool, left in 0_usize..40) {
        let mut memory = scene([x, 0.0, z], 1);
        let (whole, _) = calculate(&mut memory, build(sse2), floats(), arguments(flags));
        prop_assert!(whole.is_ok());
        let needed = usize::MAX.wrapping_sub(memory.left);
        let mut cut = scene([x, 0.0, z], 1);
        cut.left = left;
        let (done, _) = calculate(&mut cut, build(sse2), floats(), arguments(flags));
        prop_assert_eq!(done, if left < needed { Err(Stop::Memory(())) } else { Ok(()) });
        prop_assert!(memory.written.starts_with(&cut.written));
    }

    #[test]
    fn a_handle_keeps_the_mask_and_counts_its_speakers(mask: u32, speed: u32) {
        let [kept, count, _, at, below] = Setup { mask, speed }.handle();
        prop_assert_eq!(kept, mask);
        prop_assert_eq!(count, mask.count_ones().max(1));
        prop_assert_eq!(at, speed);
        prop_assert_eq!(below, speed.wrapping_sub(1));
    }
}
