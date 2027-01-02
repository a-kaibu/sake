//! プロセスを調べる関数を、偽の状態で。

use kome::ProcessId;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::Halt;

use super::*;
use crate::handles::{Object, ThreadRef};
use crate::thread::access::{CURRENT_PROCESS, QUERY_ANY};
use crate::thread::affinity::Mask;

const PATH: &str = r"C:\a.exe";

struct Fake {
    objects: BTreeMap<u32, Object>,
    memory: BTreeMap<u32, u8>,
    limits: Limits,
    mask: Mask,
}

impl Fake {
    fn new() -> Self {
        let mask = Mask::of(crate::thread::affinity::PROCESSORS).expect("全ての CPU");
        Self { mask, objects: BTreeMap::new(), memory: (0x1000..0x1100).map(|at| (at, 0xCC)).collect(), limits: Limits::default() }
    }

    fn word(&self, at: u32) -> u32 {
        u32::from_le_bytes([0, 1, 2, 3].map(|step: u32| self.memory.get(&at.wrapping_add(step)).copied().unwrap_or(0)))
    }

    fn put(&mut self, at: u32, value: u32) {
        for (step, byte) in (0u32..).zip(value.to_le_bytes()) {
            self.memory.insert(at.wrapping_add(step), byte);
        }
    }
}

impl Processes for Fake {
    fn object(&self, handle: Handle) -> Option<Object> {
        self.objects.get(&handle.0).copied()
    }

    fn own(&self) -> ProcessId {
        ProcessId::saved(1, std::num::NonZeroU32::MIN, kome::InstanceId::new(1))
    }

    fn exit_code(&self, _: ProcessId) -> Result<Option<u32>, Halt> {
        Ok(None)
    }

    fn affinity(&self, _: ProcessId) -> Result<Mask, Halt> {
        Ok(self.mask)
    }

    fn confine(&mut self, _: ProcessId, _: Mask) -> Result<(), Halt> {
        Ok(())
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }
}

impl Inspected for Fake {
    fn caller(&self) -> Result<u32, Halt> {
        Ok(8)
    }

    fn image(&self, _: ProcessId) -> Option<(&str, &[u8])> {
        Some((PATH, PATH.as_bytes()))
    }

    fn limits(&self, _: ProcessId) -> Option<Limits> {
        Some(self.limits)
    }

    fn set_limits(&mut self, _: ProcessId, limits: Limits) -> bool {
        self.limits = limits;
        true
    }

    fn pid(&self) -> u32 {
        4
    }

    fn pid_of_thread(&self, thread: u32) -> Option<u32> {
        (thread == 8).then_some(4)
    }

    fn pid_of(&self, _: ProcessId) -> Option<u32> {
        None
    }
}

const fn word(at: u32) -> WordOut {
    WordOut::narrow(Va::new(at))
}

#[test]
fn sizes_are_asked_and_set() {
    let mut fake = Fake::new();
    fake.objects.insert(0x40, Object::Process(0x400));
    let set = set_process_working_set_size(&mut fake, (CURRENT_PROCESS, Number(0x10_0000), Number(0x40_0000))).unwrap();
    assert_eq!((set.value, set.error), (1, None));
    let got = get_process_working_set_size(&mut fake, (Handle(0x40), word(0x1000), word(0x1004))).unwrap();
    assert_eq!((got.value, fake.word(0x1000), fake.word(0x1004)), (1, 0x10_0000, 0x40_0000));
    let denied = set_process_working_set_size(&mut fake, (Handle(0x40), Number(0x10_0000), Number(0x40_0000))).unwrap();
    assert_eq!((denied.value, denied.error), (0, Some(WinError::ACCESS_DENIED)));
    let invalid = set_process_working_set_size(&mut fake, (CURRENT_PROCESS, Number(0), Number(1))).unwrap();
    assert_eq!((invalid.value, invalid.error), (0, Some(WinError::INVALID_PARAMETER)));
}

proptest! {
    #[test]
    fn a_name_fits_or_nothing_is_written(room in 0u32..40, native in any::<bool>()) {
        let mut fake = Fake::new();
        fake.put(0x1080, room);
        let args = (CURRENT_PROCESS, Flags(u32::from(native)), Va::new(0x1000), Va::new(0x1080));
        let got = query_full_process_image_name_w(&mut fake, args).unwrap();
        let length = if native { r"\Device\HarddiskVolume1\a.exe".len() } else { PATH.len() };
        let length = u32::try_from(length).unwrap();
        if room > length {
            prop_assert_eq!((got.value, fake.word(0x1080)), (1, length));
        } else {
            prop_assert_eq!((got.value, got.error, fake.word(0x1080), fake.word(0x1000)), (0, Some(WinError::INSUFFICIENT_BUFFER), room, 0xCCCC_CCCC));
        }
        let mut narrow = Fake::new();
        narrow.put(0x1080, room);
        prop_assert_eq!(query_full_process_image_name_a(&mut narrow, args).unwrap().value, got.value);
    }
}

#[test]
fn a_debugger_is_never_present() {
    let mut fake = Fake::new();
    assert_eq!(check_remote_debugger_present(&mut fake, (CURRENT_PROCESS, Va::new(0x1000))).unwrap().value, 1);
    assert_eq!(fake.word(0x1000), 0);
    let missing = check_remote_debugger_present(&mut fake, (Handle(0), Va::new(0x1000))).unwrap();
    assert_eq!(missing.error, Some(WinError::INVALID_PARAMETER));
}

#[test]
fn a_thread_names_its_process() {
    let mut fake = Fake::new();
    fake.objects.insert(0x40, Object::Thread(ThreadRef { id: 8, access: 0x40 }));
    assert_eq!(get_process_id_of_thread(&mut fake, (Handle(0x40),)).unwrap().value, 4);
    assert_eq!(get_process_id_of_thread(&mut fake, (Handle(0x44),)).unwrap().error, Some(WinError::INVALID_HANDLE));
}

proptest! {
    /// 置けた大きさは、そのまま問い返せる。
    #[test]
    fn a_placed_size_is_asked_back(least in any::<u32>(), most in any::<u32>()) {
        let mut fake = Fake::new();
        let before = fake.limits;
        if let Ok(set) = set_process_working_set_size(&mut fake, (CURRENT_PROCESS, Number(least), Number(most))) {
            let got = get_process_working_set_size(&mut fake, (CURRENT_PROCESS, word(0x1000), word(0x1004))).unwrap();
            prop_assert_eq!((got.value, fake.word(0x1000), fake.word(0x1004)), (1, fake.limits.least, fake.limits.most));
            if set.value == 0 {
                prop_assert_eq!(fake.limits, before);
            }
        }
    }

    /// デバッガは、ハンドルと権利が使えるプロセスのどれにも付いていない。
    #[test]
    fn no_process_has_a_debugger(access in any::<u32>()) {
        let mut fake = Fake::new();
        fake.objects.insert(0x40, Object::Process(access));
        let answer = check_remote_debugger_present(&mut fake, (Handle(0x40), Va::new(0x1000))).unwrap();
        prop_assert_eq!(answer.value == 1, access & 0x400 != 0);
        prop_assert_eq!(fake.word(0x1000), if answer.value == 1 { 0 } else { 0xCCCC_CCCC });
    }

    /// 問う権利のあるスレッドのハンドルは、そのスレッドのプロセスの番号を答える。
    #[test]
    fn a_thread_handle_needs_a_query_right(access in any::<u32>()) {
        let mut fake = Fake::new();
        fake.objects.insert(0x40, Object::Thread(ThreadRef { id: 8, access }));
        let answer = get_process_id_of_thread(&mut fake, (Handle(0x40),)).unwrap();
        prop_assert_eq!(answer.value, if access & QUERY_ANY != 0 { 4 } else { 0 });
    }
}
