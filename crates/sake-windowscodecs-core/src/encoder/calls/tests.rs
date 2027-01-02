use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, EnumNumber};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Operation, Step};

use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::*;
use crate::encoder::tests::{ENCODER, FACTORY, answers, blank, lent, refuses, table, writing};
use crate::encoder::{Encoding, Stage};
use crate::testing::{bytes, word};

const GUID: Va = Va::new(0x1000);
const OUT: u32 = 0x2000;
const BAG: u32 = 0x3000;

fn out(at: u32) -> WordOut {
    WordOut::narrow(Va::new(at))
}

proptest! {
    #[test]
    fn only_the_first_use_changes_the_error(listed in any::<bool>()) {
        let mut noticed = Noticed::default();
        let quiet = (!listed).then_some(WinError::code::<0>());
        prop_assert_eq!(noticed.first(Notice::Encoder, listed), quiet);
        prop_assert_eq!(noticed.first(Notice::Format, listed), quiet);
        prop_assert_eq!(noticed.first(Notice::Frame, listed), Some(WinError::code::<0xCB>()));
        for notice in [Notice::Encoder, Notice::Format, Notice::Frame] {
            prop_assert_eq!(noticed.first(notice, listed), None);
        }
    }

    #[test]
    fn only_the_bitmap_container_gets_an_encoder(container in any::<[u8; 16]>(), made in 1_u32..) {
        prop_assume!(container != BMP && container != PNG && !OTHER_CONTAINERS.contains(&container));
        let mut objects = table(Encoding::default());
        let mut memory = blank(OUT, 4);
        memory.extend((GUID.get()..).zip(container));
        let args = (ComObject(FACTORY), GUID, Va::new(0), out(OUT));
        let step = CreateEncoder::start(lent(&mut objects, &mut memory), args);
        let unknown = matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(crate::refusal::code(Refusal::ComponentNotFound)));
        prop_assert!(unknown);
        memory.extend((GUID.get()..).zip(BMP));
        let Ok(Step::Ask(Wanted::Notice(Notice::Encoder), next)) = CreateEncoder::start(lent(&mut objects, &mut memory), args) else {
            return Err(TestCaseError::fail("notice"));
        };
        let Ok(Step::Ask(Wanted::Encoder(Container::Bmp), next)) = CreateEncoder::resume(lent(&mut objects, &mut memory), next, Supplied::Done) else {
            return Err(TestCaseError::fail("encoder"));
        };
        let done = matches!(CreateEncoder::resume(lent(&mut objects, &mut memory), next, Supplied::Made(made)), Ok(Step::Done(_)));
        prop_assert!(done);
        prop_assert_eq!(word(&memory, OUT), made);
        memory.extend((GUID.get()..).zip(PNG));
        let Ok(Step::Ask(Wanted::Notice(Notice::Encoder), next)) = CreateEncoder::start(lent(&mut objects, &mut memory), args) else {
            return Err(TestCaseError::fail("notice"));
        };
        let png = matches!(CreateEncoder::resume(lent(&mut objects, &mut memory), next, Supplied::Done), Ok(Step::Ask(Wanted::Encoder(Container::Png), _)));
        prop_assert!(png);
    }

    #[test]
    fn the_stream_is_attached_once(stream in 1_u32..) {
        let mut objects = table(Encoding::default());
        let mut memory = blank(OUT, 4);
        let args = (ComObject(ENCODER), ComObject(stream), EnumNumber(2));
        let Ok(Step::Ask(Wanted::Attach { stream: asked }, next)) = Initialize::start(lent(&mut objects, &mut memory), args) else {
            return Err(TestCaseError::fail("attach"));
        };
        prop_assert_eq!(asked, stream);
        let done = matches!(Initialize::resume(lent(&mut objects, &mut memory), next, Supplied::Attached(crate::encoder::Tap::Inner(0))), Ok(Step::Done(_)));
        prop_assert!(done);
        let again = Initialize::start(lent(&mut objects, &mut memory), args);
        let wrong = matches!(again, Ok(Step::Done(answer)) if answer == Answer::new(crate::refusal::code(Refusal::WrongState)));
        prop_assert!(wrong);
    }

    #[test]
    fn one_frame_is_made(frame in 1_u32.., options in 1_u32.., with_bag in any::<bool>()) {
        let mut objects = table(writing(None));
        let mut memory = blank(OUT, 4);
        memory.extend(blank(BAG, 4));
        let bag = if with_bag { out(BAG) } else { out(0) };
        let args = (ComObject(ENCODER), out(OUT), bag);
        let Ok(Step::Ask(Wanted::Notice(Notice::Frame), next)) = CreateNewFrame::start(lent(&mut objects, &mut memory), args) else {
            return Err(TestCaseError::fail("notice"));
        };
        let Ok(Step::Ask(Wanted::Frame { encoder: ENCODER, bag: wanted }, next)) = CreateNewFrame::resume(lent(&mut objects, &mut memory), next, Supplied::Done) else {
            return Err(TestCaseError::fail("frame"));
        };
        prop_assert_eq!(wanted, with_bag);
        let supplied = Supplied::Framed { frame, bag: options };
        let done = matches!(CreateNewFrame::resume(lent(&mut objects, &mut memory), next, supplied), Ok(Step::Done(_)));
        prop_assert!(done);
        prop_assert_eq!(word(&memory, OUT), frame);
        prop_assert_eq!(word(&memory, BAG) == options, with_bag || options == 0xcccc_cccc);
        let mut made = table(writing(Some(Stage::Blank)));
        let second = CreateNewFrame::start(lent(&mut made, &mut memory), args);
        let wrong = matches!(second, Ok(Step::Done(answer)) if answer == Answer::new(crate::refusal::code(Refusal::WrongState)));
        prop_assert!(wrong);
    }

    #[test]
    fn plain_answers(count in 1_u32.., pointer in 1_u32..) {
        let mut objects = table(writing(None));
        let mut memory = blank(OUT, 16);
        let this = ComObject(ENCODER);
        let missing = matches!(Commit::start(lent(&mut objects, &mut memory), (this,)), Ok(Step::Done(answer)) if answer == Answer::new(crate::refusal::code(Refusal::FrameMissing)));
        prop_assert!(missing);
        prop_assert!(answers(&get_container_format(lent(&mut objects, &mut memory), (this, Va::new(OUT))), 0));
        prop_assert_eq!(bytes(&memory, OUT, 16), BMP.to_vec());
        prop_assert!(refuses(&set_color_contexts(lent(&mut objects, &mut memory), (this, DataLength(0), Va::new(0))), Refusal::InvalidArgument));
        prop_assert!(set_color_contexts(lent(&mut objects, &mut memory), (this, DataLength(count), Va::new(0))).is_err());
        prop_assert!(refuses(&set_palette(lent(&mut objects, &mut memory), (this, ComObject(0))), Refusal::InvalidArgument));
        prop_assert!(refuses(&set_palette(lent(&mut objects, &mut memory), (this, ComObject(pointer))), Refusal::UnsupportedOperation));
        prop_assert!(refuses(&set_picture(lent(&mut objects, &mut memory), (this, ComObject(0))), Refusal::InvalidArgument));
        prop_assert!(set_picture(lent(&mut objects, &mut memory), (this, ComObject(pointer))).is_err());
        prop_assert!(refuses(&get_metadata_query_writer(lent(&mut objects, &mut memory), (this, Va::new(OUT))), Refusal::UnsupportedOperation));
    }
}
