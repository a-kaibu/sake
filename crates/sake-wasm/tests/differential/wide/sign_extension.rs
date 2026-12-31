//! 符号拡張の命令を参照実行器と照合する。

use sake_ssa::x64::X64;
use sake_wasm::wide::head::Head;
use sake_x64::Reg;

use super::program;
use super::super::wide_module::{check_sign_extension, lifted, sign_operators};

#[test]
fn x64_sign_extensions_use_one_operator_and_match_the_reference() {
    for (code, expected) in [
        (&[0x48, 0x0F, 0xBE, 0xC1, 0xEB, 0][..], [1, 0, 0, 0, 0, 0]), // movsx rax,cl; jmp +0
        (&[0x48, 0x0F, 0xBF, 0xC1, 0xEB, 0], [0, 1, 0, 0, 0, 0]), // movsx rax,cx
        (&[0x48, 0x63, 0xC1, 0xEB, 0], [0, 0, 1, 0, 0, 0]), // movsxd rax,ecx
    ] {
        let mut case = program(code, 0);
        check_sign_extension::<X64>(&mut case, expected, |cpu, value| cpu.set_reg(Reg::Rcx, value));
    }
}

#[test]
fn x64_sign_extension_requires_matching_inline_shifts() {
    use sake_ssa::ir::{Bin, Node};
    let head = Head::new();
    let case = program(&[0x48, 0x0F, 0xBE, 0xC1, 0xEB, 0], 0);
    let raw = lifted::<X64>(&case);
    let last = raw.steps.last().unwrap();
    let result = last.after.regs[0];
    let Some(Node::Bin(Bin::Sar, shifted, right)) = raw.node(result) else { panic!("SAR") };
    let Some(Node::Bin(Bin::Shl, source, left)) = raw.node(shifted) else { panic!("SHL") };
    // 持ち上げは同じ定数を一つの値にまとめるので、左右のずらし量は同じ節を指す。
    assert_eq!(left, right);
    assert_eq!(raw.constant(left), Some(56));

    // ずらし量が違う組は、算術右シフトを別の定数 (左シフトより前の節) へ向けて作る。
    let other = raw.nodes[..shifted.index()]
        .iter()
        .position(|node| matches!(node, Node::Const(k) if *k != 56))
        .and_then(sake_ssa::ir::Value::at)
        .expect("56 ではない定数");
    let mut mismatch = raw.clone();
    mismatch.nodes[result.index()] = Node::Bin(Bin::Sar, shifted, other);
    assert_eq!(sign_operators(&mismatch, &head), [0, 0, 0, 1, 1, 0]);

    let mut unsupported = raw.clone();
    unsupported.nodes[left.index()] = Node::Const(63);
    assert_eq!(sign_operators(&unsupported, &head), [0, 0, 0, 1, 1, 0]);

    let mut unrelated = raw.clone();
    unrelated.nodes[shifted.index()] = Node::Bin(Bin::Shr, source, left);
    assert_eq!(sign_operators(&unrelated, &head), [0, 0, 0, 0, 1, 1]);

    let mut shared = raw;
    // Make the inner shift an additional externally visible register result,
    // so the real planner necessarily assigns it to a local.
    shared.steps.last_mut().unwrap().after.regs[2] = shifted;
    assert_eq!(sign_operators(&shared, &head), [0, 0, 0, 1, 1, 0]);
}
