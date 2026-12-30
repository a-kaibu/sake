//! 重ね掛けの関数を、手続きを持つウィンドウの模型に当てる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{FromArg as _, Hwnd, MessageNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::portable::{CodeAt, LongPtr, MessageWparam, ProcedureLparam, WordOut};
use sake_winapi::step::{Halt, Operation, Step};

use super::{DefSubclassProc, RemoveWindowSubclass, Request, SetWindowSubclass, SubclassProc, Subclassed, Subclasses, Told, get_window_subclass};

/// 元の手続き。
const OLD: u32 = 0x40_1000;
/// 重ね掛けの手続き。
const OURS: u32 = 0x7000_0000;
/// 値の受け取り先。
const OUT: u32 = 0x1000;
/// `WM_NCDESTROY`。
const WM_NCDESTROY: u32 = 0x82;
const HWND: Hwnd = Hwnd(0x20010);

/// ウィンドウ一つと、ゲストのメモリ。
struct World {
    procedure: u32,
    memory: BTreeMap<u32, u8>,
    windows: BTreeMap<Hwnd, Subclassed>,
    /// 呼ばれた手続き (呼んだ順)。
    called: Vec<u32>,
    /// 呼ばれた手続きが返す写し。
    copy: Vec<u8>,
    written: Vec<Vec<u8>>,
}

impl World {
    fn new() -> Self {
        Self { procedure: OLD, memory: BTreeMap::default(), windows: BTreeMap::default(), called: Vec::new(), copy: Vec::new(), written: Vec::new() }
    }

    fn view(&mut self) -> Subclasses<'_> {
        Subclasses { guest: Guest::sole(&mut self.memory), windows: &mut self.windows }
    }

    /// 頼みを果たす。重ねた手続きは、呼ばれると次へ渡す。
    fn told(&mut self, request: Request) -> Result<Told, Halt> {
        Ok(match request {
            Request::Pass(_) => Told::Passed,
            Request::Call { target, sent, link } => {
                self.called.push(target);
                if link.is_some() {
                    self.run::<DefSubclassProc>((sent.hwnd, sent.number(), sent.wparam(), sent.lparam()))?;
                }
                Told::Returned(Returned { value: target, blocks: if self.copy.is_empty() { Vec::new() } else { vec![self.copy.clone()] } })
            }
            Request::WriteBack { bytes, .. } => {
                self.written.push(bytes);
                Told::Written
            }
            Request::Own(_) => Told::Own(true),
            Request::Replace(_) => Told::Old(Some(core::mem::replace(&mut self.procedure, OURS))),
            Request::Restore { old, .. } => {
                let ours = self.procedure == OURS;
                if ours {
                    self.procedure = old;
                }
                Told::Restored(ours)
            }
        })
    }

    /// 関数 `O` を終わりまで進めて、戻り値を返す。
    fn run<O>(&mut self, args: O::Args) -> Result<u32, Halt>
    where
        O: for<'a> Operation<State<'a> = Subclasses<'a>, Ask = Request>,
    {
        let mut step = O::start(self.view(), args)?;
        loop {
            let (request, next) = match step {
                Step::Done(answer) => return Ok(answer.value),
                Step::Ask(request, next) => (request, next),
            };
            let told = self.told(request)?;
            step = O::resume(self.view(), next, told)?;
        }
    }

    fn deliver(&mut self, message: u32) -> Result<u32, Halt> {
        self.called.clear();
        self.run::<SubclassProc>((HWND, MessageNumber(message), MessageWparam::from_arg(1), ProcedureLparam::from_arg(2)))
    }
}

fn code(proc: u32) -> CodeAt {
    CodeAt::from_arg(proc)
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Set(u32, u64),
    Remove(u32),
    Send,
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![(1..4_u32, 0..100_u64).prop_map(|(proc, data)| Act::Set(proc, data)), (1..4_u32).prop_map(Act::Remove), Just(Act::Send)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの順に足して外しても、メッセージは重ねた手続きを新しい順に通って元の手続きに届き、全て外れれば元の手続きに戻る。
    #[test]
    fn messages_pass_every_procedure_newest_first(acts in prop::collection::vec(act(), 0..30)) {
        let mut world = World::new();
        let mut model: Vec<(u32, u64)> = Vec::new();
        for act in acts {
            match act {
                Act::Set(proc, data) => {
                    prop_assert_eq!(world.run::<SetWindowSubclass>((HWND, code(proc), LongPtr(0), LongPtr(data))), Ok(1));
                    match model.iter_mut().find(|held| held.0 == proc) {
                        Some(held) => held.1 = data,
                        None => model.insert(0, (proc, data)),
                    }
                }
                Act::Remove(proc) => {
                    let held = model.iter().any(|held| held.0 == proc);
                    prop_assert_eq!(world.run::<RemoveWindowSubclass>((HWND, code(proc), LongPtr(0))), Ok(u32::from(held)));
                    model.retain(|held| held.0 != proc);
                }
                Act::Send => {
                    if !model.is_empty() {
                        let newest = model.first().map(|held| held.0);
                        prop_assert_eq!(world.deliver(0x0f).ok(), newest);
                        let order: Vec<u32> = model.iter().map(|held| held.0).chain([OLD]).collect();
                        prop_assert_eq!(&world.called, &order);
                    }
                }
            }
            prop_assert_eq!(world.procedure == OLD, model.is_empty());
            prop_assert_eq!(world.windows.is_empty(), model.is_empty());
        }
    }

    /// 重ねてあれば値を書いて TRUE、無ければ 0 を書いて FALSE。
    #[test]
    fn the_data_is_written(data in any::<u32>(), held in any::<bool>()) {
        let mut world = World::new();
        for at in 0..4_u32 {
            world.memory.insert(OUT.saturating_add(at), 0xff);
        }
        if held {
            prop_assert_eq!(world.run::<SetWindowSubclass>((HWND, code(5), LongPtr(7), LongPtr(u64::from(data)))), Ok(1));
        }
        let answer = get_window_subclass(world.view(), (HWND, code(5), LongPtr(7), WordOut::from_arg(OUT)));
        prop_assert_eq!(answer.map(|answer| answer.value), Ok(u32::from(held)));
        prop_assert_eq!(world.view().guest.words::<1>(Va::new(OUT)), Ok([if held { data } else { 0 }]));
    }

    /// `WM_NCDESTROY` が戻ると記録を捨て、手続きの写しがあれば書き戻す。
    #[test]
    fn destroying_forgets_the_window_and_writes_the_copy_back(copy in prop::collection::vec(any::<u8>(), 0..8)) {
        let mut world = World::new();
        prop_assert_eq!(world.run::<SetWindowSubclass>((HWND, code(5), LongPtr(0), LongPtr(0))), Ok(1));
        world.copy = copy.clone();
        prop_assert_eq!(world.deliver(WM_NCDESTROY), Ok(5));
        prop_assert!(world.windows.is_empty());
        let expected = if copy.is_empty() { Vec::new() } else { vec![copy.clone(), copy] };
        prop_assert_eq!(world.written, expected);
    }
}
