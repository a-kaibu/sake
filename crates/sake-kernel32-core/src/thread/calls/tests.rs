//! 番号・優先度・割り当ての関数を、偽の触る所で呼ぶ。

use std::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ThreadId};
use proptest::prelude::*;
use sake_cpu::Cpu;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{AccessMask, Bool32, Handle, Number, Param, PriorityNumber, ProcessNumber, ThreadNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::AffinityMask;
use sake_winapi::step::{Answer, Halt};

use super::creating::Newborn;
use super::placing::{get_thread_priority, set_thread_affinity_mask, set_thread_ideal_processor, set_thread_priority};
use super::{Roster, get_process_id, get_thread_id, numbered, open_process, open_thread};
use crate::handles::Object;
use crate::testing::Bytes;
use crate::thread::access::{CURRENT_PROCESS, CURRENT_THREAD};
use crate::thread::records::Records;
use crate::thread::settings::Habits;

const PID: u32 = 4;
pub(super) const CALLER: u32 = 8;

pub(super) struct State {
    records: Records<ThreadId, ObjectId>,
    pub(super) handles: Vec<Object>,
    inherited: Option<bool>,
    pub(super) suspended: u32,
    pub(super) ready: usize,
    pub(super) queued: Vec<(Va, Param)>,
    pub(super) memory: Bytes,
    pub(super) born: Option<Newborn>,
    pub(super) heap: SoleHeap,
    pub(super) registers: Cpu,
}

pub(super) fn state() -> State {
    let mut records = Records::new(CALLER);
    let id = records.mint();
    records.open(id, ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1)), ObjectId::saved(2, NonZeroU32::MIN, InstanceId::new(1)), Habits::START, 1);
    State { records, handles: Vec::new(), inherited: None, suspended: 0, ready: 0, queued: Vec::new(), memory: Bytes::default(), born: None, heap: SoleHeap::new(), registers: Cpu::new(0) }
}

impl Roster for State {
    fn pid(&self) -> u32 {
        PID
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        usize::try_from(handle.0).ok().and_then(|at| self.handles.get(at).copied())
    }

    fn caller(&self) -> Result<u32, Halt> {
        Ok(CALLER)
    }

    fn records(&mut self) -> &mut Records<ThreadId, ObjectId> {
        &mut self.records
    }

    fn own_thread(&self, id: u32) -> bool {
        id == CALLER
    }

    fn foreign_thread(&self, _: u32) -> bool {
        false
    }

    fn insert(&mut self, object: Object) -> Option<Handle> {
        let handle = u32::try_from(self.handles.len()).ok().map(Handle);
        self.handles.push(object);
        handle
    }

    fn set_inherited(&mut self, _: Handle, inherited: bool) {
        self.inherited = Some(inherited);
    }
}

impl super::grouped::Grouped for State {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }
}

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

proptest! {
    #[test]
    fn ids_drop_the_low_bits(id in any::<u32>(), low in 0_u32..4) {
        prop_assert_eq!(numbered(numbered(id) | low), numbered(id));
    }

    #[test]
    fn opening_keeps_the_asked_rights(access in 1_u32..0x1000, low in 0_u32..4, inherit in any::<bool>()) {
        let mut state = state();
        let inherit_as = Bool32(u32::from(inherit));
        let thread = value(open_thread(&mut state, (AccessMask(access), inherit_as, ThreadNumber(CALLER | low))));
        prop_assert_eq!(thread, Some(0));
        prop_assert!(matches!(state.object(Handle(0)), Some(Object::Thread(thread)) if thread.id == CALLER && thread.access == access));
        let process = value(open_process(&mut state, (AccessMask(access), inherit_as, ProcessNumber(PID | low))));
        prop_assert_eq!(process, Some(1));
        prop_assert_eq!(state.object(Handle(1)), Some(Object::Process(access)));
        prop_assert_eq!(state.inherited, Some(inherit));
        let denied = open_thread(&mut state, (AccessMask(0), inherit_as, ThreadNumber(CALLER)));
        prop_assert_eq!(denied, Ok(Answer::fail(WinError::ACCESS_DENIED, 0)));
        let missing = open_process(&mut state, (AccessMask(access), inherit_as, ProcessNumber(0x100)));
        prop_assert_eq!(missing, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }

    #[test]
    fn a_query_needs_its_right(access in any::<u32>()) {
        let mut state = state();
        state.handles.push(Object::Process(access));
        let process = value(get_process_id(&state, (Handle(0),)));
        prop_assert_eq!(process, Some(if access & 0x1400 != 0 { PID } else { 0 }));
        prop_assert_eq!(value(get_process_id(&state, (CURRENT_PROCESS,))), Some(PID));
        prop_assert_eq!(value(get_thread_id(&state, (CURRENT_THREAD,))), Some(CALLER));
    }

    #[test]
    fn a_priority_is_read_back(priority in prop::sample::select(vec![-15_i32, -2, -1, 0, 1, 2, 15])) {
        let mut state = state();
        let set = value(set_thread_priority(&mut state, (CURRENT_THREAD, PriorityNumber(priority.cast_unsigned()))));
        prop_assert_eq!(set, Some(1));
        prop_assert_eq!(value(get_thread_priority(&mut state, (CURRENT_THREAD,))), Some(priority.cast_unsigned()));
        let odd = set_thread_priority(&mut state, (CURRENT_THREAD, PriorityNumber(7)));
        prop_assert_eq!(odd, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }

    #[test]
    fn a_mask_returns_the_previous_one(mask in 1_u64..16) {
        let mut state = state();
        let low = u32::try_from(mask).unwrap();
        prop_assert_eq!(value(set_thread_affinity_mask(&mut state, (CURRENT_THREAD, AffinityMask(mask)))), Some(0xF));
        prop_assert_eq!(value(set_thread_affinity_mask(&mut state, (CURRENT_THREAD, AffinityMask(0xF)))), Some(low));
        let none = set_thread_affinity_mask(&mut state, (CURRENT_THREAD, AffinityMask(0)));
        prop_assert_eq!(none, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }

    #[test]
    fn an_ideal_processor_is_returned_next_time(processor in 0_u32..4) {
        let mut state = state();
        prop_assert!(value(set_thread_ideal_processor(&mut state, (CURRENT_THREAD, Number(processor)))).is_some());
        prop_assert_eq!(value(set_thread_ideal_processor(&mut state, (CURRENT_THREAD, Number(64)))), Some(processor));
        let beyond = set_thread_ideal_processor(&mut state, (CURRENT_THREAD, Number(65)));
        prop_assert_eq!(beyond, Ok(Answer::fail(WinError::INVALID_PARAMETER, u32::MAX)));
    }
}
