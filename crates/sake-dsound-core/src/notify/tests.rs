//! 通知の位置の登録の性質。

use kome::Instant;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::portable::{DsNotifiesAt};
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation, Step};

use super::{Registering, SetNotificationPositions, Watching, notified};
use crate::buffer::Buffers;
use crate::frame::FrameLen;
use crate::object::{Kind, Object, Version};
use crate::result::E_INVALIDARG;
use crate::state::{Buffer, Notification};
use crate::wave::{Pcm, Wave};

/// バッファ。
const BUFFER: u32 = 0x10;
/// その通知のオブジェクト。
const NOTIFY: u32 = 0x20;
/// 通知の IUnknown の facade。
const FACADE: u32 = 0x30;
/// 位置の表。
const TABLE: u32 = 0x1000;
/// バッファのバイト数。
const SIZE: u32 = 64;

fn objects() -> BTreeMap<u32, Object> {
    let buffer = Buffer {
        version: Version::Seven,
        primary: None,
        flags: 0,
        bytes: FrameLen::covering(SIZE, 1).unwrap(),
        wave: Wave::pcm(Pcm { rate: 8000, channels: 1, bits: 8 }),
        fallback: crate::creation::desc::Fallback::Silent,
        memory: None,
        volume: 0,
        pan: 0,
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
    };
    let mut objects = BTreeMap::new();
    for (at, kind) in [(BUFFER, Kind::Buffer(Box::new(buffer))), (NOTIFY, Kind::Notify { buffer: BUFFER }), (FACADE, Kind::NotifyUnknown { notify: NOTIFY })] {
        objects.insert(at, Object { refs: 1, kind });
    }
    objects
}

fn memory(table: &[(u32, u32)]) -> BTreeMap<u32, u8> {
    let bytes = table.iter().flat_map(|&(offset, event)| [offset.to_le_bytes(), event.to_le_bytes()].concat());
    (TABLE..).zip(bytes).collect()
}

proptest! {
    #[test]
    fn prop_both_faces_of_a_notify_name_the_buffer(other in any::<u32>()) {
        let objects = objects();
        prop_assert_eq!(notified(&objects, NOTIFY).ok(), Some(BUFFER));
        prop_assert_eq!(notified(&objects, FACADE).ok(), Some(BUFFER));
        prop_assume!(![NOTIFY, FACADE].contains(&other));
        prop_assert!(notified(&objects, other).is_err());
    }

    #[test]
    fn prop_positions_inside_the_buffer_are_kept(offsets in proptest::collection::vec(0..SIZE * 2, 1..5), events in any::<bool>()) {
        let table: Vec<(u32, u32)> = offsets.iter().map(|&offset| (offset, 0x100)).collect();
        let mut memory = memory(&table);
        let mut objects = objects();
        let count = DataLength(u32::try_from(table.len()).unwrap());
        let mut locked = false;
        let view = Buffers { guest: Guest::sole(&mut memory), objects: &mut objects, now: Instant::from_nanos(0), cursor_locked: &mut locked };
        let started = SetNotificationPositions::start(view, (ComObject(NOTIFY), count, DsNotifiesAt::narrow(Va::new(TABLE)))).unwrap();
        let unique: std::collections::BTreeSet<u32> = offsets.iter().copied().collect();
        if unique.len() != offsets.len() || offsets.iter().any(|&offset| offset >= SIZE) {
            prop_assert!(matches!(started, Step::Done(ref answer) if answer.value == E_INVALIDARG));
            return Ok(());
        }
        let Step::Ask(Watching::Events(asked), next) = started else { return Err(TestCaseError::fail("イベントを尋ねる")) };
        prop_assert_eq!(asked.len(), offsets.len());
        let view = Buffers { guest: Guest::sole(&mut memory), objects: &mut objects, now: Instant::from_nanos(0), cursor_locked: &mut locked };
        let resumed = SetNotificationPositions::resume(view, next, events).unwrap();
        let Some(Object { kind: Kind::Buffer(buffer), .. }) = objects.get(&BUFFER) else { return Err(TestCaseError::fail("バッファがある")) };
        if events {
            prop_assert!(matches!(resumed, Step::Ask(Watching::Armed(BUFFER), Registering::Done)));
            prop_assert_eq!(buffer.notifications.iter().map(|note: &Notification| note.offset).collect::<Vec<_>>(), offsets);
        } else {
            prop_assert!(matches!(resumed, Step::Done(ref answer) if answer.value == E_INVALIDARG));
            prop_assert!(buffer.notifications.is_empty());
        }
    }
}
