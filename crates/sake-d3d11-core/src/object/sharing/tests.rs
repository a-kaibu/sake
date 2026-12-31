//! 共有の資源の方法の性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Handle;

use super::super::testing::{OUT, ROOM, THIS, a_device, memory, table, words};
use super::*;
use crate::faces::Face;
use crate::object::parts::Memory;
use crate::describe::buffer;
use sake_raster::shading::contents::Contents;

/// 表とハンドルと記憶の持ち物。
#[derive(Default)]
struct Held {
    shared: Handles<Id>,
    shares: Shares<ShareKey, Id>,
    kernel: Kernel,
}

fn state<'a>(objects: &'a mut Objects<Kind>, held: &'a mut Held, memory: &'a mut BTreeMap<u32, u8>) -> Sharing<'a> {
    let Held { shared, shares, kernel } = held;
    Sharing { objects, shared, shares, handles: kernel, code_page: CodePage::Japanese, guest: Guest::sole(memory) }
}

/// 面 [`THIS`] の、共有の旗 `misc` の資源。
fn a_resource(misc: u32) -> Objects<Kind> {
    let mut made = buffer([256, 0, 0, 0, 0, 0]).expect("バッファ").holding(Memory::Host(Contents::default()));
    made.misc = misc;
    table(Kind::Child(Child::Resource(Box::new(made))))
}

proptest! {
    #[test]
    fn a_shared_resource_keeps_one_handle(shared_flag in any::<bool>()) {
        let mut objects = a_resource(if shared_flag { MISC_SHARING } else { 0 });
        let mut held = Held::default();
        let mut bytes = memory(0);
        let mut ask = |bytes: &mut BTreeMap<u32, u8>| {
            prop_assert!(get_shared_handle(state(&mut objects, &mut held, bytes), (ComObject(THIS), Va::new(OUT))).is_ok());
            Ok(words(bytes))
        };
        let first = ask(&mut bytes)?;
        let second = ask(&mut bytes)?;
        prop_assert_eq!(&first, &second);
        prop_assert_eq!(first.first().is_some_and(|handle| *handle != 0), shared_flag);
    }

    #[test]
    fn an_unknown_handle_opens_nothing(handle in any::<u32>()) {
        let mut objects = table(a_device());
        let mut held = Held::default();
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Handle(handle), Va::new(ROOM), Va::new(OUT));
        let step = OpenSharedResource::start(state(&mut objects, &mut held, &mut bytes), args);
        prop_assert!(matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(E_INVALIDARG)));
        prop_assert_eq!(words(&bytes), vec![0]);
        prop_assert_ne!(Face::Main, Face::Device10);
    }
}
