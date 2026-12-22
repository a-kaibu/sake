//! 128 ビットの値の module を wasmi で動かし、演算の値 ([`Packed`] の評価) や参照実行器と照合する。

use sake_cpu::inst::Atomicity;
use sake_cpu::inst::sse::{Lane, Shift};
use sake_harness::Rng;
use sake_harness::wide::{CODE, DATA, vector};
use sake_ssa::ir::vector::{Datum, Half, Lanes, Packed, VectorBin, VectorUn};
use sake_ssa::ir::{Kind, Node, NodeOf, Step, Stop, V128, Value};
use sake_ssa::isa::Entry;
use sake_ssa::simplify::simplify;
use sake_ssa::x64::{Block, Input, State, X64};
use sake_wasm::abi::Code;
use sake_wasm::wide::head::Head;
use sake_x64::{Reg, XmmReg};
use wasmi::Engine;

use super::wide::program;
use super::wide_module::{Loaded, Table, case, compare, lifted};

/// 入口の状態 `input` の値の番号 ([`Entry::all`] の順)。
fn entry(input: Input) -> Value {
    Value(u32::try_from(Input::all().position(|other| other == input).unwrap()).unwrap())
}

fn xmm(index: usize) -> V128 {
    V128(entry(Input::Xmm(XmmReg::ALL[index])))
}

/// 全ての演算を一つずつ (並べ替えの番号は無作為)。使う値は XMM0 から XMM2 と、RAX・RCX の入口の値。
fn every(rng: &mut Rng) -> Vec<Packed> {
    let (a, b, c) = (xmm(0), xmm(1), xmm(2));
    let (x, y) = (entry(Input::Reg(Reg::Rax)), entry(Input::Reg(Reg::Rcx)));
    let mut all: Vec<Packed> = VectorBin::every().map(|op| Packed::Bin(op, [a, b])).chain(VectorUn::every().map(|op| Packed::Un(op, a))).collect();
    for lane in [Lane::B, Lane::W, Lane::D, Lane::Q] {
        all.extend([Packed::Splat(lane, x), Packed::Mask(lane, a)]);
        all.extend([Shift::Left, Shift::Right, Shift::Arithmetic].map(|op| Packed::Shift(op, lane, a, y)));
    }
    all.extend([Packed::Const([rng.next(), rng.next()]), Packed::Join([x, y]), Packed::Half(a, Half::Low), Packed::Half(a, Half::High), Packed::Pick(b, [a, c])]);
    all.push(Packed::Shuffle([a, b], core::array::from_fn(|_| rng.byte())));
    all
}

/// 一つの命令で、演算 `op` の値を XMM3 か RDX へ置くブロック。`twice` なら値を二つのレジスタへ置く (局所変数を通る)。
fn block(op: Packed, twice: bool) -> Block {
    let mut nodes: Vec<NodeOf<X64>> = Input::all().map(Node::Input).collect();
    let result = Value(u32::try_from(nodes.len()).unwrap());
    let rip = Value(result.0.strict_add(1));
    nodes.extend([Node::Packed(op), Node::Const(CODE + 0x40)]);
    let mut after = State { regs: Reg::ALL.map(|reg| entry(Input::Reg(reg))), flags: entry(Input::Flags), rip, xmm: XmmReg::ALL.map(|reg| V128(entry(Input::Xmm(reg)))) };
    match op.kind() {
        Kind::Word => {
            after.regs[2] = result;
            after.regs[3] = if twice { result } else { after.regs[3] };
        }
        Kind::Vector => {
            after.xmm[3] = V128(result);
            after.xmm[0] = if twice { V128(result) } else { after.xmm[0] };
        }
    }
    let step = Step { first: 0, end: 0, after, atomicity: Atomicity::Plain, lazy: None };
    Block { start: CODE, end: CODE + 0x10, nodes, effects: Vec::new(), steps: vec![step], stop: Stop::Branch }
}

/// 128 ビットの値の演算は、どれも module の中で評価と同じ値になる。
#[test]
fn every_vector_operation_runs_the_same_in_wasm() {
    let (engine, head) = (Engine::default(), Head::new());
    let mut rng = Rng::new(5);
    let mut case = case::<X64>(0);
    let ops = every(&mut rng);
    assert_eq!(ops.len(), 66 + 26 + 4 * 5 + 6);
    for op in ops {
        for twice in [false, true] {
            let block = block(op, twice);
            let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Empty);
            for _ in 0..40 {
                let mut cpu = case.cpu;
                for reg in XmmReg::ALL {
                    cpu.set_xmm(reg, vector(&mut rng));
                }
                cpu.set_reg(Reg::Rax, rng.next());
                cpu.set_reg(Reg::Rcx, if rng.chance() { rng.below(70) } else { rng.next() });
                let get = |value: Value| {
                    Some(match Input::all().nth(value.index())? {
                        Input::Reg(reg) => Datum::Word(cpu.reg(reg)),
                        Input::Xmm(reg) => Datum::Vector(cpu.xmm(reg)),
                        Input::Flags | Input::FsBase | Input::GsBase | Input::Mxcsr => return None,
                    })
                };
                let mut expected = cpu;
                expected.rip = CODE + 0x40;
                match op.apply(get).unwrap() {
                    Datum::Word(word) => {
                        expected.set_reg(Reg::ALL[2], word);
                        expected.set_reg(Reg::ALL[3], if twice { word } else { cpu.reg(Reg::ALL[3]) });
                    }
                    Datum::Vector(value) => {
                        expected.set_xmm(XmmReg::ALL[3], value);
                        expected.set_xmm(XmmReg::ALL[0], if twice { value } else { cpu.xmm(XmmReg::ALL[0]) });
                    }
                }
                case.cpu = cpu;
                let (code, steps, got, _) = loaded.call(&case.cpu, 1);
                assert_eq!((code, steps), (Code::Next, 1), "{op:?}");
                assert_eq!(got, expected, "{op:?} {twice}");
            }
        }
    }
}

/// 16 バイトのアクセスも、表に載った頁の中なら import を呼ばず、頁をまたぐものと、命令の頁への書き込みは呼ぶ。
#[test]
fn x64_vector_accesses_take_the_fast_path() {
    let (engine, head) = (Engine::default(), Head::new());
    // movdqu xmm0,[rsi]; movdqu [rsi+0x10],xmm0
    let code = [0xF3, 0x0F, 0x6F, 0x06, 0xF3, 0x0F, 0x7F, 0x46, 0x10];
    for (rsi, table, calls) in [(DATA, Table::Full, 0), (DATA, Table::Empty, 2), (DATA + 0xFE0, Table::Full, 0), (DATA + 0xFE1, Table::Full, 1), (DATA + 0xFF1, Table::Full, 1), (CODE + 0x100, Table::Full, 1)] {
        let mut case = program(&code, 0);
        case.cpu.set_reg(Reg::Rsi, rsi);
        let block = simplify(&lifted::<X64>(&case));
        let mut loaded = Loaded::new(&engine, &head, &block, &case, table);
        assert_eq!(compare("速い経路", &mut loaded, &block, &case, 2), (Code::Next, 2));
        assert_eq!(loaded.store.data().calls, calls, "{rsi:#x} {table:?}");
    }
}

/// 先頭へ戻る module は、XMM を入れ替える周も一度の呼び出しで続け、途中で失敗しても前の周の XMM を残す。
#[test]
fn an_x64_loop_carries_vectors_between_rounds() {
    let (engine, head) = (Engine::default(), Head::new());
    // movdqa xmm2,xmm0; movdqa xmm0,xmm1; movdqa xmm1,xmm2; movdqu xmm3,[rsi]; paddb xmm0,xmm3; add rsi,0x1000; dec rcx; jne
    let code = [0x66, 0x0F, 0x6F, 0xD0, 0x66, 0x0F, 0x6F, 0xC1, 0x66, 0x0F, 0x6F, 0xCA, 0xF3, 0x0F, 0x6F, 0x1E, 0x66, 0x0F, 0xFC, 0xC3, 0x48, 0x81, 0xC6, 0x00, 0x10, 0x00, 0x00, 0x48, 0xFF, 0xC9, 0x75, 0xE0];
    let mut rng = Rng::new(3);
    for (rounds, expected) in [(3, (Code::Next, 3 * 8)), (100, (Code::Interpret, 5 * 8 + 3))] {
        let mut case = program(&code, rounds);
        for reg in XmmReg::ALL {
            case.cpu.set_xmm(reg, vector(&mut rng));
        }
        let block = simplify(&lifted::<X64>(&case));
        for table in [Table::Full, Table::Empty] {
            let mut loaded = Loaded::new(&engine, &head, &block, &case, table);
            assert_eq!(compare("入れ替え", &mut loaded, &block, &case, 1000), expected, "{table:?}");
        }
    }
}
