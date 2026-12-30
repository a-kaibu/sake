use super::{Scope, bare, parse};

/// 幅 64 の `a`・`b` と幅 1 の `c` の式。
fn rust(text: &str) -> Result<String, String> {
    let mut scope = Scope::default();
    for (name, width) in [("a", 64), ("b", 64), ("c", 1)] {
        scope.declare(name, width);
    }
    scope.term(&parse(text)?[0]).map(|term| term.text)
}

#[test]
fn expressions_become_rust() {
    for (smt, wanted) in [
        ("(bvadd a #x0000000000000001)", "a.wrapping_add(0x1_u64)"),
        ("((_ extract 31 0) (bvadd a b))", "(a as u32).wrapping_add((b as u32))"),
        ("((_ extract 3 0) a)", "((a as u8) & 0xf_u8)"),
        ("((_ zero_extend 63) c)", "(c as u64)"),
        ("(concat c (concat c c))", "((((signed((c as u128), 1) as u8) & 0x3_u8) << 1) | c)"),
        ("(bvshl a #x0000000000000040)", "0x0_u64"),
        // 定数で始まる式は、定数ではない (RORV の左へのシフト)。
        (
            "(bvshl a (bvsub #x0000000000000040 b))",
            "(if 0x40_u64.wrapping_sub(b) < 64 { a << 0x40_u64.wrapping_sub(b) } else { 0 })",
        ),
        ("(not (= a (_ bv5 64)))", "(!(a == 0x5_u64))"),
        ("(bvsrem ((_ zero_extend 63) c) #x0000000000000010)", "((c as u64) & 0xf_u64)"),
    ] {
        assert_eq!(rust(smt).as_deref(), Ok(wanted), "{smt}");
    }
}

#[test]
fn unknown_expressions_are_refused() {
    for smt in ["(bvudiv a b)", "(= a c)", "d", "(and a b)", "((_ rotate_left 3) a)", "(ite a b b)"] {
        assert!(rust(smt).is_err(), "{smt}");
    }
    assert!(parse("(a").is_err() && parse("a)").is_err());
    assert_eq!((bare("(a + b)"), bare("(a) + (b)")), ("a + b", "(a) + (b)"));
}
