use proptest::prelude::*;
use sake_gdiplus_rules::loaded::Shape;
use sake_gdiplus_rules::status::Status;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::*;
use crate::image::calls::tests::World;
use crate::objects::answer;

proptest! {
    #[test]
    fn every_kept_format_has_a_pixel_size(shape in prop_oneof![Just(Shape::Index1), Just(Shape::Index4), Just(Shape::Index8), Just(Shape::Rgb24), Just(Shape::Rgb32), Just(Shape::Argb32)]) {
        prop_assert!(format_of(shape).has_size());
    }

    #[test]
    fn a_stream_that_is_not_readable_is_refused_or_answers_invalid(stream in 1u32..0x100, bytes in prop::collection::vec(any::<u8>(), 0..3)) {
        let mut world = World::new();
        let out = Va::new(0x40);
        let asked = LoadFromStream::start(world.state(), (Va::new(stream), out)).unwrap();
        let Step::Ask(Wanted::Read(asked_stream), next) = asked else { panic!("流れを読む頼みでない") };
        prop_assert_eq!(asked_stream, stream);
        prop_assert!(matches!(LoadFromStream::resume(world.state(), next.clone(), Got::Read(None)), Err(Halt::Refused(_))));
        let Ok(Step::Ask(Wanted::Seek { at: 0, .. }, next)) = LoadFromStream::resume(world.state(), next, Got::Read(Some(bytes))) else { panic!("読めない中身は位置を戻す") };
        let answered = LoadFromStream::resume(world.state(), next, Got::Done);
        prop_assert!(matches!(answered, Ok(Step::Done(done)) if done == answer(Status::InvalidParameter)) || matches!(answered, Err(Halt::Fault(_))));
    }

    #[test]
    fn a_null_stream_or_output_is_an_invalid_parameter(stream in 0u32..2) {
        let mut world = World::new();
        let out = Va::new(if stream == 0 { 0x40 } else { 0 });
        let answered = LoadFromStream::start(world.state(), (Va::new(stream), out));
        prop_assert!(matches!(answered, Ok(Step::Done(done)) if done == answer(Status::InvalidParameter)));
    }
}
