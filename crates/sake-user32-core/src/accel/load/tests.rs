//! LoadAccelerators の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_pe::Key;
use sake_winapi::args::{Hinstance, Ansi};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::{LoadAccelerators, Loading, RT_ACCELERATOR};
use crate::accel::Accels;
use crate::tableask::TableResource;
use crate::testing::guest_of;

const IMAGE: u32 = 0x0040_0000;

/// 番号 `id` の名前で読み始める。
fn start(accels: &mut Accels, id: u16) -> Option<Step<TableResource, (u32, Key)>> {
    let mut memory = BTreeMap::new();
    let view = Loading { accels, guest: guest_of(&mut memory), image_base: IMAGE };
    LoadAccelerators::<Ansi>::start(view, (Hinstance(0), Va::new(u32::from(id)))).ok()
}

/// 資源の答えで続ける。
fn resume(accels: &mut Accels, id: u16, reply: Option<(u32, Vec<u8>)>) -> Option<(u32, Option<WinError>)> {
    let mut memory = BTreeMap::new();
    let view = Loading { accels, guest: guest_of(&mut memory), image_base: IMAGE };
    match LoadAccelerators::<Ansi>::resume(view, (IMAGE, Key::Id(id)), reply) {
        Ok(Step::Done(answer)) => Some((answer.value, answer.error)),
        Ok(Step::Ask(..)) | Err(_) => None,
    }
}

proptest! {
    /// 実行ファイルの表を尋ね、読んだ表は同じハンドルで二度目は尋ねない。無ければ NULL と ERROR_RESOURCE_NAME_NOT_FOUND。
    #[test]
    fn a_table_is_asked_for_once(id in 1_u16.., key in any::<u8>(), cmd in any::<u16>()) {
        let mut accels = Accels::default();
        let asked = start(&mut accels, id);
        let wanted = TableResource { kind: RT_ACCELERATOR, module: IMAGE, key: Key::Id(id) };
        prop_assert_eq!(asked, Some(Step::Ask(wanted, (IMAGE, Key::Id(id)))));
        prop_assert_eq!(resume(&mut accels, id, None), Some((0, Some(WinError::RESOURCE_NAME_NOT_FOUND))));
        let [low, high] = cmd.to_le_bytes();
        let bytes = vec![0x80, 0, key, 0, low, high, 0, 0];
        let Some((handle, None)) = resume(&mut accels, id, Some((0, bytes))) else { return Err(TestCaseError::fail("読まない")) };
        prop_assert_ne!(handle, 0);
        let again = matches!(start(&mut accels, id), Some(Step::Done(answer)) if answer.value == handle);
        prop_assert!(again);
    }
}
