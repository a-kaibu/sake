use proptest::prelude::*;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::handles::FileKey;
use sake_winapi::args::GpCollection;
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::font::calls::new_private_collection;
use crate::font::calls::tests::World;
use crate::testing::{BASE, Mapped, PLACES};

proptest! {
    #[test]
    fn a_font_file_needs_a_collection_and_a_name(data in prop::collection::vec(any::<u8>(), 0..4)) {
        let mut world = World::default();
        let mut memory = Mapped::new(&[0; PLACES]);
        let null = AddFontFile::start(world.state(&mut memory), (GpCollection(0), Va::new(BASE)));
        prop_assert!(matches!(null, Ok(Step::Done(done)) if done == answer(Status::InvalidParameter)));
        new_private_collection(world.state(&mut memory), (Va::new(BASE),)).unwrap();
        let collection = GpCollection(memory.read(BASE).unwrap());
        let name = Va::new(BASE.wrapping_add(128));
        memory.put(name.get(), &[b'a', 0, 0, 0]).unwrap();
        let Ok(Step::Ask(Wanted::Open { writers: true, .. }, next)) = AddFontFile::start(world.state(&mut memory), (collection, name)) else { panic!("開く頼みでない") };
        let file: FileKey = sake_save::read(&sake_save::write(&1u32)).unwrap();
        let bytes = u64::try_from(data.len()).unwrap();
        let added = AddFontFile::resume(world.state(&mut memory), next, Got::Read { file, data });
        let Ok(Step::Ask(Wanted::Finish { read, .. }, next)) = added else { panic!("閉じる頼みでない") };
        prop_assert_eq!(read, bytes);
        let closed = AddFontFile::resume(world.state(&mut memory), next, Got::Done);
        prop_assert!(matches!(closed, Ok(Step::Done(done)) if done.value == Status::Ok.code()));
    }
}
