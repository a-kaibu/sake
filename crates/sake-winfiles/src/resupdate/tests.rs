//! 資源の書き換えの性質の試験。

use proptest::prelude::*;
use sake_host::{FoldedPath, HostPath};
use sake_pe::Key;
use sake_pe::update::{ResourceId, Tree};
use sake_winapi::args::{Bool32, DataLength, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::rewriting::{BeginUpdateResourceA, EndUpdateResource, Next, Rewriting};
use super::{Held, Update, Updates, Updating, locked, update_resource_a, update_resource_w};
use crate::testing;
use crate::volume::Kind;
use crate::volume::tests::{NAME, World};
use crate::whole::Unread;

const HANDLE: u32 = 0x10_0000;
const DATA: u32 = 0x3_0000;

impl Updating for World {
    fn updates(&mut self) -> &mut Updates {
        &mut self.updates
    }
}

impl Rewriting for World {
    fn handle_block(&mut self) -> Result<Option<u32>, Halt> {
        Ok(Some(HANDLE))
    }

    fn return_block(&mut self, _: u32) -> Result<(), Halt> {
        Ok(())
    }

    fn running(&self, _: &FoldedPath) -> bool {
        false
    }
}

fn editing() -> World {
    let mut world = World::new("a.exe", Ok(Kind::File));
    world.updates.open.insert(HANDLE, Update { path: HostPath::new(Vec::new()), tree: Tree::default(), poisoned: false });
    world
}

fn answered(step: Result<Step<crate::whole::Transfer, Next>, Halt>) -> Option<Answer> {
    match step {
        Ok(Step::Done(answer)) => Some(answer),
        Ok(Step::Ask(..)) | Err(_) => None,
    }
}

proptest! {
    /// A 版と W 版は、小文字の名前を大文字にして同じ資源を置き、消せる。
    #[test]
    fn both_widths_set_the_same_upper_cased_resource(name in "[a-z]{1,12}", data in proptest::collection::vec(any::<u8>(), 1..32)) {
        let mut world = editing();
        testing::store(&mut world.memory, Va::new(NAME), format!("{name}\0").as_bytes());
        testing::store(&mut world.memory, Va::new(DATA), &data);
        let len = DataLength(u32::try_from(data.len()).unwrap());
        let args = (Handle(HANDLE), Va::new(10), Va::new(NAME), Number(0x409), Va::new(DATA), len);
        prop_assert_eq!(update_resource_a(&mut world, args), Ok(Answer::fail(WinError::SUCCESS, 1)));
        let wide: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        testing::store(&mut world.memory, Va::new(NAME), &wide);
        let removal = (Handle(HANDLE), Va::new(10), Va::new(NAME), Number(0x409), Va::new(0), DataLength(0));
        prop_assert_eq!(update_resource_w(&mut world, removal), Ok(Answer::fail(WinError::SUCCESS, 1)));
        let id = ResourceId { kind: Key::Id(10), name: Key::Name(name.to_ascii_uppercase().encode_utf16().collect()), language: 0x409 };
        let open = world.updates.open.get_mut(&HANDLE).unwrap();
        prop_assert!(!open.tree.delete(&id));
        prop_assert!(!open.poisoned);
    }

    /// 無い資源を消すと失敗し、その後の変更は内部の誤りになる。開いていないハンドルは固定しても何も得られない。
    #[test]
    fn removing_a_missing_resource_poisons(id in 1_u32..0x100) {
        let mut world = editing();
        let removal = (Handle(HANDLE), Va::new(id), Va::new(id), Number(0), Va::new(0), DataLength(0));
        prop_assert_eq!(update_resource_a(&mut world, removal), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert_eq!(update_resource_w(&mut world, removal), Ok(Answer::fail(WinError::INTERNAL_ERROR, 0)));
        prop_assert_eq!(locked(&mut world, Handle(HANDLE)), Ok(Held::Open));
        prop_assert_eq!(locked(&mut world, Handle(id.saturating_mul(8).saturating_add(4))), Ok(Held::Nothing));
        let end = EndUpdateResource::start(&mut world, (Handle(HANDLE), Bool32(0)));
        prop_assert_eq!(answered(end), Some(Answer::fail(WinError::INTERNAL_ERROR, 0)));
        let discard = EndUpdateResource::start(&mut world, (Handle(HANDLE), Bool32(1)));
        prop_assert_eq!(answered(discard), Some(Answer::fail(WinError::SUCCESS, 1)));
        prop_assert!(world.updates.open.is_empty());
    }

    /// 資源の無い中身は、開くときは形式の誤り、書き直すときは読み取りの失敗になる。
    #[test]
    fn contents_that_are_not_an_image_fail(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        prop_assume!(sake_pe::update::read(&data).is_err());
        let mut world = editing();
        let opening = Next::Opening { path: HostPath::new(Vec::new()), discard: false };
        let opened = BeginUpdateResourceA::resume(&mut world, opening, Ok(data.clone()));
        prop_assert_eq!(answered(opened), Some(Answer::fail(WinError::BAD_EXE_FORMAT, 0)));
        let read = EndUpdateResource::start(&mut world, (Handle(HANDLE), Bool32(0)));
        let Ok(Step::Ask(_, next)) = read else { return Err(TestCaseError::fail("読みを頼まない")) };
        let shared = EndUpdateResource::resume(&mut world, next.clone(), Err(Unread::Shared));
        prop_assert_eq!(answered(shared), Some(Answer::fail(WinError::OPEN_FAILED, 0)));
        let rewritten = EndUpdateResource::resume(&mut world, next, Ok(data));
        prop_assert_eq!(answered(rewritten), Some(Answer::fail(WinError::READ_FAULT, 0)));
    }
}
