//! 長い名前と短い名前の関数の性質。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
use sake_kernel32_core::files::names::NamePage;
use sake_ordered::BTreeMap;
use sake_text::Wtf8;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{LongNames, get_long_path_name_a, get_long_path_name_w, get_short_path_name_a, get_short_path_name_w, stored_name};
use crate::directories::Directories;
use crate::path::{Ending, terminated};
use crate::volume::{Kind, Volumes};

const NAME: u32 = 0x2_0000;
const OUT: u32 = 0x3_0000;

type Named = fn(&mut dyn LongNames, (Va, Va, DataLength)) -> Result<Answer, Halt>;

struct Disk {
    memory: BTreeMap<u32, u8>,
    current: HostPath,
    environment: Environment,
    stored: Wtf8,
}

impl Disk {
    fn holding(asked: &str, stored: &str) -> Disk {
        let units: Vec<u16> = asked.encode_utf16().collect();
        let mut memory: BTreeMap<u32, u8> = (NAME..).zip(terminated(&units)).collect();
        memory.extend((OUT..).take(128).map(|at| (at, 0)));
        Disk { memory, current: HostPath::new(Vec::new()), environment: Environment::default(), stored: Wtf8::from(stored) }
    }
}

impl Directories for Disk {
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

impl Volumes for Disk {
    fn kind_of(&mut self, _: &HostPath, _: Ending) -> Result<Result<Kind, WinError>, Halt> {
        Ok(Ok(Kind::File))
    }
}

impl LongNames for Disk {
    fn names(&mut self, _: &HostPath) -> Result<Vec<Wtf8>, Halt> {
        Ok(vec![self.stored.clone()])
    }
}

proptest! {
    #[test]
    fn the_long_form_takes_the_stored_spelling(name in "[a-z]{1,8}") {
        let asked = format!("C:\\{name}");
        let stored = name.to_ascii_uppercase();
        let mut disk = Disk::holding(&asked, &stored);
        prop_assert_eq!(stored_name(&mut disk, &HostPath::new(Vec::new()), &Wtf8::from(name.as_str())), Ok(Wtf8::from(stored.as_str())));
        let expected = format!("C:\\{stored}");
        let length = u32::try_from(expected.len()).unwrap();
        prop_assert_eq!(get_long_path_name_w(&mut disk, (Va::new(NAME), Va::new(OUT), DataLength(64))), Ok(Answer::new(length)));
        let written: Vec<u16> = expected.encode_utf16().collect();
        prop_assert_eq!(disk.guest().read::<2>(Va::new(OUT.saturating_add(6))).map(u16::from_le_bytes).ok(), written.get(3).copied());
        let table: [Named; 3] = [get_long_path_name_a, get_short_path_name_a, get_short_path_name_w];
        for function in table {
            let mut small = Disk::holding(&asked, &stored);
            prop_assert_eq!(function(&mut small, (Va::new(NAME), Va::new(OUT), DataLength(1))), Ok(Answer::new(length.saturating_add(1))));
        }
    }
}
