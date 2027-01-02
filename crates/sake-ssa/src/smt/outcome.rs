//! メモリの模型つきの問い: 作用の数や並びの違う二つのブロックが、同じ入口の状態・メモリ・アクセスの
//! 成否から、同じ結果 (どの命令まで完了したか、完了した命令ごとの statepoint とメモリ、失敗した
//! アクセス) になるか。
//!
//! - メモリは実体の番地からバイトへの配列 `mem` で、書き込みは配列を書き換え、読み出しは配列から読む。
//!   仮想アドレスは頁 (4 KiB) ごとに任意の実体の頁へ対応する (関数 `frame`、未解釈): 二つの仮想の頁が
//!   同じ実体を見せる別名も、ソルバが選べる。頁の中の位置は変わらない。
//! - アクセスの成否は、種類と幅ごとの番地の述語 (`okr8` から `okw32`) で決まる (同じ番地・幅・種類の
//!   アクセスは同じに成否する)。x86 の頁の保護に書き込みだけできるものは無いので、書き込める番地は
//!   読める (`okw` なら `okr`) と置く。それ以外の約束は置かない。
//! - 作用は順に行い、失敗した作用で止まる。命令 i は、範囲の作用が全て成功したら完了する。
//! - XMM は (XMM の番号 × 4 + 欄) から 32 ビットへの配列 `xmm`、MXCSR は値 `mxcsr`。浮動小数点の作用の成否・
//!   結果の下位と上位の欄・後の MXCSR は、作用の種類の番号と入力 (一つ目のオペランドの下位二つの欄、二つ目の
//!   オペランドの二つの値、MXCSR) の未解釈の関数 (`fok`・`flo`・`fhi`・`fmx`)。同じ種類と入力なら同じ結果になる
//!   ことだけを置く。CVTDQ2PD は必ず成功して MXCSR を変えず、半分ごとの結果は整数だけの関数。
//! - x87 の状態は 32 ビットの印 `x87` で表す。x87 の命令の計算の成否・後の状態・返す値・書くか・書く値の二つの欄は、命令の
//!   番地と入力 (前の状態、読んだ値の二つの欄、メモリの相手の実効アドレス、EFLAGS) の未解釈の関数 (`xok`・`xst`・`xval`・`xw`・`xl0`・`xl1`)、待つ
//!   確かめの成否は前の状態の未解釈の関数 `xwait`。同じ命令と入力なら同じ結果になることだけを置く。書く命令は、書くなら
//!   書く番地の書き込みの成否も要る。

use alloc::string::String;
use core::fmt::Write;

use sake_cpu::Width;

use sake_num::{Absent, OrAbsent as _};
use super::{CHECK, Shape};

use crate::ir::{Block, Effect, Float, Value};
use crate::isa::{Entry, Isa, Statepoint, X86};

mod codes;
use self::codes::{VECTOR_FUNCTIONS, FLOAT_FUNCTIONS, access_code, X87_FUNCTIONS};
pub(crate) use self::codes::{float_code};
mod float;
use self::float::{low_written, float_definitions};
mod effects;
use self::effects::{xmm_index, succeeds, fault_addr, read, write, Pending};

/// ブロック `block` の値・作用・完了・失敗の定義を、名前の頭 `p` で書く。
fn define(out: &mut String, p: char, block: &Block) -> Result<(), Shape> {
    let (order, times) = block.schedule().ok_or(Shape::Malformed)?;
    let mut cursor = 0usize;
    let pending = Pending { p, block, order: &order, times: &times };
    let fmt = |_| Shape::Malformed;
    writeln!(out, "(define-fun {p}m0 () (Array (_ BitVec 32) (_ BitVec 8)) mem)\n(define-fun {p}x0 () (Array (_ BitVec 5) (_ BitVec 32)) xmm)\n(define-fun {p}mx0 () (_ BitVec 32) mxcsr)\n(define-fun {p}f0 () (_ BitVec 32) x87)").map_err(fmt)?;
    for (k, effect) in block.effects.iter().enumerate() {
        let time = u32::try_from(k).map_err(|_| Shape::Malformed)?;
        pending.emit_until(out, time, &mut cursor).map_err(fmt)?;
        let next = k.saturating_add(1);
        let (m, x, mx) = (alloc::format!("{p}m{k}"), alloc::format!("{p}x{k}"), alloc::format!("{p}mx{k}"));
        let f = alloc::format!("{p}f{k}");
        let v = |value: Value| alloc::format!("{p}{}", value.0);
        if let Effect::X87(step) = *effect {
            let [low, high, top] = step.src;
            let args = alloc::format!("#x{:08x} {f} {} {} {} {} {}", step.at, v(low), v(high), v(top), v(step.offset), v(step.flags));
            for (name, sort) in X87_FUNCTIONS {
                writeln!(out, "(define-fun {p}{name}{k} () {sort} ({name} {args}))").map_err(fmt)?;
            }
            if step.yields() {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {p}xval{k})").map_err(fmt)?;
            }
        }
        let x87 = match *effect {
            Effect::X87(_) => alloc::format!("{p}xst{k}"),
            Effect::Load { .. } | Effect::Store { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait => f.clone(),
        };
        if let Effect::Float(float) = *effect {
            float_definitions(out, p, k, (&x, &mx), float).map_err(fmt)?;
        }
        writeln!(out, "(define-fun {p}ok{k} () Bool {})", succeeds(p, k, *effect)).map_err(fmt)?;
        let (memory, xmm, control) = match *effect {
            Effect::Load { width, addr } => {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {})", read(&m, &v(addr), width)).map_err(fmt)?;
                (m, x, mx)
            }
            Effect::Store { value, width, addr } => (write(&m, &v(addr), &v(value), width), x, mx),
            // 広い読み出しはメモリを変えず、値は欄の読み出しが読む。例外と x87 の待つ確かめはメモリも XMM も変えない。
            Effect::LoadWide { .. } | Effect::Trap { .. } | Effect::X87Wait => (m, x, mx),
            Effect::LoadLane { of, lane } => {
                let Some(Effect::LoadWide { addr, span: _ }) = block.effects.get(of.index()).copied() else { return Err(Shape::Malformed) };
                let at = alloc::format!("(bvadd {} #x{:08x})", v(addr), u32::from(lane).saturating_mul(4));
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {})", read(&m, &at, Width::W32)).map_err(fmt)?;
                (m, x, mx)
            }
            Effect::StoreWide { addr, chunk } => {
                let mut stored = m;
                for (at, lane) in (0u32..).zip(chunk.lanes()) {
                    stored = write(&stored, &alloc::format!("(bvadd {} #x{:08x})", v(addr), at.saturating_mul(4)), &v(*lane), Width::W32);
                }
                (stored, x, mx)
            }
            Effect::XmmLoad { xmm, lane } => {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) (select {x} {}))", xmm_index(xmm, lane)).map_err(fmt)?;
                (m, x, mx)
            }
            Effect::XmmStore { xmm, lane, value } => (m, alloc::format!("(store {x} {} {})", xmm_index(xmm, lane), v(value)), mx),
            Effect::Float(Float::Scalar { dst, size, .. } | Float::FromInt { dst, size, .. }) => low_written(p, k, (m, &x), dst, size),
            Effect::Float(Float::Resize { dst, from, .. }) => low_written(p, k, (m, &x), dst, from.other()),
            Effect::Mxcsr => {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {mx})").map_err(fmt)?;
                (m, x, mx)
            }
            Effect::Float(Float::Packed { dst, .. } | Float::FromInts { dst, values: _ } | Float::Vector { dst, .. } | Float::Shift { dst, .. }) => {
                let mut written = x;
                for (at, name) in [(0, "flo"), (1, "fhi"), (2, "flou"), (3, "fhiu")] {
                    written = alloc::format!("(store {written} {} {p}{name}{k})", xmm_index(dst, at));
                }
                (m, written, alloc::format!("{p}fmx{k}"))
            }
            Effect::Float(Float::ToInt { .. } | Float::ToIntPair { .. } | Float::CompareFlags { .. }) => {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {p}flo{k})").map_err(fmt)?;
                (m, x, alloc::format!("{p}fmx{k}"))
            }
            // 書く x87 の命令は、書くなら書く値の欄を書く (64 ビットは二つの欄、80 ビットは三つ目の下位も、16 ビットは下位)。
            Effect::X87(step) => match step.stored_bits() {
                Some(bits) => {
                    let addr = v(step.addr);
                    let low = alloc::format!("{p}xl0{k}");
                    let mut stored = if bits == 16 { write(&m, &addr, &low, Width::W16) } else { write(&m, &addr, &low, Width::W32) };
                    if bits >= 64 {
                        stored = write(&stored, &alloc::format!("(bvadd {addr} #x00000004)"), &alloc::format!("{p}xl1{k}"), Width::W32);
                    }
                    if bits == 80 {
                        stored = write(&stored, &alloc::format!("(bvadd {addr} #x00000008)"), &alloc::format!("{p}xl2{k}"), Width::W16);
                    }
                    (alloc::format!("(ite {p}xw{k} {stored} {m})"), x, mx)
                }
                None => (m, x, mx),
            },
        };
        writeln!(out, "(define-fun {p}m{next} () (Array (_ BitVec 32) (_ BitVec 8)) {memory})\n(define-fun {p}x{next} () (Array (_ BitVec 5) (_ BitVec 32)) {xmm})\n(define-fun {p}mx{next} () (_ BitVec 32) {control})\n(define-fun {p}f{next} () (_ BitVec 32) {x87})").map_err(fmt)?;
    }
    pending.emit_until(out, u32::MAX, &mut cursor).map_err(fmt)?;
    for (i, step) in block.steps.iter().enumerate() {
        let oks: String = (0..step.range().end).fold(String::new(), |mut text, k| { text.push_str(&alloc::format!(" {p}ok{k}")); text });
        writeln!(out, "(define-fun {p}done{i} () Bool (and true{oks}))").map_err(fmt)?;
    }
    // 最初に失敗したアクセス (番地と、種類・幅の番号)。全て成功したら 0。
    let mut addr = String::from("#x00000000");
    let mut code = String::from("#x00000000");
    for (k, effect) in block.effects.iter().enumerate().rev() {
        // 例外の番地は 0 (種類の番号で区別する)。
        let at = fault_addr(*effect).map(|at| alloc::format!("{p}{}", at.0)).absent_with(Absent::Omitted, || String::from("#x00000000"));
        addr = alloc::format!("(ite {p}ok{k} {addr} {at})");
        code = alloc::format!("(ite {p}ok{k} {code} #x{:08x})", access_code(*effect));
    }
    writeln!(out, "(define-fun {p}fault () (_ BitVec 32) {addr})\n(define-fun {p}access () (_ BitVec 32) {code})").map_err(fmt)?;
    Ok(())
}

/// ブロックの一つの側のアクセスごとに、書き込みの成功は同じ番地・同じ幅の読み出しの成功を含意する
/// 公理を置く (重複は除く)。
fn write_read_axioms(out: &mut String, p: char, block: &Block, written: &mut alloc::vec::Vec<String>) {
    for effect in &block.effects {
        let (bits, at) = match *effect {
            Effect::Load { width, addr } | Effect::Store { width, addr, value: _ } => (width.bits(), addr),
            Effect::LoadWide { addr, span } => (span.bytes().saturating_mul(8), addr),
            Effect::StoreWide { addr, chunk } => (chunk.span().bytes().saturating_mul(8), addr),
            Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) => continue,
        };
        let axiom = alloc::format!("(assert (=> (okw{bits} {p}{at}) (okr{bits} {p}{at})))
", at = at.0);
        if !written.contains(&axiom) {
            out.push_str(&axiom);
            written.push(axiom);
        }
    }
}

/// 二つのブロックの結果が違う場合があるかの問い。ソルバが `unsat` と答えれば、同じ結果になる。
///
/// # Errors
///
/// 最初のアドレス・終わった理由・命令の数が違うか、約束が成り立たなければ [`Shape`]。
///
/// # 契約
/// - 拒む: 最初のアドレス・終わった理由・命令の数が違うか、約束が成り立たなければ `Shape`
/// - 後: 同じ入口の状態・メモリ・頁の対応 (別名を許す)・アクセスの成否から、どれかの命令の完了、完了した命令の statepoint とメモリ、最初に失敗したアクセスが違う場合があるかの問い。ソルバが unsat と答えれば同じ結果 @test(outcome_finds_a_wrong_transformation_in_shard_0) @test(the_memory_model_finds_a_load_forwarded_across_an_aliased_store) @test(dedupe_loads_is_equivalent_on_stack_blocks)
/// - 失敗: 何も変えない @test(outcome_finds_a_wrong_transformation_in_shard_0)
pub fn outcome(a: &Block, b: &Block) -> Result<String, Shape> {
    super::comparable(a, b)?;
    let mut out = String::from("(set-logic QF_AUFBV)\n");
    let inputs = <X86 as Isa>::Input::all();
    for input in inputs {
        out.push_str(&alloc::format!("(declare-const {} (_ BitVec 32))\n", input.name()));
    }
    out.push_str("(declare-const mem (Array (_ BitVec 32) (_ BitVec 8)))\n");
    // 仮想の頁から実体の頁への対応 (別名を許す)。
    out.push_str("(declare-fun frame ((_ BitVec 20)) (_ BitVec 20))\n");
    out.push_str("(define-fun phys ((v (_ BitVec 32))) (_ BitVec 32) (concat (frame ((_ extract 31 12) v)) ((_ extract 11 0) v)))\n");
    // メモリの違いは、違う番地 `probe` があることとして問う (配列どうしの等しさより速い)。
    out.push_str("(declare-const probe (_ BitVec 32))\n");
    for (kind, bits) in [('r', 8), ('r', 16), ('r', 32), ('r', 64), ('r', 80), ('r', 128), ('w', 8), ('w', 16), ('w', 32), ('w', 64), ('w', 80), ('w', 128)] {
        out.push_str(&alloc::format!("(declare-fun ok{kind}{bits} ((_ BitVec 32)) Bool)\n"));
    }
    // XMM と MXCSR、浮動小数点の作用の入力の組と、その未解釈の関数。XMM の違いは違う欄 `xprobe` があることとして問う。
    out.push_str("(declare-const xmm (Array (_ BitVec 5) (_ BitVec 32)))\n(declare-const mxcsr (_ BitVec 32))\n(declare-const xprobe (_ BitVec 5))\n");
    for (name, sort) in VECTOR_FUNCTIONS {
        out.push_str(&alloc::format!("(declare-fun {name} ((_ BitVec 16){} (_ BitVec 32)) {sort})\n", " (_ BitVec 32)".repeat(8)));
    }
    for (name, sort) in FLOAT_FUNCTIONS {
        out.push_str(&alloc::format!("(declare-fun {name} ((_ BitVec 16) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32)) {sort})\n"));
    }
    // x87 の状態の印と、x87 の作用の未解釈の関数。
    out.push_str("(declare-const x87 (_ BitVec 32))\n(declare-fun xwait ((_ BitVec 32)) Bool)\n");
    for (name, sort) in X87_FUNCTIONS {
        out.push_str(&alloc::format!("(declare-fun {name} ((_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32)) {sort})\n"));
    }
    define(&mut out, 'a', a)?;
    define(&mut out, 'b', b)?;
    // 書き込みの成功は同じ番地・同じ幅の読み出しの成功を含意する (x86 の頁に書き込みだけできるものは無い)。
    // 量化子を避けるため、両側のブロックに現れるアクセスの番地の式ごとに置く (述語はそれ以外に適用されない)。
    let mut written: alloc::vec::Vec<String> = alloc::vec::Vec::new();
    write_read_axioms(&mut out, 'a', a, &mut written);
    write_read_axioms(&mut out, 'b', b, &mut written);
    out.push_str("(assert (or false");
    for (i, (x, y)) in a.steps.iter().zip(&b.steps).enumerate() {
        out.push_str(&alloc::format!("\n  (distinct adone{i} bdone{i})"));
        for (at, (xv, yv)) in x.after().values().zip(y.after().values()).enumerate() {
            if at == <X86 as Isa>::State::FLAG_INDEX && (x.lazy().is_some() || y.lazy().is_some()) {
                let different = super::flags::difference(x, y, super::flags::Form::Bits);
                out.push_str(&alloc::format!("\n  (and adone{i} {different})"));
            } else {
                out.push_str(&alloc::format!("\n  (and adone{i} (distinct a{} b{}))", xv.0, yv.0));
            }
        }
        // 一歩の後のメモリ・XMM・MXCSR・浮動小数点の作用の状態 (側 `side` の名前)。
        let after = |side: char, end: u32| [alloc::format!("(select {side}m{end} probe)"), alloc::format!("(select {side}x{end} xprobe)"), alloc::format!("{side}mx{end}"), alloc::format!("{side}f{end}")];
        for (xv, yv) in after('a', x.range().end).iter().zip(&after('b', y.range().end)) {
            out.push_str(&alloc::format!("\n  (and adone{i} (distinct {xv} {yv}))"));
        }
    }
    out.push_str("\n  (distinct afault bfault)\n  (distinct aaccess baccess)");
    out.push_str("))\n");
    out.push_str(CHECK);
    Ok(out)
}
