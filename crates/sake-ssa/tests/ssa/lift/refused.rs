//! 途中で終わるブロックと、形の壊れたブロックの試験。

use sake_cpu::exec::BlockLimit;
use sake_cpu::exec::Bus;
use sake_ssa::eval::{Refused, eval};
use sake_ssa::ir::{Block, EffectId, Node, Stop, Value};
use sake_ssa::lift::lift;
use sake_ssa::dedupe::{dedupe_loads, dedupe_loads_changed};
use sake_ssa::simplify::{simplify_dedupe_owned_recycling, simplify_owned};
use sake_cpu::{Reg, Width};
use sake_cpu::ieee::Size;
use sake_ssa::ir::{Effect, Float, Input, Span};
use crate::harness::{CODE, Ram, case};
use super::{hand};

/// 読めない命令の前で終わる。
#[test]
pub(super) fn a_block_stops_before_an_unreadable_instruction() {
    let mut ram = Ram::new(false);
    // データの領域の手前で 1 バイトの命令が終わり、次の命令は実行できない領域にある。
    let at = usize::try_from(crate::harness::DATA.checked_sub(CODE).unwrap()).unwrap();
    ram.bytes[at.checked_sub(2).unwrap()..at].fill(0x90);
    let start = crate::harness::DATA.checked_sub(2).unwrap();
    let block = lift(&mut ram, start, None, BlockLimit::MAX);
    assert_eq!((block.steps.len(), block.stop), (2, Stop::Undecodable));
    let mut probe = [0u8; 1];
    assert!(ram.fetch(crate::harness::DATA, &mut probe).is_err());
}

/// 値の番号の約束を崩したブロックは、約束の検査と実行が拒む。
#[test]
pub(super) fn malformed_blocks_are_refused() {
    let case = case(7, 8);
    let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
    assert!(block.well_formed());
    assert_eq!(block.checked_times(), block.times());
    let mut breaks: Vec<Block> = Vec::new();
    // 後の値を使う値。
    let mut forward = block.clone();
    let last = Value(u32::try_from(forward.nodes.len()).unwrap());
    forward.nodes.push(Node::Bin(sake_ssa::ir::Bin::Add, last, last));
    breaks.push(forward);
    // 作用の範囲が全ての作用を覆わない。
    let mut uncovered = block.clone();
    uncovered.effects.push(Effect::Load { width: Width::W8, addr: Value(0) });
    breaks.push(uncovered);
    // statepoint が無い値を指す。
    let mut dangling = block.clone();
    dangling.steps[0].after.eip = Value(u32::MAX);
    breaks.push(dangling);
    // 作用の無い読み出しの値。
    let mut orphan = block;
    orphan.nodes.push(Node::Load(EffectId(u32::MAX)));
    breaks.push(orphan);
    // 読み出しの番地が、その読み出しの値を使う。
    let own = Effect::Load { width: Width::W32, addr: Value(1) };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(0))], vec![own]));
    // 命令の書き込みの後に読み出しがある (命令の途中でメモリが変わる)。
    let store = Effect::Store { width: Width::W8, addr: Value(0), value: Value(0) };
    let load = Effect::Load { width: Width::W8, addr: Value(0) };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(1))], vec![store, load]));
    // 前に広い読み出しの無い欄の読み出し。
    let lane = Effect::LoadLane { of: EffectId(0), lane: 0 };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(1))], vec![load, lane]));
    // 広い読み出しの欄の数の外の欄。
    let wide = Effect::LoadWide { addr: Value(0), span: Span::Eight };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(1))], vec![wide, Effect::LoadLane { of: EffectId(0), lane: 2 }]));
    // XMM を書いた後に止まりうる作用 (命令が途中で止まると XMM の書き込みが残る)。
    let xmm = Effect::XmmStore { xmm: 1, lane: 0, value: Value(0) };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(1))], vec![xmm, load]));
    // メモリへの書き込みの後の XMM の書き込み (書き込みが実行中の命令を変えると、最適化の段はその場で抜ける)。
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax))], vec![store, xmm]));
    // 浮動小数点の作用 (XMM へ書く) の後の浮動小数点の作用。
    let float = Effect::Float(Float::FromInt { size: Size::Double, dst: 0, value: Value(0) });
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax))], vec![float, float]));
    // 値を返さない作用 (書き込み) の値を読む。
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(0))], vec![store]));
    for (at, broken) in breaks.iter().enumerate() {
        assert_eq!(broken.checked_times(), None, "時の表を返した: {at}");
        assert!(!broken.well_formed(), "{at} 番目の崩し方を受け入れた");
        assert_eq!(simplify_owned(broken.clone()), *broken, "不正なブロックの所有版: {at}");
        assert_eq!(eval(broken, &case.cpu, &mut case.ram.clone()), Err(Refused::Malformed), "{at}");
        assert_eq!(dedupe_loads_changed(broken), None, "不正なブロックを変えた: {at}");
        assert_eq!(dedupe_loads(broken), *broken, "不正なブロックの戻り値: {at}");
        let (unchanged, deduped) = simplify_dedupe_owned_recycling(broken.clone(), None);
        assert!(!deduped, "不正なブロックで読み出しを除いた: {at}");
        assert_eq!(unchanged, *broken, "不正なブロックの一括処理: {at}");
    }
}
