use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::{CommandLines, PathSource, ProcessFacts, TablePath, get_module_file_name_a, get_module_file_name_w, path_source};
use crate::codepage::CodePage;
use crate::process::Startup;
use crate::testing::process;

const BUFFER: u32 = 0x1000;

struct World {
    memory: BTreeMap<u32, u8>,
    process: sake_winapi::guest::ProcessId,
    path: String,
}

impl ProcessFacts for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }

    fn command_lines(&self) -> CommandLines {
        CommandLines { narrow: 1, wide: 2 }
    }

    fn image_path(&self, module: Hinstance) -> Option<sake_winapi::guest::Short<u8>> {
        (module.0 == 0).then(|| sake_winapi::guest::Short::from_slice(self.path.as_bytes()))
    }

    fn table_path(&self, _: Hinstance) -> TablePath<'_> {
        TablePath::NotTable
    }

    fn image_base(&self) -> u32 {
        0x0040_0000
    }

    fn exe_path(&self) -> &str {
        &self.path
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn startup(&self, _: Encoding) -> Startup {
        Startup { desktop: 0, title: 0, input: 0, output: 0, error: 0, flags: 0, show: 0 }
    }
}

proptest! {
    /// 名前が収まれば長さを返して最後のエラーを消し、収まらなければ大きさを返して ERROR_INSUFFICIENT_BUFFER。無いモジュールは書かない。
    #[test]
    fn the_module_name_fits_or_is_cut(name in "[a-z]{1,20}", size in 0_u32..30, wide: bool, module in 0_u32..2) {
        let (_kernel, id) = process();
        let mut world = World { memory: BTreeMap::new(), process: id, path: name.clone() };
        world.memory.extend((BUFFER..).take(0x100).map(|at| (at, 0xEE)));
        let args = (Hinstance(module), Va::new(BUFFER), DataLength(size));
        let answer = if wide { get_module_file_name_w(&mut world, args) } else { get_module_file_name_a(&mut world, args) };
        let answer = answer.map_err(|_| TestCaseError::fail("halt"))?;
        let length = u32::try_from(name.len()).unwrap_or(0);
        if module != 0 {
            prop_assert_eq!(answer.error, Some(WinError::MOD_NOT_FOUND));
        } else if length < size {
            prop_assert_eq!((answer.value, answer.error), (length, Some(WinError::SUCCESS)));
        } else {
            prop_assert_eq!((answer.value, answer.error), (size, Some(WinError::INSUFFICIENT_BUFFER)));
        }
        prop_assert_eq!(world.memory.get(&BUFFER) == Some(&0xEE), module != 0 || size == 0);
    }

    /// イメージのパスがあれば表より先にそれを使う。
    #[test]
    fn the_image_path_wins_over_the_table(path in proptest::collection::vec(any::<u8>(), 0..8)) {
        prop_assert_eq!(path_source(Some(&path), TablePath::Known("C:")), PathSource::Image(&path));
    }
}
