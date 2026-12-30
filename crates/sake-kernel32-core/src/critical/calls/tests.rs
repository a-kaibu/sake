use kome::{ObjectId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{Portable as _, SectionAt};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::{Criticals, delete_critical_section, initialize_critical_section_and_spin_count, initialize_critical_section_ex, set_critical_section_spin_count};
use crate::critical::records::Critical;
use crate::critical::shape::Shape;
use crate::critical::{ExInit, Request, ex_request, given_spin};
use crate::testing::process;

/// セクションを置く番地。
const AT: u32 = 0x0041_0000;

/// 状態と、番地からバイトへのメモリ。合図と領域は使わない。
struct Bench {
    critical: Critical,
    memory: BTreeMap<u32, u8>,
    ids: (kome::ProcessId, ThreadId),
}

impl Bench {
    fn new() -> Self {
        let memory = (0..64u32).map(|offset| (AT.wrapping_add(offset), 0xAA)).collect();
        let (mut kernel, process) = process();
        let thread = kernel.create_thread(process, kome::Start::Ready).map(|made| made.0);
        Self { critical: Critical::default(), memory, ids: (process, thread.unwrap_or_else(|error| panic!("{error:?}"))) }
    }

    fn at() -> SectionAt {
        SectionAt::from_slot(u64::from(AT), Word::Narrow).unwrap_or_else(|lost| panic!("{lost:?}"))
    }
}

impl Criticals for Bench {
    fn critical(&mut self) -> &mut Critical {
        &mut self.critical
    }

    fn width(&self) -> Word {
        Word::Narrow
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.ids.0)
    }

    fn caller(&self) -> ThreadId {
        self.ids.1
    }

    fn create_wake(&mut self) -> Result<ObjectId, Halt> {
        Err(Halt::Exhausted(kome::Resource::Objects))
    }

    fn wake(&mut self, _: ObjectId) -> Result<(), Halt> {
        Ok(())
    }

    fn release(&mut self, _: ObjectId) -> Result<(), Halt> {
        Ok(())
    }

    fn system_block(&mut self, _: u32) -> Result<Va, Halt> {
        Err(Halt::Exhausted(kome::Resource::Backings))
    }
}

proptest! {
    /// 初期化した回数は読み戻せ、削除すると欄は 0 になって、次の操作は扱わない。
    #[test]
    fn a_section_is_initialized_retuned_and_deleted(spin in any::<u32>(), value in any::<u32>()) {
        let mut bench = Bench::new();
        prop_assert_eq!(initialize_critical_section_and_spin_count(&mut bench, (Bench::at(), Number(spin))), Ok(Answer::new(TRUE)));
        let old = set_critical_section_spin_count(&mut bench, (Va::new(AT), Number(value))).map(|answer| answer.value);
        prop_assert_eq!(old, Ok(given_spin(spin) & crate::critical::SPIN_MASK));
        prop_assert_eq!(delete_critical_section(&mut bench, (Bench::at(),)), Ok(Answer::new(0)));
        let deleted = Shape::of(Word::Narrow).deleted();
        let fields: Vec<u8> = (0u32..).zip(&deleted).filter_map(|(offset, _)| bench.memory.get(&AT.wrapping_add(offset)).copied()).collect();
        prop_assert_eq!(fields, deleted);
        prop_assert!(set_critical_section_spin_count(&mut bench, (Va::new(AT), Number(value))).is_err());
    }

    /// Ex の初期化は、引数の分類のとおりに書くか、何も書かない。
    #[test]
    fn the_extended_initialization_follows_the_request(spin in any::<u32>(), flags in any::<u32>()) {
        let mut bench = Bench::new();
        let before = bench.memory.clone();
        let answer = initialize_critical_section_ex(&mut bench, (Bench::at(), Number(spin), Flags(flags)));
        let expected = ex_request(Request { spin, flags });
        match expected {
            ExInit::Invalid => prop_assert_eq!(answer, Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE))),
            ExInit::Static => prop_assert_eq!(answer, Ok(Answer::new(TRUE))),
            ExInit::ForcedDebugInfo => prop_assert!(answer.is_err()),
            ExInit::Fields(_) => prop_assert_eq!(answer, Ok(Answer::new(TRUE))),
        }
        prop_assert_eq!(bench.memory == before, !matches!(expected, ExInit::Fields(_)));
    }
}
