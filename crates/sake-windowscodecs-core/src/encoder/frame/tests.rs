use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::portable::DoubleBits;
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::encoder::tests::{FRAME, answers, blank, lent, refuses, table, writing};
use crate::encoder::Stage;
use crate::encoder::options::Bag;
use crate::object::{Face, Object};
use crate::testing::bytes;

const FORMAT: Va = Va::new(0x1000);

proptest! {
    #[test]
    fn a_frame_takes_its_size_and_palette(width in 1_u32.., height in 1_u32.., with_bag: bool) {
        let mut objects = table(writing(Some(Stage::Blank)));
        let (own, other) = (ComObject(0x500), ComObject(0x600));
        objects.insert(Face::Options, own.0, Object::Options(Bag::new(Container::Bmp)));
        objects.insert(Face::Options, other.0, Object::Options(Bag::new(Container::Png)));
        let pointer = if with_bag { own } else { ComObject(0) };
        let mut memory = blank(FORMAT.get(), 16);
        let this = ComObject(FRAME);
        prop_assert!(refuses(&set_size(lent(&mut objects, &mut memory), (this, DataLength(width), DataLength(height))), Refusal::NotInitialized));
        prop_assert!(refuses(&initialize(lent(&mut objects, &mut memory), (this, other)), Refusal::InvalidArgument));
        prop_assert!(answers(&initialize(lent(&mut objects, &mut memory), (this, pointer)), 0));
        prop_assert!(refuses(&initialize(lent(&mut objects, &mut memory), (this, ComObject(0))), Refusal::WrongState));
        prop_assert!(refuses(&set_size(lent(&mut objects, &mut memory), (this, DataLength(0), DataLength(height))), Refusal::InvalidArgument));
        prop_assert!(answers(&set_size(lent(&mut objects, &mut memory), (this, DataLength(width), DataLength(height))), 0));
        let dpi = DoubleBits(96.0_f64.to_bits());
        prop_assert!(answers(&set_resolution(lent(&mut objects, &mut memory), (this, dpi, dpi)), 0));
        prop_assert!(refuses(&set_resolution(lent(&mut objects, &mut memory), (this, DoubleBits(0), dpi)), Refusal::InvalidArgument));
        prop_assert!(refuses(&set_palette(lent(&mut objects, &mut memory), (this, ComObject(0))), Refusal::InvalidArgument));
        prop_assert!(refuses(&set_color_contexts(lent(&mut objects, &mut memory), (this, DataLength(0), Va::new(0))), Refusal::InvalidArgument));
        prop_assert!(refuses(&set_thumbnail(lent(&mut objects, &mut memory), (this, ComObject(0))), Refusal::InvalidArgument));
        prop_assert!(refuses(&get_metadata_query_writer(lent(&mut objects, &mut memory), (this, FORMAT)), Refusal::UnsupportedOperation));
        let committed = Commit::start(lent(&mut objects, &mut memory), (this,));
        prop_assert!(matches!(committed, Ok(Step::Done(answer)) if answer == Answer::new(crate::refusal::code(Refusal::UnexpectedSize))));
    }

    #[test]
    fn the_chosen_format_is_written_back(asked in any::<[u8; 16]>()) {
        let mut objects = table(writing(Some(Stage::Open(Draft::default()))));
        let mut memory = blank(FORMAT.get(), 16);
        memory.extend((FORMAT.get()..).zip(asked));
        let args = (ComObject(FRAME), FORMAT);
        let Ok(Step::Ask(Wanted::Notice(Notice::Format), next)) = SetPixelFormat::start(lent(&mut objects, &mut memory), args) else {
            return Err(TestCaseError::fail("notice"));
        };
        let chosen = Chosen::negotiated(Container::Bmp, asked);
        prop_assert_eq!(bytes(&memory, FORMAT.get(), 16), chosen.guid().to_vec());
        let done = matches!(SetPixelFormat::resume(lent(&mut objects, &mut memory), next, Supplied::Done), Ok(Step::Done(_)));
        prop_assert!(done);
    }
}
