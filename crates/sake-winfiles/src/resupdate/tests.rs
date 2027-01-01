//! 資源の書き換えの性質の試験。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::files::names::{NameKind, NamePage};
use sake_pe::Key;
use sake_pe::update::{ResourceId, Tree};
use sake_winapi::args::{DataLength, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{Held, Update, Updates, Updating, locked, update_resource_a, update_resource_w};
use crate::testing::{self, World};

const HANDLE: u32 = 0x10_0000;
const NAME: u32 = 0x2_0000;
const DATA: u32 = 0x3_0000;

struct Editing {
    world: World,
    updates: Updates,
}

impl Editing {
    fn new() -> Self {
        let mut updates = Updates::default();
        updates.open.insert(HANDLE, Update { path: HostPath::new(Vec::new()), tree: Tree::default(), poisoned: false });
        Self { world: World::new(0), updates }
    }
}

impl Updating for Editing {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.world)
    }

    fn updates(&mut self) -> &mut Updates {
        &mut self.updates
    }

    fn name_page(&self) -> NamePage {
        NamePage { region: CodePage::Western, kind: NameKind::Ansi }
    }
}

proptest! {
    /// A 版と W 版は、小文字の名前を大文字にして同じ資源を置き、消せる。
    #[test]
    fn both_widths_set_the_same_upper_cased_resource(name in "[a-z]{1,12}", data in proptest::collection::vec(any::<u8>(), 1..32)) {
        let mut state = Editing::new();
        testing::store(&mut state.world.memory, Va::new(NAME), format!("{name}\0").as_bytes());
        testing::store(&mut state.world.memory, Va::new(DATA), &data);
        let len = DataLength(u32::try_from(data.len()).unwrap());
        let args = (Handle(HANDLE), Va::new(10), Va::new(NAME), Number(0x409), Va::new(DATA), len);
        prop_assert_eq!(update_resource_a(&mut state, args), Ok(Answer::fail(WinError::SUCCESS, 1)));
        let wide: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        testing::store(&mut state.world.memory, Va::new(NAME), &wide);
        let removal = (Handle(HANDLE), Va::new(10), Va::new(NAME), Number(0x409), Va::new(0), DataLength(0));
        prop_assert_eq!(update_resource_w(&mut state, removal), Ok(Answer::fail(WinError::SUCCESS, 1)));
        let id = ResourceId { kind: Key::Id(10), name: Key::Name(name.to_ascii_uppercase().encode_utf16().collect()), language: 0x409 };
        let open = state.updates.open.get_mut(&HANDLE).unwrap();
        prop_assert!(!open.tree.delete(&id));
        prop_assert!(!open.poisoned);
    }

    /// 無い資源を消すと失敗し、その後の変更は内部の誤りになる。開いていないハンドルは固定しても何も得られない。
    #[test]
    fn removing_a_missing_resource_poisons(id in 1_u32..0x100) {
        let mut state = Editing::new();
        let removal = (Handle(HANDLE), Va::new(id), Va::new(id), Number(0), Va::new(0), DataLength(0));
        prop_assert_eq!(update_resource_a(&mut state, removal), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert_eq!(update_resource_w(&mut state, removal), Ok(Answer::fail(WinError::INTERNAL_ERROR, 0)));
        prop_assert_eq!(locked(&mut state, Handle(HANDLE)), Ok(Held::Open));
        prop_assert_eq!(locked(&mut state, Handle(id)), Ok(Held::Nothing));
    }
}
