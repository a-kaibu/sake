//! 問い (`outcome`・`equivalence`) の、失敗の報せと読み出しの幅: 一つの命令の中の二つの読み出しの順を入れ替えると、
//! どちらも失敗するときに最初に失敗したアクセスの番地か種類と幅が変わり、その違いを問いが見つける。読み出しの幅を
//! 知るので、1 バイトの読み出しを 0xFF で切っても同値。書かない x87 の命令を越えて読み出しを使い回せる。作用が触れる浮動小数点の状態 (XMM か x87) が分かる。

use sake_cpu::exec::BlockLimit;
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::{Bin, Block, Effect, EffectId, Node, Value};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use sake_ssa::smt::{equivalence, outcome};

use super::harness::{CODE, z3};
use super::smt::wrong_transformations_are_found;

/// `code` (と hlt) を持ち上げたブロック。
fn lifted(code: &[u8]) -> Block {
    use sake_cpu::exec::Bus;
    let mut ram = sake_harness::Ram::new(true);
    ram.store(CODE, &[code, &[0xF4]].concat()).unwrap();
    lift(&mut ram, CODE, None, BlockLimit::MAX)
}

/// 二つの命令がそれぞれ一つずつ読むブロックを、二つの読み出しを持つ一つの命令にしたもの。
fn one_step(code: &[u8]) -> Block {
    let mut block = lifted(code);
    assert_eq!(block.steps.len(), 2, "{code:02X?}");
    assert!(block.effects.iter().all(|effect| matches!(effect, Effect::Load { .. })) && block.effects.len() == 2, "{code:02X?}: {:?}", block.effects);
    let second = block.steps.remove(1);
    block.steps[0].end = second.end;
    block.steps[0].after = second.after;
    block.steps[0].lazy = second.lazy;
    assert!(block.well_formed(), "{code:02X?}");
    block
}

/// 二つの読み出しの順を入れ替えたブロック (読んだ値の行き先は同じ)。
fn swapped(block: &Block) -> Block {
    let mut changed = block.clone();
    changed.effects.swap(0, 1);
    for node in &mut changed.nodes {
        if let Node::Load(EffectId(k @ 0..=1)) = *node {
            *node = Node::Load(EffectId(k ^ 1));
        }
    }
    changed
}

/// 一つの命令の中の二つの読み出しの順を入れ替えると、最初に失敗したアクセスの番地 (EBX と ESI の 4 バイト) か、
/// 種類と幅 (EBX の 1 バイトと 4 バイト) が変わりうる。問いはその違いを見つける。
#[test]
fn outcome_reports_the_first_failing_access() {
    // mov eax, [ebx]; mov ecx, [esi]
    let addresses = one_step(&[0x8B, 0x03, 0x8B, 0x0E]);
    // movzx eax, byte [ebx]; mov ecx, [ebx]
    let widths = one_step(&[0x0F, 0xB6, 0x03, 0x8B, 0x0B]);
    let kinds = wrong_transformations_are_found(0..2, |seed| if seed == 0 { addresses.clone() } else { widths.clone() }, |block, found| {
        let what = if *block == addresses { "番地の違う読み出しを入れ替える" } else { "幅の違う読み出しを入れ替える" };
        found(what, swapped(block));
    });
    assert_eq!(kinds.len(), 2);
}

/// 1 バイトの読み出しの値は 0 から 0xFF: `movzx eax, byte [ebx]` の EAX を 0xFF との AND にしても同値。
#[test]
fn narrow_loads_are_known_to_fit_their_width() {
    let block = lifted(&[0x0F, 0xB6, 0x03]);
    let mut masked = block.clone();
    let eax = masked.steps[0].after.regs[0];
    let mask = Value(u32::try_from(masked.nodes.len()).unwrap());
    masked.nodes.push(Node::Const(0xFF));
    masked.nodes.push(Node::Bin(Bin::And, eax, mask));
    masked.steps[0].after.regs[0] = Value(mask.0.checked_add(1).unwrap());
    assert!(masked.well_formed());
    assert_eq!(z3(&[equivalence(&block, &masked).unwrap()]), ["unsat"]);
    assert_eq!(simplify(&masked), simplify(&block));
}

/// The upper bits of a narrow unsigned load are already zero. Do not remove
/// masks that narrow full-width loads or signed extensions, and keep the
/// architectural register and flags at every possible exit.
#[test]
fn load_width_facts_remove_only_redundant_masks() {
    let cases: &[(bool, &[u8], u32)] = &[
        (true, &[0x0f, 0xb6, 0x03], 0xff), // movzx eax, byte [ebx]
        (true, &[0x0f, 0xb7, 0x03], 0xffff), // movzx eax, word [ebx]
        (true, &[0x0f, 0xb6, 0x03], 0xffff),
        (false, &[0x8b, 0x03], 0xff), // mov eax, [ebx]
        (false, &[0x0f, 0xbe, 0x03], 0xff), // movsx eax, byte [ebx]
        (false, &[0x0f, 0xbf, 0x03], 0xffff), // movsx eax, word [ebx]
        (false, &[0x0f, 0xb7, 0x03], 0xff),
    ];
    let mut queries = Vec::new();
    for &(redundant, code, limit) in cases {
        let block = lifted(code);
        let mut masked = block.clone();
        let eax = masked.steps[0].after.regs[0];
        let mask = Value(u32::try_from(masked.nodes.len()).unwrap());
        masked.nodes.push(Node::Const(limit));
        masked.nodes.push(Node::Bin(Bin::And, eax, mask));
        masked.steps[0].after.regs[0] = Value(mask.0.checked_add(1).unwrap());
        assert!(masked.well_formed());
        let optimized = simplify(&masked);
        assert_eq!(optimized == simplify(&block), redundant, "{code:02X?}, {limit:x}");
        queries.push(equivalence(&masked, &optimized).unwrap());
        queries.push(outcome(&masked, &optimized).unwrap());
    }
    // A partial-register load followed by a TEST and conditional branch is a
    // real emitted hot path; this also checks the flags and fault state.
    let block = lifted(&[0x8a, 0x06, 0x46, 0x84, 0xc0, 0x75, 0xf9]);
    let optimized = simplify(&block);
    assert!(optimized.nodes.len() < block.nodes.len());
    queries.push(equivalence(&block, &optimized).unwrap());
    queries.push(outcome(&block, &optimized).unwrap());
    assert_eq!(z3(&queries), vec!["unsat"; queries.len()]);
}

/// 書かない x87 の命令 (FLD1) を挟んだ同じ番地の二つの読み出しは一つにまとめ、書く命令 (FST m32) を挟めばまとめない。
#[test]
fn loads_are_reused_across_x87_steps_that_do_not_write() {
    let loads = |block: &Block| block.effects.iter().filter(|effect| matches!(effect, Effect::Load { .. })).count();
    // mov eax, [ebx]; fld1; mov ecx, [ebx]
    assert_eq!(loads(&dedupe_loads(&simplify(&lifted(&[0x8B, 0x03, 0xD9, 0xE8, 0x8B, 0x0B])))), 1);
    // mov eax, [ebx]; fst dword [esi]; mov ecx, [ebx]
    assert_eq!(loads(&dedupe_loads(&simplify(&lifted(&[0x8B, 0x03, 0xD9, 0x16, 0x8B, 0x0B])))), 2);
}

/// 作用が XMM と x87 のどちらの状態に触れるか: 整数の読み出しはどちらにも触れず、ADDPS は XMM だけ、FLD1 と FWAIT は
/// x87 だけに触れる (触れる状態だけを呼び出しが状態の記憶に写す)。
#[test]
fn effects_say_which_float_state_they_touch() {
    let touches = |code: &[u8]| {
        let block = lifted(code);
        assert!(!block.effects.is_empty(), "{code:02X?}");
        (block.effects.iter().any(|effect| effect.touches_xmm()), block.effects.iter().any(|effect| effect.touches_x87()))
    };
    // mov eax, [ebx]
    assert_eq!(touches(&[0x8B, 0x03]), (false, false));
    // addps xmm0, [ebx]
    assert_eq!(touches(&[0x0F, 0x58, 0x03]), (true, false));
    // fld1
    assert_eq!(touches(&[0xD9, 0xE8]), (false, true));
    // fwait
    assert_eq!(touches(&[0x9B]), (false, true));
}
