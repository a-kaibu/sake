//! ディレクトリの名前を読む関数の性質。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::{Environment, Text};
use sake_kernel32_core::files::names::NamePage;
use sake_winapi::error::WinError;
use sake_winapi::portable::WordOut;
use sake_ordered::BTreeMap;
use sake_text::Wtf8;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::path::terminated;

use super::{Directories, Out, full_name, full_units, get_full_path_name_a, get_full_path_name_w, get_current_directory_a, get_current_directory_w, get_system_directory_a, get_system_directory_w, get_system_wow64_directory_a, get_system_wow64_directory_w, get_temp_path_a, get_temp_path_w, get_windows_directory_a, get_windows_directory_w, write_name};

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

    fn name_page(&self) -> NamePage {
        NamePage::ansi(CodePage::Western)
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
    fn current_directory_is_written_when_it_fits(dir in "d[a-z]{0,7}", size in 0_u32..32) {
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
    fn temp_path_follows_the_variables(dir in "d[a-z]{0,7}", first in 0_usize..3, size in 32_u32..64) {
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

    #[test]
    fn a_relative_name_is_joined_to_the_current_directory(dir in "d[a-z]{0,7}", stem in "d[a-z]{0,7}", size in 1_u32..48) {
        let expected = format!("C:\\{dir}\\{stem}");
        let length = u32::try_from(expected.len()).unwrap();
        let asked = Va::new(BUFFER.saturating_add(128));
        let part = Va::new(BUFFER.saturating_add(256));
        for wide_name in [false, true] {
            let mut world = World::new(&dir);
            let name = if wide_name { wide(&stem) } else { ansi(&stem) };
            world.guest().write(asked, &name).unwrap();
            let args = (asked, DataLength(size), Va::new(BUFFER), WordOut::narrow(part));
            let answer = if wide_name { get_full_path_name_w(&mut world, args) } else { get_full_path_name_a(&mut world, args) };
            if length < size {
                prop_assert_eq!(answer, Ok(Answer::new(length)));
                let written = if wide_name { wide(&expected) } else { ansi(&expected) };
                prop_assert_eq!(world.bytes(written.len()), written);
                let unit = if wide_name { 2 } else { 1 };
                let file = u32::try_from(expected.len().saturating_sub(stem.len())).unwrap().saturating_mul(unit);
                prop_assert_eq!(world.guest().read::<4>(part).map(u32::from_le_bytes), Ok(BUFFER.saturating_add(file)));
            } else {
                prop_assert_eq!(answer, Ok(Answer::new(length.saturating_add(1))));
            }
        }
    }

    #[test]
    fn a_null_name_is_invalid(size in 0_u32..64) {
        let mut world = World::new("base");
        let args = (Va::new(0), DataLength(size), Va::new(BUFFER), WordOut::narrow(Va::new(0)));
        prop_assert_eq!(get_full_path_name_a(&mut world, args), Ok(Answer::fail(WinError::INVALID_NAME, 0)));
        prop_assert_eq!(get_full_path_name_w(&mut world, args), Ok(Answer::fail(WinError::INVALID_NAME, 0)));
    }

    #[test]
    fn the_ansi_full_name_is_the_folded_units(dir in "d[a-z]{0,7}", stem in "d[a-z]{0,7}") {
        let current = HostPath::new(vec![Wtf8::from(dir.as_str())]);
        let page = NamePage::ansi(CodePage::Western);
        let units: Vec<u16> = stem.encode_utf16().collect();
        let folded = full_units(&units, &current).unwrap();
        let named = full_name(stem.as_bytes(), page, &current).unwrap().unwrap();
        prop_assert_eq!(named.bytes, folded.bytes.iter().map(|unit| u8::try_from(*unit).unwrap()).collect::<Vec<u8>>());
        prop_assert_eq!(named.part, folded.part);
    }
}

#[test]
fn ansi_path_names_stop_at_the_original_limit_and_fault() {
    use sake_winapi::guest::Access;
    use sake_kernel32_core::files::chars::Chars;
    use crate::path::{MAX_PATH_CHARS, Ending, reading::read_path};

    let mut world = World::new("base");
    let at = Va::new(BUFFER);
    let limit = MAX_PATH_CHARS.saturating_add(1);
    world.memory.clear();
    for (index, byte) in b"written.txt\0".iter().copied().enumerate() {
        world.memory.insert(BUFFER.strict_add(u32::try_from(index).unwrap()), byte);
    }
    // The byte after the NUL is unmapped. Do not probe it.
    assert_eq!(world.ansi_path_name(at, limit), Ok(Some(b"written.txt".iter().copied().collect())));
    let expected = HostPath::new(vec![Wtf8::from("base"), Wtf8::from("written.txt")]);
    assert_eq!(read_path(&mut world, at, Chars::Ansi), Ok(Ok((expected, Ending::Name))));
    assert_eq!(world.ansi_path_name(at, 11), Ok(None));
    world.memory.remove(&BUFFER.strict_add(11));
    assert!(matches!(world.ansi_path_name(at, limit), Err(Halt::Fault(fault)) if fault.addr == BUFFER.strict_add(11) && fault.access == Access::Read));
    world.memory.clear();
    for index in 0..u32::try_from(limit).unwrap() {
        world.memory.insert(BUFFER.strict_add(index), b'a');
    }
    assert_eq!(world.ansi_path_name(at, limit), Ok(None));
    assert_eq!(read_path(&mut world, at, Chars::Ansi), Err(Halt::Refused(Kernel32Case::NameOverMaxPath.into())));
}
