//! ドライブと volume の関数の性質。

use proptest::prelude::*;
use sake_host::{FoldedPath, HostPath, StorageError};
use sake_kernel32_core::files::attributes::Marks;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::files::names::NamePage;
use sake_ordered::BTreeMap;
use sake_text::Wtf8;
use sake_winapi::args::{Capacity, DataLength};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Kind, Volumes, read_text, get_disk_free_space_ex_w, get_drive_type_w, get_logical_drive_strings_a, get_logical_drive_strings_w, get_logical_drives, get_volume_information_w, refused_open};
use crate::directories::Directories;
use crate::files::Files;
use crate::watches::Kinds;
use crate::path::{MAX_PATH_CHARS, Ending, terminated};

pub(crate) const NAME: u32 = 0x2_0000;
pub(crate) const OUT: u32 = 0x3_0000;

type Strings = fn(&mut dyn Volumes, (Capacity, Va)) -> Result<Answer, Halt>;

pub(crate) struct World {
    pub(crate) memory: BTreeMap<u32, u8>,
    pub(crate) current: HostPath,
    environment: Environment,
    found: Result<Kind, WinError>,
    pub(crate) listed: Vec<Wtf8>,
    /// 覚えた属性と、知らせた変化。
    pub(crate) marks: BTreeMap<FoldedPath, Marks>,
    pub(crate) changes: Vec<Kinds>,
    /// 開いたファイルの表と、記憶域の答え。
    pub(crate) table: Files,
    pub(crate) storage: Result<(), StorageError>,
    pub(crate) finds: crate::searching::finds::Finds,
    /// 開いている資源の書き換え。
    pub(crate) updates: crate::resupdate::Updates,
}

pub(crate) use crate::testing::path;

impl World {
    pub(crate) fn new(name: &str, found: Result<Kind, WinError>) -> World {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut memory: BTreeMap<u32, u8> = (NAME..).zip(terminated(&units)).collect();
        memory.extend((OUT..).take(0x400).map(|at| (at, 0xAA)));
        World { memory, current: HostPath::new(vec![Wtf8::from("base")]), environment: Environment::default(), found, listed: Vec::new(), marks: BTreeMap::new(), changes: Vec::new(), table: Files::default(), storage: Ok(()), finds: crate::searching::finds::Finds::default(), updates: crate::resupdate::Updates::default() }
    }

    fn word(&mut self, offset: u32) -> u32 {
        self.guest().read::<4>(Va::new(OUT.saturating_add(offset))).map(u32::from_le_bytes).unwrap()
    }
}

impl Directories for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn current_dir(&self) -> &HostPath {
        &self.current
    }

    fn name_page(&self) -> NamePage {
        NamePage::ansi(CodePage::Western)
    }

    fn environment(&self) -> &Environment {
        &self.environment
    }
}

impl Volumes for World {
    fn kind_of(&mut self, _: &HostPath, _: Ending) -> Result<Result<Kind, WinError>, Halt> {
        Ok(self.found)
    }
}

proptest! {
    #[test]
    fn both_forms_read_the_same_name(name in "[a-z]{0,270}") {
        let units: Vec<u16> = name.encode_utf16().collect();
        for chars in [Encoding::Ansi, Encoding::Wide] {
            let mut world = World::new("", Ok(Kind::File));
            let bytes: Vec<u8> = match chars {
                Encoding::Ansi => name.bytes().chain([0]).collect(),
                Encoding::Wide => units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect(),
            };
            world.memory.extend((NAME..).zip(bytes));
            let read = read_text(&mut world, Va::new(NAME), chars);
            if name.len() <= MAX_PATH_CHARS {
                prop_assert_eq!(read, Ok(units.clone()));
            } else {
                prop_assert!(matches!(read, Err(Halt::Refused(_))));
            }
            prop_assert!(matches!(read_text(&mut world, Va::new(0), chars), Err(Halt::Refused(_))));
        }
    }

    #[test]
    fn a_folder_under_the_drive_is_fixed(dir in "d[a-z]{0,7}") {
        let name = format!("C:\\{dir}\\");
        let mut world = World::new(&name, Ok(Kind::Directory));
        let answer = get_drive_type_w(&mut world, (Va::new(NAME),));
        prop_assert_eq!(answer, Ok(Answer::fail(WinError::NOT_A_REPARSE_POINT, 3)));
        let mut absent = World::new(&name, Err(WinError::PATH_NOT_FOUND));
        prop_assert_eq!(get_drive_type_w(&mut absent, (Va::new(NAME),)), Ok(Answer::new(1)));
    }

    #[test]
    fn the_free_bytes_are_written_for_the_root(with_total in any::<bool>()) {
        let mut world = World::new("C:\\", Ok(Kind::Directory));
        let total = if with_total { OUT.saturating_add(8) } else { 0 };
        let answer = get_disk_free_space_ex_w(&mut world, (Va::new(NAME), Va::new(OUT), Va::new(total), Va::new(0)));
        prop_assert_eq!(answer, Ok(Answer::new(1)));
        prop_assert_eq!(world.word(4), 8);
        prop_assert_eq!(world.word(8), if with_total { 0 } else { 0xAAAA_AAAA });
    }

    #[test]
    fn drive_strings_fit_or_report_the_size(size in 0_u32..10) {
        let table: [(Strings, u32); 2] = [(get_logical_drive_strings_a, 1), (get_logical_drive_strings_w, 2)];
        for (function, width) in table {
            let mut world = World::new("C:\\", Ok(Kind::Directory));
            let answer = function(&mut world, (Capacity(size), Va::new(OUT))).unwrap();
            if size > 4 {
                prop_assert_eq!(answer, Answer::new(4));
                prop_assert_eq!(world.memory.get(&OUT.saturating_add(width.saturating_mul(4))), Some(&0));
            } else {
                prop_assert_eq!(answer, Answer::new(5));
            }
        }
    }

    #[test]
    fn volume_information_of_the_root(size in 8_u32..32) {
        let mut world = World::new("C:\\", Ok(Kind::Directory));
        let label = Va::new(OUT);
        let asked = (Va::new(NAME), label, DataLength(size), Va::new(OUT.saturating_add(64)), Va::new(0), Va::new(0), Va::new(0), DataLength(0));
        prop_assert_eq!(get_volume_information_w(&mut world, asked), Ok(Answer::new(1)));
        prop_assert_eq!(world.word(64), 0x5A4B_4531);
    }

    #[test]
    fn only_c_is_a_drive(_unused in any::<bool>()) {
        let mut world = World::new("C:\\", Ok(Kind::Directory));
        prop_assert_eq!(get_logical_drives(&mut world, ()), Ok(Answer::new(4)));
        prop_assert_eq!(refused_open(sake_host::StorageError::IsDirectory), Some(Ok(Kind::Directory)));
        prop_assert_eq!(refused_open(sake_host::StorageError::Failed), None);
    }
}
