//! ディレクトリの名前を読む関数の性質。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::{Environment, Text};
use sake_ordered::BTreeMap;
use sake_text::Wtf8;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::path::terminated;

use super::{Directories, Out, get_current_directory_a, get_current_directory_w, get_system_directory_a, get_system_directory_w, get_system_wow64_directory_a, get_system_wow64_directory_w, get_temp_path_a, get_temp_path_w, get_windows_directory_a, get_windows_directory_w, write_name};

const BUFFER: u32 = 0x2_0000;
const ROOM: u32 = 512;

struct World {
    memory: BTreeMap<u32, u8>,
    current: HostPath,
    environment: Environment,
}

impl World {
    fn new(current: &str) -> World {
        let mut memory = BTreeMap::new();
        for at in BUFFER..BUFFER.saturating_add(ROOM) {
            memory.insert(at, 0xAA);
        }
        World { memory, current: HostPath::new(vec![Wtf8::from(current)]), environment: Environment::default() }
    }

    fn set(&mut self, name: &str, value: &str) {
        let text = |text: &str| Text::from_bytes(text.as_bytes().to_vec(), CodePage::Western).unwrap();
        self.environment.set(text(name), Some(text(value)), CodePage::Western).unwrap();
    }

    fn bytes(&self, len: usize) -> Vec<u8> {
        self.memory.range(BUFFER..).take(len).map(|(_, byte)| *byte).collect()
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

    fn environment(&self) -> &Environment {
        &self.environment
    }
}

fn wide(text: &str) -> Vec<u8> {
    terminated(&text.encode_utf16().collect::<Vec<u16>>())
}

fn ansi(text: &str) -> Vec<u8> {
    [text.as_bytes(), &[0]].concat()
}

type Sized = fn(&mut dyn Directories, (DataLength, Va)) -> Result<Answer, Halt>;
type Placed = fn(&mut dyn Directories, (Va, DataLength)) -> Result<Answer, Halt>;

fn checked(world: &World, size: u32, name: &[u8], length: u32, answer: Result<Answer, Halt>) {
    if length < size {
        assert_eq!(answer, Ok(Answer::new(length)));
        assert_eq!(world.bytes(name.len()), name);
    } else {
        assert_eq!(answer, Ok(Answer::new(length.saturating_add(1))));
        assert_eq!(world.bytes(1), [0xAA]);
    }
}

proptest! {
    #[test]
    fn current_directory_is_written_when_it_fits(dir in "[a-z]{1,8}", size in 0_u32..32) {
        let name = format!("C:\\{dir}");
        let table: [(Sized, Vec<u8>); 2] = [(get_current_directory_a, ansi(&name)), (get_current_directory_w, wide(&name))];
        for (function, text) in table {
            let mut world = World::new(&dir);
            let answer = function(&mut world, (DataLength(size), Va::new(BUFFER)));
            checked(&world, size, &text, u32::try_from(name.len()).unwrap(), answer);
        }
    }

    #[test]
    fn system_directories_are_written_when_they_fit(size in 0_u32..48) {
        let table: [(Placed, Placed, &str); 3] = [
            (get_windows_directory_a, get_windows_directory_w, "C:\\Windows"),
            (get_system_directory_a, get_system_directory_w, "C:\\Windows\\system32"),
            (get_system_wow64_directory_a, get_system_wow64_directory_w, "C:\\Windows\\SysWOW64"),
        ];
        for (narrow, broad, name) in table {
            for (function, text) in [(narrow, ansi(name)), (broad, wide(name))] {
                let mut world = World::new("x");
                let answer = function(&mut world, (Va::new(BUFFER), DataLength(size)));
                checked(&world, size, &text, u32::try_from(name.len()).unwrap(), answer);
            }
        }
    }

    #[test]
    fn temp_path_follows_the_variables(dir in "[a-z]{1,8}", first in 0_usize..3, size in 32_u32..64) {
        let mut world = World::new("base");
        let names = ["TMP", "TEMP", "USERPROFILE"];
        for (name, value) in names.iter().enumerate().skip(first).map(|(at, name)| (name, format!("D:\\{dir}{at}"))) {
            world.set(name, &value);
        }
        let expected = format!("D:\\{dir}{first}\\");
        let length = u32::try_from(expected.len()).unwrap();
        let narrow = get_temp_path_a(&mut world, (DataLength(size), Va::new(BUFFER)));
        prop_assert_eq!(narrow, Ok(Answer::new(length)));
        prop_assert_eq!(world.bytes(expected.len().saturating_add(1)), ansi(&expected));
        let broad = get_temp_path_w(&mut world, (DataLength(size), Va::new(BUFFER)));
        prop_assert_eq!(broad, Ok(Answer::new(length)));
        let mut whole = wide(&expected);
        whole.resize(usize::try_from(size).unwrap().saturating_mul(2), 0);
        prop_assert_eq!(world.bytes(whole.len()), whole);
    }

    #[test]
    fn a_temp_buffer_too_small_is_zeroed(dir in "[a-z]{4,8}", size in 1_u32..4) {
        let mut world = World::new("base");
        let value = format!("D:\\{dir}");
        world.set("TMP", &value);
        let answer = get_temp_path_w(&mut world, (DataLength(size), Va::new(BUFFER)));
        prop_assert_eq!(answer, Ok(Answer::new(u32::try_from(value.len()).unwrap().saturating_add(2))));
        let zeros = vec![0; usize::try_from(size).unwrap().saturating_mul(2)];
        prop_assert_eq!(world.bytes(zeros.len()), zeros);
    }

    #[test]
    fn a_null_buffer_with_a_size_is_refused(size in 1_u32..1000) {
        let mut world = World::new("base");
        let refused = write_name(world.guest(), Out { buffer: Va::new(0), size }, 1, &[0x61, 0]);
        prop_assert_eq!(refused, Err(Halt::Refused(Kernel32Case::NullBufferNonzeroSize.into())));
        let empty = get_temp_path_w(&mut world, (DataLength(size), Va::new(0)));
        prop_assert_eq!(empty, Err(Halt::Refused(Kernel32Case::NullBufferNonzeroSize.into())));
    }
}
