//! プロパティの関数と列挙の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::atoms::Atoms;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Handle, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::portable::{CodeAt, LongPtr};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Properties, get_prop_a, get_prop_w, remove_prop_a, remove_prop_w, set_prop_a, set_prop_w};
use crate::props::WindowProps;
use crate::props::walk::{EnumPropsA, EnumPropsExW};
use crate::stray::{ComboLists, ImeNumbers, Strays};
use crate::testing::windows_of;
use crate::windows::Windows;

/// 開く一覧も IME のウィンドウも無い状態。
struct Nothing;

impl ComboLists for Nothing {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }
}

impl ImeNumbers for Nothing {
    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

const OWN: Hwnd = Hwnd(2);
const NAME: u32 = 0x0001_0000;

struct World {
    memory: BTreeMap<u32, u8>,
    atoms: Atoms,
    props: WindowProps,
    windows: Windows,
}

impl World {
    /// ウィンドウ [`OWN`] が一つと、`NAME` に 0 終わりの名前 `name` を置いた状態。
    fn new(name: &str) -> Self {
        let windows = windows_of(&[(OWN, 1)]);
        let mut memory = BTreeMap::new();
        for (&byte, at) in name.as_bytes().iter().chain([&0]).zip(NAME..) {
            memory.insert(at, byte);
        }
        Self { memory, atoms: Atoms::default(), props: WindowProps::default(), windows }
    }

    fn state(&mut self) -> Properties<'_> {
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let guest = Guest::new(&mut self.memory, process);
        let strays = Strays { combo: &Nothing, ime: &Nothing };
        Properties { guest, code_page: CodePage::Western, atoms: &mut self.atoms, props: &mut self.props, windows: &self.windows, strays }
    }
}

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

proptest! {
    /// 名前で付けたプロパティは同じ名前で読めて外せる。外せばアトムの参照が戻り、名前は表に残らない。
    #[test]
    fn props_are_set_read_and_removed_by_name_and_atom(name in "[a-z]{1,12}", data in 1u32.., atom in 1u32..0x100) {
        let mut world = World::new(&name);
        let text = Va::new(NAME);
        prop_assert_eq!(value(set_prop_a(world.state(), (OWN, text, Handle(data)))), Some(1));
        prop_assert_eq!(value(get_prop_a(world.state(), (OWN, text))), Some(data));
        prop_assert_eq!(value(set_prop_w(world.state(), (OWN, Va::new(atom), Handle(data)))), Some(1));
        prop_assert_eq!(value(get_prop_w(world.state(), (OWN, Va::new(atom)))), Some(data));
        prop_assert_eq!(value(remove_prop_w(world.state(), (OWN, Va::new(atom)))), Some(data));
        prop_assert_eq!(value(remove_prop_a(world.state(), (OWN, text))), Some(data));
        prop_assert_eq!(world.atoms.find(&name.encode_utf16().collect::<Vec<u16>>()), None);
        prop_assert_eq!(value(get_prop_a(world.state(), (Hwnd(4), text))), Some(0));
    }

    /// 列挙は付けた順に呼び返し、呼び返しが 0 を返せば止まる。
    #[test]
    fn the_walk_visits_every_prop(count in 0u32..5, stop in any::<bool>()) {
        let mut world = World::new("x");
        for number in 1..=count {
            prop_assert_eq!(value(set_prop_a(world.state(), (OWN, Va::new(number), Handle(number.saturating_mul(10))))), Some(1));
        }
        let mut step = EnumPropsA::start(world.state(), (OWN, CodeAt::narrow(Va::new(0x40_0000))));
        let mut visited = Vec::new();
        while let Ok(Step::Ask(asked, next)) = step {
            let Some(Argument::Value(data)) = asked.invoke.args.get(2) else { return Err(TestCaseError::fail("data")) };
            visited.push(*data);
            step = EnumPropsA::resume(world.state(), next, Returned { value: u32::from(!stop), blocks: Vec::new() });
        }
        let wanted: Vec<u32> = (1..=count).take(if stop { 1 } else { 5 }).map(|number| number.saturating_mul(10)).collect();
        prop_assert_eq!(visited, wanted);
        let Ok(Step::Done(answer)) = step else { return Err(TestCaseError::fail("not done")) };
        prop_assert_eq!(answer.value, if count == 0 { u32::MAX } else { u32::from(!stop) });
        let ex = EnumPropsExW::start(world.state(), (Hwnd(4), CodeAt::narrow(Va::new(0x40_0000)), LongPtr(1)));
        let Ok(Step::Done(missing)) = ex else { return Err(TestCaseError::fail("window")) };
        prop_assert_eq!(missing.value, u32::MAX);
    }
}
