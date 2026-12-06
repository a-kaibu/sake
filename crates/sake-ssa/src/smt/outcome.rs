//! メモリの模型つきの問い: 作用の数や並びの違う二つのブロックが、同じ入口の状態・メモリ・アクセスの
//! 成否から、同じ結果 (どの命令まで完了したか、完了した命令ごとの statepoint とメモリ、失敗した
//! アクセス) になるか。
//!
//! - メモリは実体の番地からバイトへの配列 `mem` で、書き込みは配列を書き換え、読み出しは配列から読む。
//!   仮想アドレスは頁 (4 KiB) ごとに任意の実体の頁へ対応する (関数 `frame`、未解釈): 二つの仮想の頁が
//!   同じ実体を見せる別名も、ソルバが選べる。頁の中の位置は変わらない。
//! - アクセスの成否は、種類と幅ごとの番地の述語 (`okr8` から `okw32`) で決まる (同じ番地・幅・種類の
//!   アクセスは同じに成否する。それ以外の約束は置かない)。
//! - 作用は順に行い、失敗した作用で止まる。命令 i は、範囲の作用が全て成功したら完了する。

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use sake_cpu::{Reg, Width};

use super::{CHECK, Shape, expr, input_name};
use sake_cpu::alu::DivideError;
use sake_cpu::inst::Trap;

use crate::ir::{Block, Effect, Input, Node};

/// 作用 `effect` が成功する条件の式 (アクセスは種類と幅の述語 `okr8` から `okw32`、例外は条件が 0)。
///
/// # 契約
/// - 前: なし
/// - 後: 作用 `effect` (値の名前の頭 `p`) が成功する条件の式
fn succeeds(p: char, effect: Effect) -> String {
    let (kind, addr, width) = match effect {
        Effect::Load { width, addr } => ('r', addr, width),
        Effect::Store { width, addr, value: _ } => ('w', addr, width),
        Effect::Trap { when, trap: _ } => return alloc::format!("(= {p}{} #x00000000)", when.0),
    };
    alloc::format!("(ok{kind}{} {p}{})", width.bits(), addr.0)
}

/// 失敗した作用の種類の番号。
///
/// # 契約
/// - 前: なし
/// - 後: 作用 `effect` の種類と幅の番号 (読み出し 0・書き込み 4 に、幅 8・16・32 で 1・2・3 を足す。例外は 8 に例外の種類と値の組を 16 ビット左へずらして足す)
fn access_code(effect: Effect) -> u32 {
    let (kind, width) = match effect {
        Effect::Load { width, .. } => (0, width),
        Effect::Store { width, .. } => (4, width),
        Effect::Trap { trap, .. } => return 8 | (trap_number(trap) << 16),
    };
    let width = match width {
        Width::W8 => 1,
        Width::W16 => 2,
        Width::W32 => 3,
    };
    kind | width
}

/// 例外の番号 (違う例外は違う番号)。
///
/// # 契約
/// - 前: なし
/// - 後: 例外 `trap` の 16 ビットに収まる番号 (違う例外は違う番号)
fn trap_number(trap: Trap) -> u32 {
    match trap {
        Trap::DivideError(DivideError::ByZero) => 1,
        Trap::DivideError(DivideError::Overflow) => 2,
        Trap::InvalidOpcode => 3,
        Trap::Privileged => 4,
        Trap::TooLong => 5,
        Trap::Breakpoint => 6,
        Trap::Overflow => 7,
        Trap::SingleStep => 8,
        Trap::Interrupt(vector) => 0x100 | u32::from(vector),
        Trap::FloatError(pending) => 0x200 | u32::from(pending.bits()),
        Trap::SimdError(raised) => 0x300 | u32::from(raised.bits()),
        Trap::Protection => 9,
    }
}

/// `m` の `addr` から幅 `width` を読む式 (0 拡張した 32 ビット)。
///
/// # 契約
/// - 前: なし
/// - 後: 配列 `m` の実体の番地 phys(`addr` + i) からリトルエンディアンで幅 `width` を読み、32 ビットに 0 で広げた式
fn read(m: &str, addr: &str, width: Width) -> String {
    let bytes = width.bytes();
    let mut parts = Vec::new();
    for at in (0..bytes).rev() {
        parts.push(alloc::format!("(select {m} (phys (bvadd {addr} #x{at:08x})))"));
    }
    let joined = if parts.len() == 1 { parts.concat() } else { alloc::format!("(concat {})", parts.join(" ")) };
    match width {
        Width::W32 => joined,
        Width::W8 | Width::W16 => alloc::format!("((_ zero_extend {}) {joined})", 32u32.saturating_sub(width.bits())),
    }
}

/// `m` の `addr` へ値 `value` の下位 `width` を書いた配列の式。
///
/// # 契約
/// - 前: なし
/// - 後: 配列 `m` の実体の番地 phys(`addr` + i) へ `value` の下位 `width` をリトルエンディアンで書いた配列の式
fn write(m: &str, addr: &str, value: &str, width: Width) -> String {
    let mut out = String::from(m);
    for at in 0..width.bytes() {
        let low = at.saturating_mul(8);
        out = alloc::format!("(store {out} (phys (bvadd {addr} #x{at:08x})) ((_ extract {} {low}) {value}))", low.saturating_add(7));
    }
    out
}

/// まだ書いていない値の定義: 予定の順 `order` と、各値が使える時刻 `times`。
struct Pending<'a> {
    p: char,
    block: &'a Block,
    order: &'a [usize],
    times: &'a [u32],
}

impl Pending<'_> {
    /// 時刻 `time` までに使える値の定義を、予定の順に `cursor` から書き、`cursor` を進める。
    ///
    /// # 契約
    /// - 前: `*cursor` は予定の順のうち書き終えた数 @caller
    /// - 拒む: `out` へ書けなければ `Err` (String への書き込みは失敗しない)
    /// - 後: 時刻 `time` までに使える値の定義を予定の順に `cursor` から `out` へ書き、`cursor` を書いた数だけ進める
    /// - 変える: cursor, out
    /// - 失敗: 変えうる cursor, out — 途中まで書いた問い。outcome は失敗のとき問いを捨てる
    fn emit_until(&self, out: &mut String, time: u32, cursor: &mut usize) -> core::fmt::Result {
        let p = self.p;
        for &at in self.order.get(*cursor..).unwrap_or(&[]) {
            if self.times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            let node = self.block.nodes.get(at).copied().unwrap_or(Node::Const(0));
            writeln!(out, "(define-fun {p}{at} () (_ BitVec 32) {})", expr(p, node, |k| alloc::format!("{p}l{k}")))?;
            *cursor = cursor.saturating_add(1);
        }
        Ok(())
    }
}

/// ブロック `block` の値・作用・完了・失敗の定義を、名前の頭 `p` で書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 約束が成り立たないか `out` へ書けなければ `Malformed`
/// - 後: ブロック `block` の値・作用の成否と読んだ値・各作用の後の配列・命令の完了・最初に失敗したアクセスの定義を、名前の頭 `p` で `out` の末尾へ書く
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで書いた問い。outcome は失敗のとき問いを捨てる
fn define(out: &mut String, p: char, block: &Block) -> Result<(), Shape> {
    let (order, times) = block.schedule().ok_or(Shape::Malformed)?;
    let mut cursor = 0usize;
    let pending = Pending { p, block, order: &order, times: &times };
    let fmt = |_| Shape::Malformed;
    writeln!(out, "(define-fun {p}m0 () (Array (_ BitVec 32) (_ BitVec 8)) mem)").map_err(fmt)?;
    for (k, effect) in block.effects.iter().enumerate() {
        let time = u32::try_from(k).map_err(|_| Shape::Malformed)?;
        pending.emit_until(out, time, &mut cursor).map_err(fmt)?;
        let next = k.saturating_add(1);
        writeln!(out, "(define-fun {p}ok{k} () Bool {})", succeeds(p, *effect)).map_err(fmt)?;
        match *effect {
            Effect::Load { width, addr } => {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {})", read(&alloc::format!("{p}m{k}"), &alloc::format!("{p}{}", addr.0), width)).map_err(fmt)?;
                writeln!(out, "(define-fun {p}m{next} () (Array (_ BitVec 32) (_ BitVec 8)) {p}m{k})").map_err(fmt)?;
            }
            Effect::Store { value, width, addr } => {
                let stored = write(&alloc::format!("{p}m{k}"), &alloc::format!("{p}{}", addr.0), &alloc::format!("{p}{}", value.0), width);
                writeln!(out, "(define-fun {p}m{next} () (Array (_ BitVec 32) (_ BitVec 8)) {stored})").map_err(fmt)?;
            }
            // 例外はメモリを変えない。
            Effect::Trap { .. } => writeln!(out, "(define-fun {p}m{next} () (Array (_ BitVec 32) (_ BitVec 8)) {p}m{k})").map_err(fmt)?,
        }
    }
    pending.emit_until(out, u32::MAX, &mut cursor).map_err(fmt)?;
    for (i, step) in block.steps.iter().enumerate() {
        let oks: String = (0..step.end).map(|k| alloc::format!(" {p}ok{k}")).collect();
        writeln!(out, "(define-fun {p}done{i} () Bool (and true{oks}))").map_err(fmt)?;
    }
    // 最初に失敗したアクセス (番地と、種類・幅の番号)。全て成功したら 0。
    let mut addr = String::from("#x00000000");
    let mut code = String::from("#x00000000");
    for (k, effect) in block.effects.iter().enumerate().rev() {
        // 例外の番地は 0 (種類の番号で区別する)。
        let at = effect.access().map_or_else(|| String::from("#x00000000"), |(at, _)| alloc::format!("{p}{}", at.0));
        addr = alloc::format!("(ite {p}ok{k} {addr} {at})");
        code = alloc::format!("(ite {p}ok{k} {code} #x{:08x})", access_code(*effect));
    }
    writeln!(out, "(define-fun {p}fault () (_ BitVec 32) {addr})\n(define-fun {p}access () (_ BitVec 32) {code})").map_err(fmt)?;
    Ok(())
}

/// 二つのブロックの結果が違う場合があるかの問い。ソルバが `unsat` と答えれば、同じ結果になる。
///
/// # Errors
///
/// 最初のアドレス・終わった理由・命令の数が違うか、約束が成り立たなければ [`Shape`]。
///
/// # 契約
/// - 前: なし
/// - 拒む: 最初のアドレス・終わった理由・命令の数が違うか、約束が成り立たなければ `Shape`
/// - 後: 同じ入口の状態・メモリ・頁の対応 (別名を許す)・アクセスの成否から、どれかの命令の完了、完了した命令の statepoint とメモリ、最初に失敗したアクセスが違う場合があるかの問い。ソルバが unsat と答えれば同じ結果 @test(outcome_finds_a_wrong_transformation) @test(the_memory_model_finds_a_load_forwarded_across_an_aliased_store) @test(dedupe_loads_is_equivalent_on_stack_blocks)
/// - 失敗: 何も変えない @test(outcome_finds_a_wrong_transformation)
pub fn outcome(a: &Block, b: &Block) -> Result<String, Shape> {
    super::comparable(a, b)?;
    let mut out = String::from("(set-logic QF_AUFBV)\n");
    let inputs = Reg::ALL.map(Input::Reg).into_iter().chain([Input::Flags, Input::FsBase, Input::GsBase]);
    for input in inputs {
        out.push_str(&alloc::format!("(declare-const {} (_ BitVec 32))\n", input_name(input)));
    }
    out.push_str("(declare-const mem (Array (_ BitVec 32) (_ BitVec 8)))\n");
    // 仮想の頁から実体の頁への対応 (別名を許す)。
    out.push_str("(declare-fun frame ((_ BitVec 20)) (_ BitVec 20))\n");
    out.push_str("(define-fun phys ((v (_ BitVec 32))) (_ BitVec 32) (concat (frame ((_ extract 31 12) v)) ((_ extract 11 0) v)))\n");
    // メモリの違いは、違う番地 `probe` があることとして問う (配列どうしの等しさより速い)。
    out.push_str("(declare-const probe (_ BitVec 32))\n");
    for kind in ['r', 'w'] {
        for bits in [8, 16, 32] {
            out.push_str(&alloc::format!("(declare-fun ok{kind}{bits} ((_ BitVec 32)) Bool)\n"));
        }
    }
    define(&mut out, 'a', a)?;
    define(&mut out, 'b', b)?;
    out.push_str("(assert (or false");
    for (i, (x, y)) in a.steps.iter().zip(&b.steps).enumerate() {
        out.push_str(&alloc::format!("\n  (distinct adone{i} bdone{i})"));
        for (xv, yv) in x.after.values().zip(y.after.values()) {
            out.push_str(&alloc::format!("\n  (and adone{i} (distinct a{} b{}))", xv.0, yv.0));
        }
        out.push_str(&alloc::format!("\n  (and adone{i} (distinct (select am{} probe) (select bm{} probe)))", x.end, y.end));
    }
    out.push_str("\n  (distinct afault bfault)\n  (distinct aaccess baccess)");
    out.push_str("))\n");
    out.push_str(CHECK);
    Ok(out)
}
