//! 128 ビットの値の module を wasmi で動かし、演算の値 ([`Packed`] の評価) や参照実行器と照合する。

use sake_cpu::inst::Atomicity;
use sake_harness::Rng;
use sake_harness::wide::{CODE, floats, vector};
use sake_cpu::ieee::Size;
use sake_ssa::ir::vector::{Change, Datum, FloatBin, FloatUn, Lanes, NAN32, NAN64, Packed, VectorBin, VectorUn};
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

/// 結果が NaN のとき、そのビットを Wasm の実行器が決める計算なら、結果の欄の大きさ。
fn computes(op: Packed) -> Option<Size> {
    match op {
        Packed::Bin(VectorBin::Float(FloatBin::Add | FloatBin::Sub | FloatBin::Mul | FloatBin::Div, size), _) | Packed::Un(VectorUn::Float(FloatUn::Sqrt | FloatUn::Round(_), size), _) | Packed::Fused(size, _) => Some(size),
        Packed::Un(VectorUn::Change(Change::Promote), _) => Some(Size::Double),
        Packed::Un(VectorUn::Change(Change::Demote), _) => Some(Size::Single),
        Packed::Const(_)
        | Packed::Join(_)
        | Packed::Splat(..)
        | Packed::Bin(..)
        | Packed::Un(..)
        | Packed::Shift(..)
        | Packed::Pick(..)
        | Packed::Shuffle(..)
        | Packed::Half(..)
        | Packed::Mask(..)
        | Packed::FromWord(..)
        | Packed::ToWord(..)
        | Packed::Test(..) => None,
    }
}

/// NaN の欄を、評価の決まった NaN にした値。
fn canonical(size: Size, value: u128) -> u128 {
    let bytes = value.to_le_bytes();
    u128::from_le_bytes(match size {
        Size::Single => bytes.as_chunks::<4>().0.iter().map(|lane| if f32::from_le_bytes(*lane).is_nan() { u32::try_from(NAN32).unwrap().to_le_bytes() } else { *lane }).collect::<Vec<_>>().concat(),
        Size::Double => bytes.as_chunks::<8>().0.iter().map(|lane| if f64::from_le_bytes(*lane).is_nan() { NAN64.to_le_bytes() } else { *lane }).collect::<Vec<_>>().concat(),
    }
    .try_into()
    .unwrap())
}

/// 128 ビットの値の演算は、どれも module の中で評価と同じ値になる (計算の結果の NaN のビットは、評価の決まった NaN に揃えて比べる)。
#[test]
fn every_vector_operation_runs_the_same_in_wasm() {
    let (engine, head) = (Engine::default(), Head::new());
    let mut rng = Rng::new(5);
    let mut case = case::<X64>(0);
    let (x, y) = (entry(Input::Reg(Reg::Rax)), entry(Input::Reg(Reg::Rcx)));
    let ops = Packed::every([0, 1, 2].map(xmm), [x, y], core::array::from_fn(|_| rng.byte()), [rng.next(), rng.next()]);
    assert_eq!(ops.len(), 86 + 50 + 4 * 5 + 2 * 8 + 2 + 6);
    for op in ops {
        for twice in [false, true] {
            let block = block(op, twice);
            let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Empty);
            for _ in 0..100 {
                let mut cpu = case.cpu;
                for reg in XmmReg::ALL {
                    cpu.set_xmm(reg, if rng.chance() { vector(&mut rng) } else { floats(&mut rng) });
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
                let (code, steps, mut got, _) = loaded.call(&case.cpu, 1);
                if let Some(size) = computes(op) {
                    for reg in [XmmReg::ALL[3], XmmReg::ALL[0]].into_iter().take(if twice { 2 } else { 1 }) {
                        got.set_xmm(reg, canonical(size, got.xmm(reg)));
                    }
                }
                assert_eq!((code, steps), (Code::Next, 1), "{op:?}");
                assert_eq!(got, expected, "{op:?} {twice}");
            }
        }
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
