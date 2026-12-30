use proptest::prelude::*;
use sake_cpu::Cpu;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Flags, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::*;
use super::methods::IID_IUNKNOWN;
use crate::calls::refused;

/// 引数を置くメモリの先頭。
const AT: u32 = 0x1000;
/// 区画の番地。
const FACE: u32 = 0x40;
/// ヒープの代わりの最初のブロックの番地。
const HEAP: u32 = 0x1_0000;
/// 1.0 と 2.0。
const ONE: SingleBits = SingleBits(0x3F80_0000);
const TWO: SingleBits = SingleBits(0x4000_0000);

/// 値だけの答え。
fn returned(value: u32) -> Returned {
    Returned { value, blocks: Vec::new() }
}

struct World {
    env: BTreeMap<u32, u8>,
    cpu: Cpu,
    stacks: Stacks,
    /// 次に渡すブロックの番地。
    next: u32,
    /// 返されたブロックと区画。
    returned: Vec<u32>,
}

impl World {
    fn new() -> World {
        let env = (AT..AT.saturating_add(0x100)).chain(HEAP..HEAP.saturating_add(0x4000)).map(|at| (at, 0)).collect();
        World { env, cpu: Cpu::new(0), stacks: Stacks::default(), next: HEAP, returned: Vec::new() }
    }

    fn lent(&mut self) -> Stacked<'_> {
        Stacked { math: Math { guest: Guest::sole(&mut self.env), cpu: Some(&mut self.cpu) }, stacks: &mut self.stacks }
    }

    fn carry(&mut self, need: &Need) -> u32 {
        match need {
            Need::Take(size) => {
                let block = self.next;
                self.next = self.next.saturating_add(*size).saturating_add(8);
                block
            }
            Need::Return(block) | Need::Discard(block) => {
                self.returned.push(*block);
                0
            }
            Need::Face(_) => FACE,
            Need::Call(invoke) => invoke.target,
            Need::Report(reporting) => reporting.invoke.target,
            Need::Blob(size) => *size,
            Need::Fill { out, .. } => out.get(),
            Need::Read(_) | Need::Resource { .. } | Need::Note(_) => panic!("行列の積み重ねはファイルも資源も読まない"),
        }
    }

    /// 操作 `O` を終わりまで進める。
    fn run<O: for<'a> Operation<State<'a> = Stacked<'a>, Ask = Need>>(&mut self, args: O::Args) -> Result<Answer, Halt> {
        let mut step = O::start(self.lent(), args)?;
        loop {
            match step {
                Step::Done(answer) => return Ok(answer),
                Step::Ask(need, next) => {
                    let reply = returned(self.carry(&need));
                    step = O::resume(self.lent(), next, reply)?;
                }
            }
        }
    }

    fn word(&mut self, at: u32) -> u32 {
        let [word] = crate::calls::read_words(&mut self.lent().math.guest, Va::new(at)).expect("読める番地");
        word
    }

    /// 今の行列の 16 語。
    fn top(&mut self) -> [u32; 16] {
        let at = get_top(self.lent(), (ComObject(FACE),)).expect("スタック").value;
        crate::calls::read_words(&mut self.lent().math.guest, Va::new(at)).expect("読める番地")
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_stack_lives_from_creation_to_release(depth in 0u32..40) {
        let this = (ComObject(FACE),);
        let mut world = World::new();
        prop_assert_eq!(world.run::<CreateStack>((Flags(0), Va::new(AT))), Ok(Answer::new(0)));
        prop_assert_eq!(world.word(AT), FACE);
        let identity = world.top();
        prop_assert_eq!(identity, crate::stack::IDENTITY);

        // 積んだ段は下の段の写しで、場所を移しても中身が残る。
        prop_assert_eq!(scale(world.lent(), (ComObject(FACE), TWO, TWO, TWO)), Ok(Answer::new(0)));
        let scaled = world.top();
        for _ in 0..depth {
            prop_assert_eq!(world.run::<Push>(this), Ok(Answer::new(0)));
        }
        prop_assert_eq!(world.top(), scaled);
        prop_assert_eq!(load_identity(world.lent(), this), Ok(Answer::new(0)));
        for _ in 0..depth {
            prop_assert_eq!(pop(world.lent(), this), Ok(Answer::new(0)));
        }
        prop_assert_eq!(world.top(), if depth == 0 { identity } else { scaled });

        for change in [translate, translate_local, scale_local] {
            prop_assert_eq!(change(world.lent(), (ComObject(FACE), ONE, ONE, ONE)), Ok(Answer::new(0)));
        }
        for turn in [rotate_yaw_pitch_roll, rotate_yaw_pitch_roll_local] {
            prop_assert_eq!(turn(world.lent(), (ComObject(FACE), ONE, TWO, ONE)), Ok(Answer::new(0)));
        }
        for around in [rotate_axis, rotate_axis_local] {
            prop_assert_eq!(around(world.lent(), (ComObject(FACE), Va::new(AT), ONE)), Ok(Answer::new(0)));
        }
        for multiply in [mult_matrix, mult_matrix_local, load_matrix] {
            prop_assert_eq!(multiply(world.lent(), (ComObject(FACE), Va::new(AT))), Ok(Answer::new(0)));
        }

        prop_assert_eq!(add_ref(world.lent(), this), Ok(Answer::new(2)));
        world.lent().math.guest.write(Va::new(AT), &IID_IUNKNOWN).expect("書ける番地");
        prop_assert_eq!(query_interface(world.lent(), (ComObject(FACE), Va::new(AT), Va::new(AT.saturating_add(32)))), Ok(Answer::new(0)));
        prop_assert_eq!(world.run::<Release>(this), Ok(Answer::new(2)));
        prop_assert_eq!(world.run::<Release>(this), Ok(Answer::new(1)));
        world.returned.clear();
        prop_assert_eq!(world.run::<Release>(this), Ok(Answer::new(0)));
        prop_assert_eq!(world.returned.last(), Some(&FACE));
        prop_assert_eq!(world.returned.len(), 2);
        let gone = get_top(world.lent(), this);
        prop_assert_eq!(gone, Err(refused(D3dx9Case::NotMatrixStack)));
    }
}
