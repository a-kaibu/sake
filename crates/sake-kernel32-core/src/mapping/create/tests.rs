//! ファイルを裏にする写像の作成の列: 頼み・中身・読む間の書き込み。

use proptest::prelude::*;
use sake_winapi::args::{Ansi, Wide};

use super::*;
use crate::handles::FileKey;
use crate::sync::named::Namespace as _;
use crate::sync::named::tests::World;

/// 名前の番地。
const NAME: u32 = 0x1000;

type Ran = Result<Step<Contents, Load>, Halt>;

fn start(world: &mut World, wide: bool, args: Args) -> Ran {
    if wide { CreateFileMapping::<Wide>::start(world, args) } else { CreateFileMapping::<Ansi>::start(world, args) }
}

proptest! {
    /// 中身を読み終えた写像は、中身の後に読む間の書き込みを重ね、ファイルを裏にする。読む間に同じ名前の写像ができていれば、そのハンドルを返して何も書かない。
    #[test]
    fn a_read_mapping_shows_later_writes(length in 1_u32..0x3000, offset in 0_u64..0x800, wide in any::<bool>(), raced in any::<bool>(), failed in any::<bool>()) {
        let mut world = World::default();
        let name: Vec<u8> = if wide { "map\0".encode_utf16().flat_map(u16::to_le_bytes).collect() } else { b"map\0".to_vec() };
        world.bytes.put(NAME, &name);
        let file = world.handles().insert(Object::File(FileKey::new(1))).unwrap();
        world.mappings.files.insert(file.0, FileFacts { readable: true, writable: false, busy: false, length: u64::from(length) });
        let asked = |file, protect, low| (file, SecurityIn::narrow(Va::new(0)), Protection(protect), Number(0), Number(low), Va::new(NAME));
        let Step::Ask(contents, load) = start(&mut world, wide, asked(file, 2, 0))? else { return Err(TestCaseError::fail("中身を頼まない")) };
        prop_assert_eq!(contents, Contents { file, asked: length, len: length });
        if raced {
            prop_assert!(matches!(start(&mut world, wide, asked(Handle(u32::MAX), 4, 0x1000))?, Step::Done(_)));
        }
        let later = (offset, vec![7; 4]);
        world.mappings.later = vec![later.clone()];
        let read = vec![1; 4];
        let reply = if failed { Err(Kernel32Case::FileMappingReadFailed) } else { Ok(read.clone()) };
        let ran = CreateFileMapping::<Ansi>::resume(&mut world, load, reply);
        if failed {
            prop_assert!(matches!(ran, Err(Halt::Refused(_))));
            return Ok(());
        }
        let Step::Done(answer) = ran? else { return Err(TestCaseError::fail("二度頼む")) };
        prop_assert_eq!(answer.error, Some(if raced { WinError::ALREADY_EXISTS } else { WinError::SUCCESS }));
        prop_assert_eq!(&world.mappings.filled, &if raced { Vec::new() } else { vec![(0, read), later] });
        prop_assert_eq!(world.mappings.sections.values().filter(|facts| facts.backed).count(), usize::from(!raced));
    }

    /// 像の写像はファイルの全体を読んで像にし、答えはそのまま返す。読む間に書いたファイルの像は扱わない。
    #[test]
    fn an_image_is_made_of_the_whole_file(length in 1_u32..0x3000, written in any::<bool>()) {
        let mut world = World::default();
        let file = world.handles().insert(Object::File(FileKey::new(1))).unwrap();
        world.mappings.files.insert(file.0, FileFacts { readable: true, writable: false, busy: false, length: u64::from(length) });
        let args = (file, SecurityIn::narrow(Va::new(0)), Protection(IMAGE_READONLY), Number(0), Number(0), Va::new(0));
        let Step::Ask(contents, load) = start(&mut world, false, args)? else { return Err(TestCaseError::fail("中身を頼まない")) };
        prop_assert_eq!(contents, Contents { file, asked: length, len: length });
        world.mappings.later = if written { vec![(0, vec![7])] } else { Vec::new() };
        let ran = CreateFileMapping::<Ansi>::resume(&mut world, load, Ok(vec![1; 4]));
        if written {
            prop_assert!(matches!(ran, Err(Halt::Refused(_))));
        } else {
            prop_assert!(matches!(ran?, Step::Done(answer) if answer.error == Some(WinError::BAD_EXE_FORMAT)));
        }
        prop_assert_eq!(world.mappings.images, if written { Vec::new() } else { vec![vec![1; 4]] });
        prop_assert!(world.mappings.sections.is_empty());
    }
}
