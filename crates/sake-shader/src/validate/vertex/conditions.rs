//! 流れの命令の条件と元の決まり。2.0 と 2.x で同じ。

use super::*;
use crate::validate::registers::Register;
use crate::validate::LOOP_COUNTER;

/// 分岐の条件の語 `word` の答え。条件の語の形でないか、測っていない修飾なら `None`。
///
/// # 契約
/// - 拒む: レジスタの語でないか、符号の逆転と ! の他の修飾なら `None`
/// - 後: 真偽の定数なら番号の範囲、符号の逆転、入れ替えの順の誤り。他は `other` @test(sake::guests d3d9flow::the_default_host_matches_windows)
pub(in super::super) fn boolean_condition(word: u32, range: fn(u32) -> Vec<Fault>, instruction: &str, mixed: Fault, other: Fault) -> Option<Step> {
    let register = Register::from_word(word).filter(|_| word & 0x8000_E000 == 0x8000_0000)?;
    if register.file != File::Boolean {
        return Some(Step::Go(vec![other]));
    }
    let range = if register.index > 15 { range(register.index) } else { Vec::new() };
    let negate = match word >> 24 & 0xF {
        0 | 0xD => Vec::new(),
        1 => vec![Fault::new(0x2B6, format!("Cannot use negate on source parameter(s) to {instruction} instruction."))],
        _ => return None,
    };
    let mixed = if word >> 16 & 0xFF == 0xE4 { Vec::new() } else { vec![mixed] };
    Some(Step::gather(vec![range, negate, mixed]))
}

/// loop の二つの元の誤り。
///
/// # 契約
/// - 拒む: レジスタの語でないか、測っていない書き方か、誤りが重なる番号なら `None`
/// - 後: 一つ目が aL でないか、二つ目が整数の定数でないか、番号が範囲の外ならその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
pub(in super::super) fn loop_faults(counter: u32, word: u32) -> Option<Vec<Fault>> {
    // aL を二つ目に書いた形は、整数の定数でない元 (loop_swapped)。
    let integer = if word == LOOP_COUNTER {
        None
    } else {
        let source = Source::from_word(word).filter(|source| source.straight() && !source.relative && !source.negated)?;
        (source.register.file == File::Integer).then_some(source.register.index)
    };
    let mut faults = Vec::new();
    if counter != LOOP_COUNTER {
        faults.push(Fault::new(0x39C, "loop requires first parameter to be loop counter (aL). ".to_owned()));
    }
    match integer {
        None => faults.push(Fault::new(0x3A8, "loop requires second parameter to be integer constant register (i#). ".to_owned())),
        Some(index) if index > 15 && faults.is_empty() => faults = second_out_of_range(index),
        Some(index) if index > 15 => return None,
        Some(_) => {}
    }
    Some(faults)
}

/// rep の元の整数の定数の番号。
///
/// # 契約
/// - 拒む: 修飾も入れ替えも無い i# でなければ `None`
/// - 後: 番号 @test(sake::guests d3d9rule::the_default_host_matches_windows)
pub(in super::super) fn repeat_count(word: u32) -> Option<u32> {
    let source = Source::from_word(word).filter(|source| source.register.file == File::Integer && source.straight() && !source.relative && !source.negated)?;
    Some(source.register.index)
}

/// if b# の条件の語の答え。`other` は真偽の定数でないときの誤り。
///
/// # 契約
/// - 拒む: [`boolean_condition`] が拒むなら `None`
/// - 後: [`boolean_condition`] の答え @test(sake::guests d3d9flow::the_default_host_matches_windows)
pub(in super::super) fn if_condition(word: u32, other: Fault) -> Option<Step> {
    let mixed = Fault::new(0x3BA, "Const bool (b#) parameter to if instruction must specify default swizzle (.xyzw, or none specified.) ".to_owned());
    boolean_condition(word, |index| out_of_range(index, 15), "if", mixed, other)
}
