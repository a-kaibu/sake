//! OVERLAPPED の置き場の性質: 偽のメモリと合図で、読む欄と、済んだときに書くものと合図。


use kome::{ObjectId, SignalMode, SignalSpec};
use proptest::prelude::*;
use sake_winapi::guest::{Access, Cause, MemFault, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::*;
use crate::handles::Signal;
use crate::handles::rights::{Kind, Rights};
use sake_winapi::args::AccessMask;
use crate::testing;

/// 偽のメモリと合図。番地 `0x1000` から `0x2000` だけが読み書きできる。
pub(crate) struct Fake {
    pub(crate) width: Word,
    pub(crate) memory: Vec<u8>,
    pub(crate) event: ObjectId,
    pub(crate) signals: Vec<(ObjectId, u64)>,
    pub(crate) kept: i32,
}

const BASE: u32 = 0x1000;

impl Fake {
    pub(crate) fn new(width: Word) -> Self {
        let (mut kernel, process) = testing::process();
        let event = kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)).unwrap();
        Self { width, memory: vec![0; 0x1000], event, signals: Vec::new(), kept: 0 }
    }

    /// `at` から `len` バイトの、メモリの中の範囲。
    fn span(&self, at: Va, len: usize) -> Result<core::ops::Range<usize>, Halt> {
        let fault = || Halt::Fault(MemFault { addr: at.get(), access: Access::Read, cause: Cause::NotPresent });
        let start = usize::try_from(at.get().checked_sub(BASE).ok_or_else(fault)?).map_err(|_| fault())?;
        let end = start.checked_add(len).filter(|end| *end <= self.memory.len()).ok_or_else(fault)?;
        Ok(start..end)
    }

    pub(crate) fn bytes(&self, at: u32, len: usize) -> Vec<u8> {
        self.memory[self.span(Va::new(at), len).unwrap()].to_vec()
    }
}

impl Sheet for Fake {
    fn width(&self) -> Word {
        self.width
    }

    fn object(&self, handle: u32) -> Option<Object> {
        match handle & !1 {
            8 => Some(Object::Event(Signal { object: self.event, rights: Rights::created(Kind::Event, AccessMask(0x001f_0003)) })),
            12 => Some(Object::Null),
            _ => None,
        }
    }

    fn read(&mut self, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        let span = self.span(at, into.len())?;
        into.copy_from_slice(&self.memory[span]);
        Ok(())
    }

    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        let span = self.span(at, bytes.len())?;
        self.memory[span].copy_from_slice(bytes);
        Ok(())
    }

    fn signal(&mut self, object: ObjectId, value: u64) -> Result<(), Halt> {
        self.signals.push((object, value));
        Ok(())
    }

    fn retain(&mut self, _: ObjectId) -> Result<(), Halt> {
        self.kept = self.kept.checked_add(1).unwrap();
        Ok(())
    }

    fn release(&mut self, _: ObjectId) -> Result<(), Halt> {
        self.kept = self.kept.checked_sub(1).unwrap();
        Ok(())
    }
}

fn width() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

proptest! {
    /// 位置とイベントは二語の後ろから読み、始めると Internal だけが STATUS_PENDING になる。イベントでないハンドルと扱えない位置は断る。
    #[test]
    fn a_request_reads_its_position_and_event(width in width(), low in any::<u32>(), high in any::<u32>(), handle in prop_oneof![Just(0u32), Just(8), Just(9), Just(12), Just(16)], reading in any::<bool>()) {
        let mut fake = Fake::new(width);
        let at = offset_of(width, Va::new(BASE));
        fake.write(at, &[low, high, handle].map(u32::to_le_bytes).concat()).unwrap();
        let read = area(&mut fake, BASE).unwrap();
        prop_assert_eq!(read, Area { base: Va::new(BASE), offset: [low, high], event: handle });
        prop_assert_eq!(fake.bytes(BASE, 4), [0; 4]);
        prop_assert_eq!(begun(&mut fake, BASE).unwrap(), read);
        prop_assert_eq!(fake.bytes(BASE, 4), 0x103u32.to_le_bytes());
        prop_assert!(area(&mut fake, 0x10).is_err());
        let event = event_of(&fake, handle);
        prop_assert_eq!(event.is_ok(), matches!(handle, 0 | 8 | 9));
        let started = placed(&mut fake, Some(read), reading).unwrap();
        prop_assert_eq!(placed(&mut fake, None, reading).unwrap(), Ok(None));
        if let Ok(Some(notice)) = started {
            prop_assert_eq!(notice.silent, handle == 9);
            prop_assert_eq!(notice.event.is_some(), handle != 0);
            prop_assert!(!matches!(handle, 12 | 16));
        }
    }

    /// 済んだ要求は状態と転送量を書いてイベントを立て、答えは状態のとおり。保持は足した分だけ減る。
    #[test]
    fn a_settled_request_is_filled(width in width(), count in any::<u32>(), failed in any::<bool>(), evented in any::<bool>()) {
        let mut fake = Fake::new(width);
        let event = evented.then_some(fake.event);
        let notice = Notice { base: Va::new(BASE), event, silent: false };
        let status = if failed { Status::Cancelled } else { Status::Success };
        kept(&mut fake, notice).unwrap();
        prop_assert_eq!(fake.kept, i32::from(evented));
        left(&mut fake, notice).unwrap();
        prop_assert_eq!(fake.kept, 0);
        let answer = finished(&mut fake, Some(notice), status, count).unwrap();
        prop_assert_eq!(answer.value, u32::from(!failed));
        prop_assert_eq!(answer.error, status.error());
        let word = crate::files::overlapped::low_len(width);
        prop_assert_eq!(fake.bytes(BASE, 4), status.code().to_le_bytes());
        prop_assert_eq!(fake.bytes(BASE.wrapping_add(u32::try_from(word).unwrap()), 4), count.to_le_bytes());
        prop_assert_eq!(fake.signals.len(), usize::from(evented));
        prop_assert_eq!(finished(&mut fake, None, status, count).unwrap(), Answer { value: u32::from(!failed), ..answer });
        let outside = Notice { base: Va::new(0x10), event, silent: false };
        prop_assert!(settled(&mut fake, outside, status, count).is_err());
    }
}
