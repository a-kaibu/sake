//! 装置とバッファを作る方法の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::word::Word;
use super::desc::{Desc, DescShape, desc_shape, desc_shape_at, algorithm_place};
use sake_winapi::portable::{DsBufferDescAt, WordOut};
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation, Step};

use super::buffer::{Request, plan};
use super::duplicate::{DuplicateSoundBuffer, copy_of};
use super::desc::{Algorithm, algorithm_of};
use super::device::DirectSoundCreate;
use super::{Shape, fresh_device, new_buffer};
use crate::com::{Face, Lifecycle};
use crate::device::Devices;
use crate::frame::FrameLen;
use crate::object::{Kind, Object, Stage, Version};
use crate::result::E_INVALIDARG;
use crate::wave::{Pcm, Wave};

/// 装置。
const DEVICE: u32 = 0x10;
/// 二次バッファ。
const BUFFER: u32 = 0x20;
/// 記述の番地。
const DESC: u32 = 0x1000;
/// 出力先。
const OUT: u32 = 0x2000;

fn objects() -> BTreeMap<u32, Object> {
    let shape = Shape { version: Version::Seven, flags: 0, bytes: FrameLen::covering(64, 1).unwrap(), wave: Wave::pcm(Pcm { rate: 8000, channels: 1, bits: 8 }), primary: None, memory: Some((0x5000, 64)), fallback: super::desc::Fallback::Silent };
    let mut objects = BTreeMap::new();
    objects.insert(DEVICE, fresh_device(Version::Seven, Stage::Ready));
    let mut buffer = new_buffer(shape);
    buffer.volume = -100;
    objects.insert(BUFFER, Object { refs: 1, kind: Kind::Buffer(Box::new(buffer)) });
    objects
}

fn memory(words: &[u32]) -> BTreeMap<u32, u8> {
    let bytes = words.iter().flat_map(|word| word.to_le_bytes());
    let mut memory: BTreeMap<u32, u8> = (OUT..).take(4).map(|at| (at, 0)).collect();
    memory.extend((DESC..).zip(bytes));
    memory
}

proptest! {
    #[test]
    fn prop_a_created_device_is_ready(address in 0x100_u32..0x200) {
        let mut memory = memory(&[]);
        let mut objects = BTreeMap::new();
        let started = DirectSoundCreate::<false>::start(Devices { guest: Guest::sole(&mut memory), objects: &mut objects }, (Va::new(0), WordOut::narrow(Va::new(OUT)), ComObject(0))).unwrap();
        let Step::Ask(Lifecycle::New(Face::Device7), next) = started else { return Err(TestCaseError::fail("装置の区画を頼む")) };
        DirectSoundCreate::<false>::resume(Devices { guest: Guest::sole(&mut memory), objects: &mut objects }, next, address).unwrap();
        let ready = matches!(objects.get(&address), Some(Object { refs: 1, kind: Kind::Device(device) }) if device.stage == Stage::Ready);
        prop_assert!(ready);
    }

    #[test]
    fn prop_descriptions_are_planned_or_refused(flags in prop_oneof![Just(0_u32), Just(1_u32)], bytes in 0_u32..32) {
        let mut memory = memory(&[0x14, flags, bytes, 0, 0]);
        let mut objects = objects();
        let mut view = Devices { guest: Guest::sole(&mut memory), objects: &mut objects };
        let planned = plan(&mut view, Request { this: DEVICE, device: DEVICE, desc: DsBufferDescAt::narrow(Va::new(DESC)), out: WordOut::narrow(Va::new(OUT)) }).unwrap();
        // 形式の無い二次と、大きさを持つ一次は断る。
        if flags == 0 || bytes != 0 {
            prop_assert_eq!(planned, Err(E_INVALIDARG));
        } else {
            prop_assert!(planned.is_ok_and(|plan| plan.primary));
        }
    }

    #[test]
    fn prop_a_copy_shares_the_sound(volume in -10_000_i32..0) {
        let mut memory = memory(&[]);
        let mut objects = objects();
        if let Some(Object { kind: Kind::Buffer(buffer), .. }) = objects.get_mut(&BUFFER) {
            buffer.volume = volume;
            buffer.pos = 8;
        }
        let copy = copy_of(&Devices { guest: Guest::sole(&mut memory), objects: &mut objects }, BUFFER).unwrap();
        prop_assert_eq!((copy.volume, copy.pos, copy.memory), (volume, 0, Some((0x5000, 64))));
        let started = DuplicateSoundBuffer::start(Devices { guest: Guest::sole(&mut memory), objects: &mut objects }, (ComObject(DEVICE), ComObject(BUFFER), WordOut::narrow(Va::new(OUT)))).unwrap();
        prop_assert!(matches!(started, Step::Ask(Lifecycle::New(Face::Buffer), _)));
    }

    #[test]
    fn prop_an_unknown_algorithm_is_told_from_the_default(guid in any::<[u8; 16]>()) {
        let known = algorithm_of(&guid);
        prop_assert_eq!(known == Algorithm::Default, guid == [0; 16]);
    }
}

proptest! {
    /// x64 の DSBUFFERDESC は 0x18 と 0x28 の二つの大きさだけを受け、32 ビットは [`desc_shape`] と同じ。
    #[test]
    fn a_wide_description_has_the_two_sizes(size in 0_u32..0x40) {
        for version in [Version::Seven, Version::Eight] {
            prop_assert_eq!(desc_shape_at(version, Word::Narrow, size), desc_shape(version, size));
            let expected = match size {
                0x18 => Desc::Taken(DescShape::Short),
                0x28 => Desc::Taken(DescShape::WithAlgorithm),
                _ => Desc::Unmeasured,
            };
            prop_assert_eq!(desc_shape_at(version, Word::Wide, size), expected);
            // guid3DAlgorithm は lpwfxFormat の直後にある。
            prop_assert_eq!(algorithm_place(Word::Narrow), 16 + 4);
            prop_assert_eq!(algorithm_place(Word::Wide), 16 + 8);
        }
    }
}
