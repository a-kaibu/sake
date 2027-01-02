//! ファイルの版の情報の関数の性質。

use proptest::prelude::*;
use sake_host::{FoldedPath, HostPath};
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::resources::Screen;
use sake_winapi::args::{Ansi, Wide};
use sake_winapi::encoding::Form;
use sake_ordered::BTreeMap;
use sake_pe::{Data, Key, Resources};
use sake_winapi::args::{Capacity, Reserved};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winfiles::directories::Directories as _;
use sake_winfiles::searching::sole::SoleTree;
use sake_winfiles::whole::{ReadWhole, Unread};

use super::otherfile::{info_of, signed};
use super::shrink::{Shrunk, shrink};
use super::{Ask, Files, Info, Own, OwnInfo, Query, Size};
use crate::answers::full_size;
use crate::tree::tests::measured_tree;
use crate::{SIGNATURE, VersionCase};

const NAME: u32 = 0x1000;
const HANDLE: u32 = 0x2000;
const DATA: u32 = 0x3000;
const IMAGE: u32 = 0x8000;
/// 呼ぶ前のバイト。
const BEFORE: u8 = 0xAA;

struct World {
    names: SoleTree<BTreeMap<u32, u8>>,
}

impl World {
    fn new(name: &str, wide: bool) -> World {
        let mut world = World { names: SoleTree::new(BTreeMap::new()) };
        let mut spelled = Vec::new();
        for unit in name.encode_utf16().chain([0]) {
            let [low, high] = unit.to_le_bytes();
            spelled.push(low);
            if wide {
                spelled.push(high);
            }
        }
        for (at, bytes) in [(NAME, spelled), (HANDLE, vec![BEFORE; 4]), (DATA, vec![BEFORE; 0x1000]), (IMAGE, measured_tree())] {
            world.names.process.memory.extend((at..).zip(bytes));
        }
        world
    }

    fn bytes(&mut self, at: u32, len: usize) -> Vec<u8> {
        let mut read = vec![0; len];
        self.names.guest().read_into(Va::new(at), &mut read).unwrap();
        read
    }

    fn files(&mut self, info: OwnInfo) -> Files<'_> {
        Files { names: &mut self.names, own: Own { file: own_file(), info } }
    }
}

fn own_file() -> FoldedPath {
    HostPath::new(vec!["game.exe".into()]).folded()
}

fn tree_len() -> u32 {
    u32::try_from(measured_tree().len()).unwrap()
}

fn own_tree() -> OwnInfo {
    OwnInfo::At(Va::new(IMAGE), tree_len())
}

fn size_of<F: Form>(world: &mut World, info: OwnInfo) -> Result<Step<ReadWhole, Query>, Halt> {
    Ask::<F, Size>::start(world.files(info), (Va::new(NAME), Va::new(HANDLE)))
}

fn info_into<F: Form>(world: &mut World, size: u32) -> Result<Step<ReadWhole, Query>, Halt> {
    Ask::<F, Info>::start(world.files(own_tree()), (Va::new(NAME), Reserved(0), Capacity(size), Va::new(DATA)))
}

fn done(step: Result<Step<ReadWhole, Query>, Halt>) -> Answer {
    match step {
        Ok(Step::Done(answer)) => answer,
        Ok(Step::Ask(..)) | Err(_) => panic!("答えていない"),
    }
}

fn refusal(case: VersionCase) -> Halt {
    Halt::Refused(case.into())
}

#[test]
fn the_running_image_answers_without_reading_a_file() {
    for (name, info, expected) in [
        ("game.exe", own_tree(), Answer::fail(WinError::SUCCESS, full_size(tree_len()))),
        ("GAME.EXE", own_tree(), Answer::fail(WinError::SUCCESS, full_size(tree_len()))),
        ("game.exe", OwnInfo::Absent, Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0)),
    ] {
        let mut world = World::new(name, false);
        assert_eq!(done(size_of::<Ansi>(&mut world, info)), expected);
        assert_eq!(world.bytes(HANDLE, 4), [0; 4]);
        let mut world = World::new(name, true);
        assert_eq!(done(size_of::<Wide>(&mut world, info)), expected);
    }
}

#[test]
fn a_file_that_cannot_be_read_tells_why() {
    let told = [
        (Unread::Missing, Ok(WinError::FILE_NOT_FOUND)),
        (Unread::Empty, Ok(WinError::RESOURCE_DATA_NOT_FOUND)),
        (Unread::NoDirectory, Ok(WinError::FILE_NOT_FOUND)),
        (Unread::Unopenable, Err(refusal(VersionCase::UnopenableFile))),
        (Unread::Shared, Ok(WinError::RESOURCE_DATA_NOT_FOUND)),
        (Unread::TooLarge, Err(refusal(VersionCase::UnopenableFile))),
        (Unread::NoResources, Err(refusal(VersionCase::UnopenableFile))),
        (Unread::Changed, Err(refusal(VersionCase::UnopenableFile))),
    ];
    for (why, expected) in told {
        let mut world = World::new("other.dll", false);
        let Ok(Step::Ask(ReadWhole { path, .. }, query)) = size_of::<Ansi>(&mut world, own_tree()) else { panic!("読まない") };
        assert_eq!(path, HostPath::new(vec!["other.dll".into()]));
        assert_eq!(world.bytes(HANDLE, 4), [0; 4]);
        let answer = Ask::<Ansi, Size>::resume(world.files(own_tree()), query, Err(why));
        match (answer, expected) {
            (Ok(Step::Done(answer)), Ok(error)) => assert_eq!(answer, Answer::fail(error, 0)),
            (Err(halt), Err(refused)) => assert_eq!(halt, refused),
            (Ok(_), Err(_)) | (Err(_) | Ok(Step::Ask(..)), Ok(_)) => panic!("{why:?} の答えが違う"),
        }
    }
}

#[test]
fn an_unmeasured_language_of_the_image_stops() {
    let mut world = World::new("game.exe", false);
    assert!(matches!(size_of::<Ansi>(&mut world, OwnInfo::Unmeasured), Err(halt) if halt == refusal(VersionCase::UnmeasuredLanguage)));
}

#[test]
fn names_that_lead_to_no_file_answer_without_reading() {
    for (name, error) in [
        ("", WinError::RESOURCE_DATA_NOT_FOUND),
        ("C:\\dir", WinError::RESOURCE_DATA_NOT_FOUND),
        ("C:\\dir\\", WinError::RESOURCE_DATA_NOT_FOUND),
        ("C:\\none\\a.dll", WinError::FILE_NOT_FOUND),
        ("C:\\dir\\a<b.dll", WinError::FILE_NOT_FOUND),
    ] {
        let mut world = World::new(name, false);
        world.names.place(&HostPath::new(vec!["dir".into(), "file".into()]));
        assert_eq!(done(size_of::<Ansi>(&mut world, own_tree())), Answer::fail(error, 0), "{name}");
        assert_eq!(world.bytes(HANDLE, 4), [0; 4]);
    }
}

proptest! {
    /// 版の情報は番地がイメージの中になる。番地は 2^32 で回る。
    #[test]
    fn the_version_of_the_image_is_found(image in any::<u32>(), rva in any::<u32>(), size in any::<u32>()) {
        let mut entries = BTreeMap::new();
        entries.insert((Key::Id(16), Key::Id(1)), vec![Data { language: 0, rva, size, entry: 0 }]);
        let found = OwnInfo::of(Va::new(image), Some(&Resources::of(entries)), CodePage::Western);
        prop_assert_eq!(found, OwnInfo::At(Va::new(image.wrapping_add(rva)), size));
        prop_assert_eq!(OwnInfo::of(Va::new(image), None, CodePage::Western), OwnInfo::Absent);
    }

    /// 入れ物の大きさだけで、写すか、断るか、止まるかが決まる。写すとき以外は入れ物に触らない。
    #[test]
    fn the_size_of_the_room_decides(size in prop_oneof![0_u32..0x1000, Just(full_size(tree_len())), Just(tree_len())]) {
        let mut world = World::new("game.exe", false);
        let answer = info_into::<Ansi>(&mut world, size);
        let mut expected = vec![BEFORE; 0x1000];
        if size == full_size(tree_len()) {
            prop_assert_eq!(done(answer), Answer::fail(WinError::SUCCESS, 1));
            let mut copied = measured_tree();
            copied.extend_from_slice(&SIGNATURE);
            expected.splice(..copied.len(), copied);
        } else {
            let mut resource = measured_tree();
            if size > full_size(tree_len()) {
                prop_assert_eq!(done(answer), Answer::fail(WinError::SUCCESS, 1));
                resource.extend_from_slice(&SIGNATURE);
                expected.splice(..resource.len(), resource);
            } else {
                match shrink(&resource, size).expect("固定情報がある") {
                    Shrunk::Short => prop_assert_eq!(done(answer), Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)),
                    Shrunk::Cut(written) => {
                        prop_assert_eq!(done(answer), Answer::fail(WinError::INVALID_DATA, 0));
                        expected.splice(..written.len(), written);
                    }
                    Shrunk::Fitted(written) => {
                        prop_assert_eq!(done(answer), Answer::fail(WinError::SUCCESS, 1));
                        expected.splice(..written.len(), written);
                    }
                }
            }
        }
        prop_assert_eq!(world.bytes(DATA, 0x1000), expected);
    }

    /// 印の無いどのバイト列も PE でないファイルの答えで、印のあるものも落ちない。
    #[test]
    fn any_file_is_answered(mut file in proptest::collection::vec(any::<u8>(), 0..0x200), marked in any::<bool>()) {
        if marked && file.len() >= 0x48 {
            file.splice(..2, *b"MZ");
            file.splice(0x3C..0x40, 0x44_u32.to_le_bytes());
            file.splice(0x44..0x48, *b"PE\0\0");
            prop_assert!(signed(&file));
        }
        let found = info_of(&file, Screen(0x409));
        if !signed(&file) {
            prop_assert_eq!(found, Ok(Err(WinError::RESOURCE_DATA_NOT_FOUND)));
        }
    }
}
