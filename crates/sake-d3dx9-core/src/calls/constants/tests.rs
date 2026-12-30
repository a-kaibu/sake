//! D3DXGetShaderConstantTable と ID3DXConstantTable の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::*;
use crate::calls::refused;
use crate::cases::D3dx9Case;
use crate::constants::tests::table;
use crate::shader::CONSTANT_TABLE;

/// 引数を置くメモリの先頭。
const AT: u32 = 0x1000;
/// コードを置く番地。
const CODE: u32 = 0x2000;
/// 装置と、その仮想関数の表。
const DEVICE: u32 = 0x3000;
const METHODS: u32 = 0x3100;
/// 区画の番地。
const FACE: u32 = 0x40;
/// ヒープの代わりの最初のブロックの番地。
const HEAP: u32 = 0x1_0000;

/// 値だけの答え。
fn returned(value: u32) -> Returned {
    Returned { value, blocks: Vec::new() }
}

struct World {
    env: BTreeMap<u32, u8>,
    tables: ConstantTables,
    /// 次に渡すブロックの番地。
    next: u32,
    /// 返されたブロックと区画。
    returned: Vec<u32>,
    /// 装置への呼び出し。
    calls: Vec<Invoke>,
    /// 装置の方法が返す値。
    answer: u32,
}

impl World {
    /// 名前が `a` と `b` の float4 の配列 (要素 `elements` 個) の表を持つ画素シェーダーを置く。
    fn new(elements: u16) -> World {
        let mut env: BTreeMap<u32, u8> = (AT..AT.saturating_add(0x400)).chain(HEAP..HEAP.saturating_add(0x4000)).map(|at| (at, 0)).collect();
        let mut body = table(&["a".to_owned(), "b".to_owned()], elements);
        body.resize(body.len().next_multiple_of(4), 0);
        let length = u32::try_from((body.len() / 4).saturating_add(1)).expect("収まる");
        let mut code: Vec<u8> = [0xFFFF_0200, 0xFFFE | length << 16, CONSTANT_TABLE].iter().flat_map(|word| word.to_le_bytes()).collect();
        code.extend(body);
        code.extend(0x0000_FFFFu32.to_le_bytes());
        env.extend((CODE..).zip(code));
        env.extend((DEVICE..).zip(METHODS.to_le_bytes()));
        for number in 0u32..128 {
            env.extend((METHODS.saturating_add(number.saturating_mul(4))..).zip(0xA000u32.saturating_add(number).to_le_bytes()));
        }
        World { env, tables: ConstantTables::default(), next: HEAP, returned: Vec::new(), calls: Vec::new(), answer: 0 }
    }

    fn lent(&mut self) -> Tables<'_> {
        Tables { guest: Guest::sole(&mut self.env), tables: &mut self.tables }
    }

    fn carry(&mut self, need: Need) -> u32 {
        match need {
            Need::Take(size) => {
                let block = self.next;
                self.next = self.next.saturating_add(size).saturating_add(8);
                block
            }
            Need::Return(block) | Need::Discard(block) => {
                self.returned.push(block);
                0
            }
            Need::Face(face) => {
                assert_eq!(face, Face::ConstantTable);
                FACE
            }
            Need::Call(invoke) => {
                self.calls.push(invoke);
                self.answer
            }
            Need::Blob(size) => size,
            Need::Report(reporting) => reporting.invoke.target,
            Need::Fill { out, .. } => out.get(),
            Need::Read(_) | Need::Resource { .. } | Need::Note(_) => panic!("定数の表はファイルも資源も読まない"),
        }
    }

    /// 操作 `O` を終わりまで進める。
    fn run<O: for<'a> Operation<State<'a> = Tables<'a>, Ask = Need>>(&mut self, args: O::Args) -> Result<Answer, Halt> {
        let mut step = O::start(self.lent(), args)?;
        loop {
            match step {
                Step::Done(answer) => return Ok(answer),
                Step::Ask(need, next) => {
                    let reply = returned(self.carry(need));
                    step = O::resume(self.lent(), next, reply)?;
                }
            }
        }
    }

    fn word(&mut self, at: u32) -> u32 {
        let [word] = self.lent().guest.words(Va::new(at)).expect("読める番地");
        word
    }

    /// 表を作る。
    fn created(&mut self) {
        assert_eq!(self.run::<GetTable>((Va::new(CODE), Va::new(AT))), Ok(Answer::new(0)));
        assert_eq!(self.word(AT), FACE);
    }

    /// 番地 `at` に名前 `name` を置く。
    fn named(&mut self, at: u32, name: &[u8]) -> Va {
        self.env.extend((at..).zip(name.iter().copied().chain([0])));
        Va::new(at)
    }
}

const THIS: ComObject = ComObject(FACE);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_table_lives_from_creation_to_release(elements in 1u16..4) {
        let mut world = World::new(elements);
        prop_assert_eq!(world.run::<GetTable>((Va::new(CODE), Va::new(0))), Ok(Answer::new(0x8876_086C)));
        prop_assert_eq!(world.run::<GetTable>((Va::new(0), Va::new(AT))), Ok(Answer::new(0x8876_086C)));
        world.created();
        let pointer = constant_buffer_pointer(world.lent(), (THIS,)).expect("表").value;
        let size = constant_buffer_size(world.lent(), (THIS,)).expect("表").value;
        prop_assert_eq!(world.word(pointer), 28);
        prop_assert!(size >= 28);
        prop_assert_eq!(add_constant_table_ref(world.lent(), (THIS,)), Ok(Answer::new(2)));
        // 0 の並びの IID は知らない物。
        let (iid, out) = (Va::new(AT.saturating_add(16)), Va::new(AT.saturating_add(32)));
        prop_assert_eq!(query_constant_table(world.lent(), (THIS, iid, out)), Ok(Answer::new(0x8000_4002)));
        prop_assert_eq!(world.run::<ReleaseTable>((THIS,)), Ok(Answer::new(1)));
        prop_assert_eq!(world.run::<ReleaseTable>((THIS,)), Ok(Answer::new(0)));
        prop_assert_eq!(world.returned.len(), 3);
        prop_assert_eq!(world.returned.last(), Some(&FACE));
        prop_assert_eq!(constant_buffer_size(world.lent(), (THIS,)), Err(refused(D3dx9Case::NotConstantTable)));
    }

    #[test]
    fn the_descriptions_follow_the_table(elements in 1u16..4) {
        let mut world = World::new(elements);
        world.created();
        let out = Va::new(AT.saturating_add(64));
        prop_assert_eq!(constant_table_desc(world.lent(), (THIS, out)), Ok(Answer::new(0)));
        prop_assert_eq!(world.word(out.get().saturating_add(8)), 2);
        prop_assert_eq!(constant_table_desc(world.lent(), (THIS, Va::new(0))), Ok(Answer::new(0x8876_086C)));
        let b = world.named(AT.saturating_add(16), b"b");
        let count = Va::new(AT.saturating_add(8));
        prop_assert_eq!(constant_desc(world.lent(), (THIS, b, out, count)), Ok(Answer::new(0)));
        prop_assert_eq!(world.word(count.get()), 1);
        prop_assert_eq!(constant_desc(world.lent(), (THIS, Va::new(0), out, count)), Ok(Answer::new(0x8876_086C)));
        prop_assert_eq!(constant_sampler_index(world.lent(), (THIS, b)), Ok(Answer::new(u32::MAX)));
    }

    #[test]
    fn handles_name_the_constants(elements in 1u16..4) {
        let mut world = World::new(elements);
        world.created();
        let a = world.named(AT.saturating_add(16), b"a");
        let first = constant_handle(world.lent(), (THIS, Va::new(0), Index(0))).expect("表").value;
        prop_assert!(first != 0);
        prop_assert_eq!(constant_by_name(world.lent(), (THIS, Va::new(0), a)), Ok(Answer::new(first)));
        let element = constant_element(world.lent(), (THIS, Va::new(first), Index(0))).expect("表").value;
        prop_assert_eq!(element == first, elements == 1);
        prop_assert_eq!(constant_handle(world.lent(), (THIS, Va::new(0), Index(2))), Ok(Answer::new(0)));
    }

    #[test]
    fn values_reach_the_device_in_order(elements in 1u16..4, failure in any::<bool>()) {
        let mut world = World::new(elements);
        world.created();
        let (device, data) = (ComObject(DEVICE), Va::new(AT.saturating_add(0x100)));
        let a = world.named(AT.saturating_add(16), b"a");
        world.answer = if failure { 0x8000_4005 } else { 0 };
        let count = u32::from(elements).saturating_mul(4);
        let expected = Answer::new(world.answer);
        // 型の同じ値は渡された番地のまま装置へ行く。
        prop_assert_eq!(world.run::<Set<SetFloatArray>>((THIS, device, a, data, DataLength(count))), Ok(expected));
        let call = world.calls.pop().expect("呼び出し");
        prop_assert_eq!(call.target, 0xA000 + 109);
        prop_assert_eq!(call.args, [DEVICE, 0, data.get(), u32::from(elements)].map(Argument::Value).to_vec());
        // 型を直す値はブロックに置いて、呼び終えたら返す。
        world.returned.clear();
        prop_assert_eq!(world.run::<Set<SetIntArray>>((THIS, device, a, data, DataLength(count))), Ok(expected));
        prop_assert_eq!(world.returned.len(), 1);
        world.calls.clear();
        prop_assert_eq!(world.run::<Set<SetFloatArray>>((THIS, device, Va::new(0), data, DataLength(count))), Ok(Answer::new(0x8876_086C)));
        prop_assert!(world.calls.is_empty());
        // 表に既定値が無ければ装置に触れない。
        prop_assert_eq!(world.run::<Set<SetDefaults>>((THIS, ComObject(0))), Ok(Answer::new(0)));
    }
}
