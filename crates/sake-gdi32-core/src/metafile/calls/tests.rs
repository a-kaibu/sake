use proptest::prelude::*;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Reading, Table, get_enh_meta_file_bits, get_enh_meta_file_header, get_meta_file_bits_ex};
use crate::dc::Hgdi;
use crate::metafile::{Drawing, Format, Heading, MEASURED, Metafile};
use crate::testing::Placed;

const HANDLE: Hgdi = Hgdi(5);
const OUT: u32 = 0x1000;

struct Model(Metafile);

impl Table for Model {
    fn metafile(&self, handle: Hgdi) -> Option<&Metafile> {
        (handle == HANDLE).then_some(&self.0)
    }
}

fn enhanced() -> Model {
    let heading = Heading { frame: None, description: Vec::new(), device: MEASURED };
    Model(Metafile { format: Format::Enhanced, bytes: Drawing::default().enhanced_bytes(&heading) })
}

fn windows() -> Model {
    Model(Metafile { format: Format::Windows, bytes: Drawing::default().windows_bytes() })
}

fn buffer(len: usize) -> Placed {
    Placed((OUT..).zip(vec![0xAA; len]).collect())
}

type Call = fn(Reading<'_>, (Hgdi, DataLength, Va)) -> Result<Answer, Halt>;

fn call(run: Call, model: &mut Model, memory: &mut Placed, (size, out): (u32, u32)) -> Result<Answer, Halt> {
    let lent = Reading { table: model, guest: Guest::sole(memory) };
    run(lent, (HANDLE, DataLength(size), Va::new(out)))
}

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

proptest! {
    #[test]
    fn a_long_enough_buffer_receives_every_byte(spare in 0u32..8) {
        let mut model = windows();
        let length = model.0.bytes.len();
        let mut memory = buffer(length);
        let size = u32::try_from(length).map(|length| length.saturating_add(spare)).unwrap();
        prop_assert_eq!(value(call(get_meta_file_bits_ex, &mut model, &mut memory, (size, OUT))), u32::try_from(length).ok());
        prop_assert_eq!(Guest::sole(&mut memory).read_vec(Va::new(OUT), length), Ok(model.0.bytes.clone()));
    }

    #[test]
    fn a_short_buffer_receives_nothing(size in 0u32..16) {
        let mut memory = buffer(1);
        prop_assert_eq!(value(call(get_meta_file_bits_ex, &mut windows(), &mut memory, (size, OUT))), Some(0));
        let short = call(get_enh_meta_file_bits, &mut enhanced(), &mut memory, (size, OUT));
        prop_assert_eq!(short, Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
        prop_assert_eq!(Guest::sole(&mut memory).read::<1>(Va::new(OUT)), Ok([0xAA]));
    }

    #[test]
    fn the_header_is_the_largest_one_that_fits(size in 0u32..200) {
        let mut model = enhanced();
        let mut memory = buffer(108);
        let done = value(call(get_enh_meta_file_header, &mut model, &mut memory, (size, OUT)));
        let expected = [108, 100, 88].into_iter().find(|header| *header <= size).unwrap_or(0);
        prop_assert_eq!(done, Some(expected));
    }
}

#[test]
fn another_format_is_an_invalid_handle() {
    let invalid = Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    let mut memory = buffer(0);
    assert_eq!(call(get_meta_file_bits_ex, &mut enhanced(), &mut memory, (0, 0)), invalid);
    assert_eq!(call(get_enh_meta_file_bits, &mut windows(), &mut memory, (0, 0)), invalid);
    assert_eq!(call(get_enh_meta_file_header, &mut windows(), &mut memory, (0, 0)), invalid);
}
