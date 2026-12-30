use proptest::prelude::*;
use sake_kernel32_core::handles::Handle;
use sake_winapi::alloc::{DibPages, Mapping};
use sake_winapi::args::{Hdc, Number, Offset};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation as _, Step};

use super::{CreateDibSection, Mapped, Sections, Table};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::state::Dib;
use crate::testing::Placed;

const INFO: u32 = 0x1000;
const BITS_OUT: u32 = 0x2000;
const BASE: u32 = 0x40_0000;

/// 覚えた DIB を並べる表。
#[derive(Default)]
struct Kept(Vec<Dib>);

impl Table for Kept {
    fn insert_dib(&mut self, dib: Dib) -> Option<Hgdi> {
        self.0.push(dib);
        Some(Hgdi(0x55))
    }
}

/// 32 ビットの BITMAPINFOHEADER と、書ける ppvBits。
fn memory(width: i32, height: i32, bits: u16) -> Placed {
    let mut header = vec![0u8; 40];
    header[0] = 40;
    header[4..8].copy_from_slice(&width.to_le_bytes());
    header[8..12].copy_from_slice(&height.to_le_bytes());
    header[12] = 1;
    header[14..16].copy_from_slice(&bits.to_le_bytes());
    let placed = (INFO..).zip(header).chain((BITS_OUT..).zip([0xAA; 4]));
    Placed(placed.collect())
}

type Stepped = Result<Step<DibPages, Mapped>, Halt>;

fn start(table: &mut Kept, memory: &mut Placed, usage: u32, out: u32) -> Stepped {
    let lent = Sections { table, guest: Guest::sole(memory) };
    CreateDibSection::start(lent, (Hdc(0), Va::new(INFO), Number(usage), WordOut::narrow(Va::new(out)), Handle(0), Offset(0)))
}

fn resume(table: &mut Kept, memory: &mut Placed, next: Mapped) -> Stepped {
    let lent = Sections { table, guest: Guest::sole(memory) };
    CreateDibSection::resume(lent, next, Mapping { base: Va::new(BASE), len: 0x1000 })
}

fn word(memory: &mut Placed, at: u32) -> Result<[u32; 1], Halt> {
    Guest::sole(memory).words::<1>(Va::new(at))
}

proptest! {
    #[test]
    fn the_bits_are_written_and_the_dib_is_kept(width in 1i32..64, height in 1i32..64) {
        let (mut table, mut memory) = (Kept::default(), memory(width, height, 32));
        let Ok(Step::Ask(DibPages(len), next)) = start(&mut table, &mut memory, 0, BITS_OUT) else {
            return Err(TestCaseError::fail("ページを頼まない"));
        };
        prop_assert_eq!(Some(len), width.unsigned_abs().checked_mul(4).and_then(|stride| stride.checked_mul(height.unsigned_abs())));
        prop_assert!(matches!(resume(&mut table, &mut memory, next), Ok(Step::Done(answer)) if answer == Answer::new(0x55)));
        prop_assert_eq!(word(&mut memory, BITS_OUT), Ok([BASE]));
        prop_assert_eq!(table.0.len(), 1);
        prop_assert_eq!(table.0[0].bits, Va::new(BASE));
    }

    #[test]
    fn a_usage_out_of_range_writes_null(usage in 2u32..) {
        let (mut table, mut memory) = (Kept::default(), memory(4, 4, 32));
        let done = start(&mut table, &mut memory, usage, BITS_OUT);
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer.value == 0));
        prop_assert_eq!(word(&mut memory, BITS_OUT), Ok([0]));
    }

    #[test]
    fn a_size_without_pixels_writes_null_and_asks_nothing(height in -64i32..64) {
        let (mut table, mut memory) = (Kept::default(), memory(0, height, 32));
        let done = start(&mut table, &mut memory, 0, BITS_OUT);
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(0)));
        prop_assert_eq!(word(&mut memory, BITS_OUT), Ok([0]));
    }
}

#[test]
fn an_unwritable_bits_pointer_is_refused_after_the_pages() {
    let (mut table, mut memory) = (Kept::default(), memory(4, 4, 32));
    let Ok(Step::Ask(_, next)) = start(&mut table, &mut memory, 0, 0x3000) else {
        panic!("ページを頼まない");
    };
    let done = resume(&mut table, &mut memory, next);
    assert!(matches!(done, Err(Halt::Refused(case)) if case == Gdi32Case::UnwritableBitsPointer.into()));
    assert!(table.0.is_empty());
}
