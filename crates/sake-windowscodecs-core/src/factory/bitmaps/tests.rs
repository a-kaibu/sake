use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::format::guid_of;
use crate::object::Face;
use crate::testing::bytes;

const FACTORY: u32 = 0x100;
const GUID: Va = Va::new(0x1000);
const DATA: Va = Va::new(0x2000);
const OUT: sake_winapi::portable::WordOut = sake_winapi::portable::WordOut::narrow(Va::new(0x3000));
const BLOCK: u32 = 0x4000;


fn unregistered(_: [u8; 16]) -> Component {
    Component::Unregistered
}

fn table() -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Factory, FACTORY, Object::Factory);
    objects
}

/// GUID と、呼んだ側の画素と、出力先とブロックのあるメモリ。
fn memory(format: Format, data: &[u8]) -> BTreeMap<u32, u8> {
    let guid = (GUID.get()..).zip(guid_of(format));
    let given = (DATA.get()..).zip(data.iter().copied());
    let blank = (OUT.at().get()..OUT.at().get().saturating_add(4)).chain(BLOCK..BLOCK.saturating_add(64)).map(|at| (at, 0xcc));
    guid.chain(given).chain(blank).collect()
}

fn lent<'a>(objects: &'a Objects, listed: &'a mut Listed, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    State { objects, listed, component: unregistered, guest }
}

proptest! {
    #[test]
    fn an_empty_picture_is_refused(width in 0_u32..3, height in 0_u32..3) {
        let (objects, mut listed, mut memory) = (table(), Listed::default(), memory(Format::Bgra32, &[]));
        let step = CreateBitmap::start(lent(&objects, &mut listed, &mut memory), (ComObject(FACTORY), Span(width), Span(height), GUID, EnumNumber(2), OUT));
        let asked = matches!(step, Ok(Step::Ask(Wanted::Zeroed(_), _)));
        prop_assert_eq!(asked, width != 0 && height != 0);
    }

    #[test]
    fn a_blank_bitmap_is_made_after_its_block(width in 1_u32..40, height in 1_u32..40) {
        let (objects, mut listed, mut memory) = (table(), Listed::default(), memory(Format::Bgr24, &[]));
        let args = (ComObject(FACTORY), Span(width), Span(height), GUID, EnumNumber(1), OUT);
        let Ok(Step::Ask(Wanted::Zeroed(bytes), next)) = CreateBitmap::start(lent(&objects, &mut listed, &mut memory), args) else {
            return Err(TestCaseError::fail("block"));
        };
        prop_assert_eq!(bytes, (width.saturating_mul(3).div_ceil(4)).saturating_mul(4).saturating_mul(height));
        let made = CreateBitmap::resume(lent(&objects, &mut listed, &mut memory), next, Some(BLOCK));
        let object = matches!(made, Ok(Step::Ask(Wanted::Object(_), Next::Made(OUT))));
        prop_assert!(object);
    }

    #[test]
    fn the_given_rows_are_copied(rows in proptest::collection::vec(any::<[u8; 4]>(), 1..8)) {
        let data: Vec<u8> = rows.concat();
        let (objects, mut listed, mut memory) = (table(), Listed::default(), memory(Format::Bgra32, &data));
        let height = u32::try_from(rows.len()).map_err(|_| TestCaseError::fail("height"))?;
        let size = DataLength(height.saturating_mul(4));
        let args = (ComObject(FACTORY), Span(1), Span(height), GUID, DataLength(4), size, DATA, OUT);
        let Ok(Step::Ask(Wanted::Zeroed(wanted), next)) = CreateBitmapFromMemory::start(lent(&objects, &mut listed, &mut memory), args) else {
            return Err(TestCaseError::fail("block"));
        };
        prop_assert_eq!(wanted, size.0);
        let made = CreateBitmapFromMemory::resume(lent(&objects, &mut listed, &mut memory), next, Some(BLOCK));
        let object = matches!(made, Ok(Step::Ask(Wanted::Object(_), _)));
        prop_assert!(object);
        let count = u32::try_from(data.len()).map_err(|_| TestCaseError::fail("count"))?;
        prop_assert_eq!(bytes(&memory, BLOCK, count), data);
    }
}

#[test]
fn another_object_is_refused() {
    let (objects, mut listed, mut memory) = (table(), Listed::default(), memory(Format::Bgra32, &[]));
    let step = CreateBitmap::start(lent(&objects, &mut listed, &mut memory), (ComObject(FACTORY.saturating_add(4)), Span(1), Span(1), GUID, EnumNumber(2), OUT));
    assert!(matches!(step, Err(Halt::Refused(_))));
}
