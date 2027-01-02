use crate::memory::regions::Region;
use kome::BackingId;
use proptest::prelude::*;
use sake_num::Clamped as _;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::{AccessMask, Bool32, DataLength, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::ByteSize;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::datafile::place;
use crate::handles::Object;
use crate::mapping::create::{Asked, Made, backed, create_mapping, publish};
use crate::mapping::{Facts, FileFacts, New, Sections};
use crate::sync::named::tests::World;
use crate::sync::named::{Name, NameAt, Namespace, read_name};
use crate::sync::{SectionProtect, Shared};
use crate::codepage::CodePage;

/// 試験の写像の表と実体。
#[derive(Default)]
pub(crate) struct Table {
    pub(crate) sections: BTreeMap<SectionKey, Facts>,
    pub(crate) files: BTreeMap<u32, FileFacts>,
    next: u32,
    held: BTreeSet<SectionKey>,
    closed: Vec<SectionKey>,
    pub(crate) filled: Vec<(u64, Vec<u8>)>,
    /// 読む間に書かれた中身。
    pub(crate) later: Vec<(u64, Vec<u8>)>,
    placed: Vec<(View, u32)>,
    /// 像にした中身。
    pub(crate) images: Vec<Vec<u8>>,
}

impl Sections for World {
    fn facts(&self, key: SectionKey) -> Option<Facts> {
        self.mappings.sections.get(&key).copied()
    }

    fn file(&mut self, handle: Handle) -> Option<FileFacts> {
        self.mappings.files.get(&handle.0).copied()
    }

    fn allot(&mut self, bytes: u32) -> Result<Option<BackingId>, Halt> {
        Ok(Some(self.kernel.create_backing(self.process, u64::from(bytes))?))
    }

    fn fill(&mut self, _: BackingId, offset: u64, bytes: &[u8]) -> bool {
        self.mappings.filled.push((offset, bytes.to_vec()));
        true
    }

    fn record(&mut self, New { len, protect, .. }: New) -> Result<SectionKey, Halt> {
        let key = SectionKey::new(self.mappings.next);
        self.mappings.next = self.mappings.next.saturating_add(1);
        self.mappings.sections.insert(key, Facts { protect, len, backed: false });
        Ok(key)
    }

    fn overwritten(&mut self) -> Result<Vec<(u64, Vec<u8>)>, Halt> {
        Ok(core::mem::take(&mut self.mappings.later))
    }

    fn settled(&mut self, made: Option<SectionKey>) -> Result<(), Halt> {
        if let Some(facts) = made.and_then(|key| self.mappings.sections.get_mut(&key)) {
            facts.backed = true;
        }
        Ok(())
    }

    fn imaged(&mut self, file: &[u8]) -> Result<Answer, Halt> {
        self.mappings.images.push(file.to_vec());
        Ok(Answer::fail(WinError::BAD_EXE_FORMAT, 0))
    }

    fn hold(&mut self, key: SectionKey) -> Result<(), Halt> {
        self.mappings.held.insert(key);
        Ok(())
    }

    fn handles_closed(&mut self, key: SectionKey) -> Result<(), Halt> {
        self.mappings.closed.push(key);
        Ok(())
    }

    fn place(&mut self, view: View, Region { base, len }: Region) -> Result<Result<u32, WinError>, Halt> {
        self.mappings.placed.push((view, len));
        Ok(Ok(if base == 0 { 0x40_0000 } else { base }))
    }

    fn unmap(&mut self, addr: u32) -> Result<Result<(), WinError>, Halt> {
        Ok(if addr == 0x40_0000 { Ok(()) } else { Err(WinError::INVALID_ADDRESS) })
    }

    fn flushes(&mut self, Region { base, .. }: Region) -> bool {
        base == 0x40_0000
    }
}

const NAME: u32 = 0x1000;

fn named(world: &mut World) -> Name {
    world.bytes.put(NAME, b"map\0");
    read_name(world.guest(), NameAt::Ansi(Va::new(NAME)), CodePage::Western).unwrap()
}

fn page_file(low: u32) -> Asked {
    Asked { file: Handle(u32::MAX), security: 0, protect: 0x04, high: 0, low }
}

fn made(result: Result<Made, Halt>) -> Answer {
    match result.unwrap() {
        Made::Done(answer) => answer,
        Made::Load(_) => panic!("読み込みを頼んだ"),
    }
}

proptest! {
    /// 同じ名前の写像を作ると同じ写像の新しいハンドルと ERROR_ALREADY_EXISTS、名前は最後のハンドルまで開ける。
    #[test]
    fn a_named_mapping_is_shared_until_the_last_handle(size in 1_u32..0x10_0000, again in 1_u32..0x10_0000) {
        let mut world = World::default();
        let name = named(&mut world);
        let first = made(create_mapping(&mut world, page_file(size), name));
        prop_assert_eq!(first.error, Some(WinError::SUCCESS));
        let name = named(&mut world);
        let second = made(create_mapping(&mut world, page_file(again), name));
        prop_assert_eq!(second.error, Some(WinError::ALREADY_EXISTS));
        let opened = open_file_mapping_a(&mut world, (AccessMask(0xF_001F), Bool32(0), Va::new(NAME))).unwrap();
        prop_assert_ne!(opened.value, 0);
        prop_assert_eq!(world.mappings.sections.len(), 1);
        let keys: Vec<SectionKey> = world.mappings.sections.keys().copied().collect();
        for handle in [first.value, second.value, opened.value] {
            let Some(Object::Section(key, _)) = world.handles().get(Handle(handle)) else { panic!("写像のハンドルでない") };
            prop_assert!(world.mappings.closed.is_empty());
            close(&mut world, key).unwrap();
        }
        prop_assert_eq!(&world.mappings.closed, &keys);
        world.bytes.put(NAME, b"m\0a\0p\0\0\0");
        let gone = open_file_mapping_w(&mut world, (AccessMask(4), Bool32(0), Va::new(NAME))).unwrap();
        prop_assert_eq!(gone, Answer::fail(WinError::FILE_NOT_FOUND, 0));
    }

    /// 置いた見え方は写像の中に収まり、拒む見え方は置かない。
    #[test]
    fn views_stay_inside_the_mapping(size in 1_u32..0x40_000, access in prop::sample::select(vec![0_u32, 1, 2, 4, 6, 0xF_001F]), block in 0_u32..5, length in 0_u32..0x40_000) {
        let mut world = World::default();
        let name = Name::Null;
        let mapping = Handle(made(create_mapping(&mut world, page_file(size), name)).value);
        let offset = block.saturating_mul(0x1_0000);
        let asked = (mapping, AccessMask(access), Number(0), Number(offset), ByteSize(length));
        let answer = map_view_of_file(&mut world, asked);
        let ex = map_view_of_file_ex(&mut world, (mapping, AccessMask(access), Number(0), Number(offset), DataLength(length), Va::new(0x123)));
        match answer {
            Ok(answer) if answer.value != 0 => {
                let (view, len) = world.mappings.placed[0];
                prop_assert_eq!(view.offset, offset);
                prop_assert!(u64::from(view.offset).saturating_add(u64::from(len)) <= u64::from(size).next_multiple_of(0x1000));
                prop_assert_eq!(ex.map(|answer| answer.value), Ok(0));
            }
            _ => prop_assert!(world.mappings.placed.is_empty()),
        }
        let Some(Object::Section(key, rights)) = world.handles().get(mapping) else { panic!("写像のハンドルでない") };
        if let Ok(read) = read_view(&mut world, mapping, Range { start: 0, len: 0 }) {
            prop_assert!(read.is_ok());
        }
        let direct = viewed(&mut world, (key, rights, ViewKind::Read), Range { start: 0, len: 0 }, Va::new(0));
        prop_assert_eq!(direct.map(|at| at.is_ok()), Ok(true));
    }

    /// データファイルは写像の全体の見え方だけを残し、ハンドルは残さない。
    #[test]
    fn a_data_file_leaves_only_its_view(size in 1_u32..0x40_000) {
        let mut world = World::default();
        let mapping = Handle(made(create_mapping(&mut world, page_file(size), Name::Null)).value);
        let Some(Object::Section(key, _)) = world.handles().get(mapping) else { panic!("写像のハンドルでない") };
        prop_assert_eq!(place(&mut world, (mapping, key), size), Ok(Some(0x40_0000)));
        prop_assert!(world.handles().get(mapping).is_none());
        prop_assert_eq!(&world.mappings.closed, &vec![key]);
        prop_assert_eq!(place(&mut world, (mapping, key), size), Ok(None));
    }

    /// 見え方の番地の外し方と書き出しの答え。
    #[test]
    fn unmapping_and_flushing_answer_by_address(addr in prop::sample::select(vec![0x40_0000_u32, 0x123, 0]), size: u32) {
        let mut world = World::default();
        let known = u32::from(addr == 0x40_0000);
        prop_assert_eq!(unmap_view_of_file(&mut world, (Va::new(addr),)).unwrap().value, known);
        prop_assert_eq!(flush_view_of_file(&mut world, (Va::new(addr), DataLength(size))).unwrap().value, known);
    }

    /// 同じ名前のオブジェクトがあるときは、写像ならそのハンドル、他は ERROR_INVALID_HANDLE。
    #[test]
    fn an_existing_name_answers_by_kind(size in 1_u32..0x10_000) {
        let mut world = World::default();
        let name = named(&mut world);
        let made = made(create_mapping(&mut world, page_file(size), name));
        let Some(Object::Section(key, _)) = world.handles().get(Handle(made.value)) else { panic!("写像のハンドルでない") };
        prop_assert_eq!(existing_name(&mut world, Shared::Section(key)).unwrap().error, Some(WinError::ALREADY_EXISTS));
        prop_assert!(section_handle(&mut world, key, SectionRights::Read).is_ok());
        let backing = world.allot(0x1000).unwrap().unwrap();
        let (other, second) = publish(&mut world, New { backing, len: size, protect: SectionProtect::ReadOnly, reserve: false }, None).unwrap();
        prop_assert_ne!(other.0, made.value);
        prop_assert_ne!(second, key);
    }

    /// ファイルを裏にする写像は読み込みを頼み、読み終えた中身を実体へ書いて作る。
    #[test]
    fn a_backed_mapping_keeps_the_file_contents(length in 1_u64..0x3000, data in prop::collection::vec(any::<u8>(), 1..64)) {
        let mut world = World::default();
        let file = world.handles().insert(Object::File(crate::handles::FileKey::new(1))).unwrap();
        world.mappings.files.insert(file.0, FileFacts { readable: true, writable: false, busy: false, length });
        let asked = Asked { file, security: 0, protect: 0x02, high: 0, low: 0 };
        let Made::Load(load) = create_mapping(&mut world, asked, Name::Null).unwrap() else { panic!("読み込みを頼まない") };
        prop_assert_eq!(u64::from(load.len), length);
        prop_assert!(u64::from(load.asked) <= length);
        let (answer, key) = backed(&mut world, load, std::iter::once((0, data.as_slice()))).unwrap();
        prop_assert_eq!(answer.error, Some(WinError::SUCCESS));
        prop_assert!(key.is_some());
        prop_assert_eq!(&world.mappings.filled, &vec![(0, data[..data.len().min(usize::clamped(length.next_multiple_of(0x1000)))].to_vec())]);
    }
}
