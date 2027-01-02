//! 平らなスクロールバーの関数を、手続きを持つウィンドウの模型に当てる。

use crate::flat::Props;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, FromArg as _, Hwnd, Index, MessageNumber, ScrollBar};
use sake_winapi::portable::{ProcedureLparam, MessageWparam};
use sake_winapi::guest::Guest;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Flat, Flats, GetScrollPos, InitializeFlatSb, Probe, Request, SetScrollProp, Told, UninitializeFlatSb};
use crate::flat::proc::FlatProc;
use crate::flat::{WM_NCCALCSIZE, WM_NCDESTROY};

/// 元の手続き。
const OLD: u32 = 0x40_1000;
/// 差し替えた手続き。
const OURS: u32 = 0x7000_0000;
/// `NCCALCSIZE_PARAMS` の番地。
const PARAMS: u32 = 0x1000;

/// ウィンドウ一つと、ゲストのメモリ。
#[derive(Default)]
struct World {
    version6: bool,
    style: u32,
    procedure: u32,
    memory: BTreeMap<u32, u8>,
    flats: BTreeMap<Hwnd, Flat>,
    calls: Vec<usize>,
}

impl World {
    fn told(&mut self, request: Request) -> Option<Told> {
        Some(match request {
            Request::Version6 => Told::Version6(self.version6),
            Request::Probe(_) => Told::Probe(Probe::Window { style: self.style }),
            Request::Replace(_) => Told::Old(Some(core::mem::replace(&mut self.procedure, OURS))),
            Request::Restore { old, .. } => {
                let ours = self.procedure == OURS;
                if ours {
                    self.procedure = old;
                }
                Told::Restored(ours)
            }
            Request::Call(invoke) => {
                self.calls.push(invoke.args.len());
                Told::Returned(Returned { value: 7, blocks: vec![vec![1; 16]] })
            }
            Request::SetScrollInfo(_) | Request::ScrollPos(_) | Request::Scroll(_) => return None,
        })
    }

    /// 関数 `O` を終わりまで進めて、戻り値を返す (user32 に任せたら `None`)。
    fn run<O>(&mut self, args: O::Args) -> Result<Option<u32>, Halt>
    where
        O: for<'a> Operation<State<'a> = Flats<'a>, Ask = Request>,
    {
        let mut step = O::start(Flats { guest: Guest::sole(&mut self.memory), windows: &mut self.flats }, args)?;
        loop {
            let (request, next) = match step {
                Step::Done(answer) => return Ok(Some(answer.value)),
                Step::Ask(request, next) => (request, next),
            };
            let Some(told) = self.told(request) else { return Ok(None) };
            step = O::resume(Flats { guest: Guest::sole(&mut self.memory), windows: &mut self.flats }, next, told)?;
        }
    }
}

const HWND: Hwnd = Hwnd(0x20010);

#[derive(Clone, Copy, Debug)]
enum Act {
    Initialize,
    Uninitialize,
    Prop,
    Covered,
    Uncovered,
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![Just(Act::Initialize), Just(Act::Uninitialize), Just(Act::Prop), Just(Act::Covered), Just(Act::Uncovered)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの順に呼んでも、記録があるのは手続きを差し替えたウィンドウだけで、使っている間の手続きの鎖には差し替えた手続きがある。
    #[test]
    fn the_record_follows_the_procedure(acts in prop::collection::vec(act(), 0..30)) {
        let mut world = World { procedure: OLD, ..World::default() };
        let mut covered = false;
        for act in acts {
            match act {
                Act::Initialize => {
                    let done = world.run::<InitializeFlatSb>((HWND,));
                    prop_assert_eq!(done, Ok(Some(1)));
                }
                Act::Uninitialize => {
                    let refused_or_done = world.run::<UninitializeFlatSb>((HWND,));
                    let adjusted = world.flats.get(&HWND).is_some_and(|flat| flat.active && flat.adjusted);
                    prop_assert_eq!(refused_or_done.is_err(), adjusted);
                }
                Act::Prop => {
                    let installed = world.flats.get(&HWND).is_some_and(|flat| flat.active);
                    let answer = world.run::<SetScrollProp>((HWND, Index(0x40), sake_winapi::portable::MessageLparam::from_arg(0), Bool32::from_arg(0)));
                    prop_assert_eq!(answer.is_ok_and(|value| value == Some(u32::from(installed))), true);
                }
                // アプリが上に自分の手続きを差し替える。
                Act::Covered => {
                    if world.procedure == OURS {
                        world.procedure = OLD.wrapping_add(4);
                        covered = true;
                    }
                }
                Act::Uncovered => {
                    if covered {
                        world.procedure = OURS;
                        covered = false;
                    }
                }
            }
            prop_assert_eq!(world.flats.is_empty(), world.procedure == OLD && !covered);
        }
    }

    /// 差し替えていないウィンドウの位置は user32 に任せる。版 5.82 の差し替えたウィンドウは 0 を返す。
    #[test]
    fn only_an_installed_window_answers_the_position_itself(installed in any::<bool>(), bar in 0..2_u32) {
        let mut world = World { procedure: OLD, ..World::default() };
        if installed {
            world.flats.insert(HWND, Flat { old: OLD, adjusted: false, active: true, props: Props::INITIAL });
        }
        let answer = world.run::<GetScrollPos>((HWND, ScrollBar(bar)));
        prop_assert_eq!(answer, Ok(installed.then_some(0)));
    }

    /// 手続きは元の手続きを呼んでその答えを返し、置いた後の wParam 1 の `WM_NCCALCSIZE` は二度呼んで長方形を書く。
    #[test]
    fn the_procedure_passes_messages_on(message in prop_oneof![Just(WM_NCCALCSIZE), Just(WM_NCDESTROY), Just(0x0f_u32)], adjusted in any::<bool>()) {
        let mut world = World { procedure: OURS, ..World::default() };
        world.flats.insert(HWND, Flat { old: OLD, adjusted, active: true, props: Props::INITIAL });
        for at in 0..16_u32 {
            world.memory.insert(PARAMS.saturating_add(at), 0);
        }
        let args = (HWND, MessageNumber(message), MessageWparam::from_arg(1), ProcedureLparam::from_arg(PARAMS));
        prop_assert_eq!(world.run::<FlatProc>(args), Ok(Some(7)));
        let twice = message == WM_NCCALCSIZE && adjusted;
        prop_assert_eq!(world.calls.len(), if twice { 2 } else { 1 });
        prop_assert_eq!(world.memory.get(&PARAMS).copied(), Some(u8::from(twice)));
        prop_assert_eq!(world.flats.is_empty(), message == WM_NCDESTROY);
    }
}
