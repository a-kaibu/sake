use proptest::prelude::*;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::handles::FileKey;
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::image::calls::tests::World;
use crate::objects::answer;

proptest! {
    #[test]
    fn a_null_name_or_output_is_an_invalid_parameter(which in 0u32..2) {
        let mut world = World::new();
        let (name, out) = if which == 0 { (0, 0x40) } else { (0x40, 0) };
        let answered = LoadImageFile::start(world.state(), (Va::new(name), Va::new(out)));
        prop_assert!(matches!(answered, Ok(Step::Done(done)) if done == answer(Status::InvalidParameter)));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_closed_and_refused(junk in prop::collection::vec(any::<u8>(), 0..3), create: bool) {
        let mut world = World::new();
        let failure = if create { Status::InvalidParameter } else { Status::OutOfMemory };
        let args = (Va::new(0x40), Va::new(0x80));
        let started = if create { CreateBitmapFile::start(world.state(), args) } else { LoadImageFile::start(world.state(), args) };
        let Ok(Step::Ask(Wanted::Open { writers: false, .. }, next)) = started else { panic!("開く頼みでない") };
        let file: FileKey = sake_save::read(&sake_save::write(&1u32)).unwrap();
        let Ok(Step::Ask(Wanted::Finish { read: 0, .. }, next)) = LoadImageFile::resume(world.state(), next, Got::Read { file, data: junk }) else { panic!("閉じる頼みでない") };
        let answered = LoadImageFile::resume(world.state(), next, Got::Done);
        prop_assert!(matches!(answered, Ok(Step::Done(done)) if done.value == failure.code()));
    }
}
