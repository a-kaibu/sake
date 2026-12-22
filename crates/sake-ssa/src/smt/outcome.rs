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
//! - XMM は (XMM の番号 × 4 + 欄) から 32 ビットへの配列 `xmm`、MXCSR は値 `mxcsr`。浮動小数点の作用の成否・
//!   結果の下位と上位の欄・後の MXCSR は、作用の種類の番号と入力 (一つ目のオペランドの下位二つの欄、二つ目の
//!   オペランドの二つの値、MXCSR) の未解釈の関数 (`fok`・`flo`・`fhi`・`fmx`)。同じ種類と入力なら同じ結果になる
//!   ことだけを置く。
//! - x87 の状態は 32 ビットの印 `x87` で表す。x87 の命令の計算の成否・後の状態・返す値・書くか・書く値の二つの欄は、命令の
//!   番地と入力 (前の状態、読んだ値の二つの欄、メモリの相手の実効アドレス、EFLAGS) の未解釈の関数 (`xok`・`xst`・`xval`・`xw`・`xl0`・`xl1`)、待つ
//!   確かめの成否は前の状態の未解釈の関数 `xwait`。同じ命令と入力なら同じ結果になることだけを置く。書く命令は、書くなら
//!   書く番地の書き込みの成否も要る。
//! - MMX の命令は x87 と同じ状態 `x87` を使う。成否 (待っている例外)・後の状態・返す値・書く値の二つの欄は、命令の番地と
//!   入力 (前の状態、読んだメモリの二つの欄、読む汎用レジスタの値) の未解釈の関数 (`mok`・`mst`・`mval`・`ml0`・`ml1`)。メモリの相手は
//!   配列から読み、配列へ書き、その番地の読み書きの成否も要る。

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use sake_cpu::{Reg, Width};

use super::{CHECK, Shape, expr, input_name};
use sake_cpu::alu::DivideError;
use sake_cpu::inst::Trap;
use sake_cpu::inst::sse::Way;

use crate::ir::{Arith, Block, Effect, Float, Input, MmxStep, Node, Value};

/// 浮動小数点の作用の種類の番号 (違う種類は違う番号、8 ビット)。
///
/// # 契約
/// - 後: 作用の形 (スカラーの演算・整数からの変換・整数への変換)、演算、大きさ、切り捨てかを区別する 8 ビットの番号 @test(outcome_finds_a_wrong_transformation_in_shard_0)
///
/// 篩型で絞らない: 8 ビットに収まることはビットごとの積和の性質で、Flux はビット演算の範囲を追えない (docs/flux.md)
#[flux_rs::spec(fn(Float) -> u32)]
pub(super) fn float_code(float: Float) -> u32 {
    let size = |size: sake_cpu::ieee::Size| match size {
        sake_cpu::ieee::Size::Single => 0,
        sake_cpu::ieee::Size::Double => 1,
    };
    let arith = |op: Arith| match op {
        Arith::Add => 0,
        Arith::Sub => 1,
        Arith::Mul => 2,
        Arith::Div => 3,
        Arith::Sqrt => 4,
        Arith::Min => 5,
        Arith::Max => 6,
    };
    match float {
        Float::Scalar { op, size: s, dst: _, low: _, high: _ } => (arith(op) << 1) | size(s),
        Float::Packed { op, size: s, dst: _, src: _ } => 0x40 | (arith(op) << 1) | size(s),
        Float::FromInt { size: s, dst: _, value: _ } => 0x10 | size(s),
        Float::ToInt { size: s, truncate, low: _, high: _ } => 0x20 | (u32::from(truncate) << 1) | size(s),
    }
}

/// 浮動小数点の作用の未解釈の関数 (名前と値の種類): 成否、結果の下位と上位の欄、後の MXCSR。入力は
/// (種類の番号、一つ目のオペランドの下位二つの欄、二つ目のオペランドの二つの値、MXCSR)。
const FLOAT_FUNCTIONS: [(&str, &str); 4] = [("fok", "Bool"), ("flo", "(_ BitVec 32)"), ("fhi", "(_ BitVec 32)"), ("fmx", "(_ BitVec 32)")];

/// XMM の配列の添字 (XMM の番号 × 4 + 欄) の 5 ビットの定数。
///
/// # 契約
/// - 後: `#b` に続く 5 ビットの (`xmm` mod 8) × 4 + (`lane` mod 4)
///
/// 篩型で絞らない: 番号と欄はどの値でも (下位のビットだけを読む)
#[flux_rs::spec(fn(u8, u8) -> String)]
fn xmm_index(xmm: u8, lane: u8) -> String {
    alloc::format!("#b{:05b}", (u32::from(xmm & 7) << 2) | u32::from(lane & 3))
}

/// アクセスの向きの、成否の述語の名前の字。
///
/// # 契約
/// - 後: 読むなら `r`、書くなら `w`
const fn way_letter(way: Way) -> char {
    match way {
        Way::Load => 'r',
        Way::Store => 'w',
    }
}

/// 作用 `effect` が成功する条件の式 (アクセスは種類と幅の述語 `okr8` から `okw32`、例外は条件が 0)。
///
/// # 契約
/// - 後: 作用 `effect` (値の名前の頭 `p`) が成功する条件の式
///
/// 篩型で絞らない: 作用の番号はどの値でも (式の文字列に埋めるだけ)
#[flux_rs::spec(fn(char, usize, Effect) -> String)]
fn succeeds(p: char, k: usize, effect: Effect) -> String {
    let (kind, addr, bits) = match effect {
        Effect::Load { width, addr } => ('r', addr, width.bits()),
        Effect::Store { width, addr, value: _ } => ('w', addr, width.bits()),
        Effect::LoadWide { addr, span } => ('r', addr, span.bytes().saturating_mul(8)),
        Effect::StoreWide { addr, chunk } => ('w', addr, chunk.span().bytes().saturating_mul(8)),
        Effect::Trap { when, trap: _ } => return alloc::format!("(= {p}{} #x00000000)", when.0),
        Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } => return String::from("true"),
        Effect::Float(_) => return alloc::format!("{p}fok{k}"),
        Effect::X87Wait => return alloc::format!("(xwait {p}f{k})"),
        Effect::X87(step) => {
            return match step.stored_bits() {
                Some(bits) => alloc::format!("(and {p}xok{k} (=> {p}xw{k} (okw{bits} {p}{})))", step.addr.0),
                None => alloc::format!("{p}xok{k}"),
            };
        }
        Effect::Mmx(step) => {
            return match step.memory() {
                Some((way, bytes)) => alloc::format!("(and {p}mok{k} (ok{}{} {p}{}))", way_letter(way), bytes.saturating_mul(8), step.addr.0),
                None => alloc::format!("{p}mok{k}"),
            };
        }
    };
    alloc::format!("(ok{kind}{bits} {p}{})", addr.0)
}

/// 失敗した作用の種類の番号。
///
/// # 契約
/// - 後: 作用 `effect` の種類と幅の番号 (読み出し 0・書き込み 4 に、幅 8・16・32 で 1・2・3 を足す。広い読み出しは 32、広い書き込みは 64 にバイト数を足す。例外は 8 に例外の種類と値の組を 16 ビット左へずらして足す。浮動小数点の作用は 16 に種類の番号を 16 ビット左へずらして足す。x87 の待つ確かめは 128、x87 の命令の計算は 256、MMX の命令は 512。欄と XMM の欄の作用は失敗しないので 0)
///
/// 篩型で絞らない: 種類の番号は形ごとの定数の組み立てで、範囲は文書の約束
#[flux_rs::spec(fn(Effect) -> u32)]
fn access_code(effect: Effect) -> u32 {
    let width = |width: Width| match width {
        Width::W8 => 1,
        Width::W16 => 2,
        Width::W32 => 3,
    };
    match effect {
        Effect::Load { width: w, .. } => width(w),
        Effect::Store { width: w, .. } => 4 | width(w),
        Effect::LoadWide { span, .. } => 32 | span.bytes(),
        Effect::StoreWide { chunk, .. } => 64 | chunk.span().bytes(),
        Effect::Trap { trap, .. } => 8 | (trap_number(trap) << 16),
        Effect::Float(float) => 16 | (float_code(float) << 16),
        Effect::X87Wait => 128,
        Effect::X87(_) => 256,
        Effect::Mmx(_) => 512,
        Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } => 0,
    }
}

/// 失敗したときに報せる番地の値 (メモリのアクセスの番地。他は無い)。
///
/// # 契約
/// - 拒む: 番地の無い作用 (トラップ・XMM・浮動小数点・欄) なら `None`
/// - 後: 読み出し・書き込み・広い読み出し・広い書き込みの番地
const fn fault_addr(effect: Effect) -> Option<Value> {
    match effect {
        Effect::Load { addr, .. } | Effect::Store { addr, .. } | Effect::LoadWide { addr, .. } | Effect::StoreWide { addr, .. } => Some(addr),
        Effect::X87(step) => match step.stored_bits() {
            Some(_) => Some(step.addr),
            None => None,
        },
        Effect::Mmx(step) => match step.memory() {
            Some(_) => Some(step.addr),
            None => None,
        },
        Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait => None,
    }
}

/// x87 の命令の計算の未解釈の関数 (名前と値の種類): 成否、後の状態、返す値、書くか、書く値の 32 ビットの欄 (下位から二つ)。入力は (命令の
/// 番地、前の状態、読んだ値の二つの欄、メモリの相手の実効アドレス、EFLAGS)。
const X87_FUNCTIONS: [(&str, &str); 6] = [("xok", "Bool"), ("xst", "(_ BitVec 32)"), ("xval", "(_ BitVec 32)"), ("xw", "Bool"), ("xl0", "(_ BitVec 32)"), ("xl1", "(_ BitVec 32)")];

/// MMX の命令の未解釈の関数 (名前と値の種類): 待っている例外が無いか、後の状態、返す値、書く値の 32 ビットの欄 (下位から二つ)。入力は
/// (命令の番地、前の状態、読んだメモリの二つの欄、読む汎用レジスタの値)。
const MMX_FUNCTIONS: [(&str, &str); 5] = [("mok", "Bool"), ("mst", "(_ BitVec 32)"), ("mval", "(_ BitVec 32)"), ("ml0", "(_ BitVec 32)"), ("ml1", "(_ BitVec 32)")];

/// 例外の番号 (違う例外は違う番号)。
///
/// # 契約
/// - 後: 例外 `trap` の 16 ビットに収まる番号 (違う例外は違う番号)
///
/// 篩型で絞らない: 番号は例外ごとの定数の組み立てで、16 ビットに収まる約束は文書と試験 (ビットの広がりは widen の連鎖が要る)
#[flux_rs::spec(fn(Trap) -> u32)]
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
    ///
    /// 篩型で絞らない: 時と位置はどの値でも (時までの値を順に書くだけ)
    #[flux_rs::spec(fn(&Self, &mut String, u32, &mut usize) -> core::fmt::Result)]
    fn emit_until(&self, out: &mut String, time: u32, cursor: &mut usize) -> core::fmt::Result {
        let p = self.p;
        for &at in self.order.get(*cursor..).unwrap_or(&[]) {
            if self.times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            let node = self.block.nodes.get(at).copied().unwrap_or(Node::Const(0));
            writeln!(out, "(define-fun {p}{at} () (_ BitVec 32) {})", expr(p, node, |k| alloc::format!("{p}l{}", k.0)))?;
            *cursor = cursor.saturating_add(1);
        }
        Ok(())
    }
}

/// ブロック `block` の値・作用・完了・失敗の定義を、名前の頭 `p` で書く。
///
/// # 契約
/// - 拒む: 約束が成り立たないか `out` へ書けなければ `Malformed`
/// - 後: ブロック `block` の値・作用の成否と読んだ値・各作用の後の配列・命令の完了・最初に失敗したアクセスの定義を、名前の頭 `p` で `out` の末尾へ書く
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで書いた問い。outcome は失敗のとき問いを捨てる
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
            let [low, high] = step.src;
            let args = alloc::format!("#x{:08x} {f} {} {} {} {}", step.at, v(low), v(high), v(step.offset), v(step.flags));
            for (name, sort) in X87_FUNCTIONS {
                writeln!(out, "(define-fun {p}{name}{k} () {sort} ({name} {args}))").map_err(fmt)?;
            }
            if step.yields() {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {p}xval{k})").map_err(fmt)?;
            }
        }
        if let Effect::Mmx(step) = *effect {
            mmx_definitions(out, p, k, (&m, &f), step).map_err(fmt)?;
        }
        let x87 = match *effect {
            Effect::Mmx(_) => alloc::format!("{p}mst{k}"),
            Effect::X87(_) => alloc::format!("{p}xst{k}"),
            Effect::Load { .. } | Effect::Store { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait => f.clone(),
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
            Effect::Float(Float::Scalar { dst, size, .. } | Float::FromInt { dst, size, .. }) => {
                let low = alloc::format!("(store {x} {} {p}flo{k})", xmm_index(dst, 0));
                let written = match size {
                    sake_cpu::ieee::Size::Single => low,
                    sake_cpu::ieee::Size::Double => alloc::format!("(store {low} {} {p}fhi{k})", xmm_index(dst, 1)),
                };
                (m, written, alloc::format!("{p}fmx{k}"))
            }
            Effect::Float(Float::Packed { dst, .. }) => {
                let mut written = x;
                for (at, name) in [(0, "flo"), (1, "fhi"), (2, "flou"), (3, "fhiu")] {
                    written = alloc::format!("(store {written} {} {p}{name}{k})", xmm_index(dst, at));
                }
                (m, written, alloc::format!("{p}fmx{k}"))
            }
            Effect::Float(Float::ToInt { .. }) => {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {p}flo{k})").map_err(fmt)?;
                (m, x, alloc::format!("{p}fmx{k}"))
            }
            // 書く x87 の命令は、書くなら書く値の欄を書く (64 ビットは二つの欄、16 ビットは下位)。
            Effect::X87(step) => match step.stored_bits() {
                Some(bits) => {
                    let addr = v(step.addr);
                    let low = alloc::format!("{p}xl0{k}");
                    let mut stored = if bits == 16 { write(&m, &addr, &low, Width::W16) } else { write(&m, &addr, &low, Width::W32) };
                    if bits >= 64 {
                        stored = write(&stored, &alloc::format!("(bvadd {addr} #x00000004)"), &alloc::format!("{p}xl1{k}"), Width::W32);
                    }
                    (alloc::format!("(ite {p}xw{k} {stored} {m})"), x, mx)
                }
                None => (m, x, mx),
            },
            Effect::Mmx(step) => (mmx_memory(p, k, m, step), x, mx),
        };
        writeln!(out, "(define-fun {p}m{next} () (Array (_ BitVec 32) (_ BitVec 8)) {memory})\n(define-fun {p}x{next} () (Array (_ BitVec 5) (_ BitVec 32)) {xmm})\n(define-fun {p}mx{next} () (_ BitVec 32) {control})\n(define-fun {p}f{next} () (_ BitVec 32) {x87})").map_err(fmt)?;
    }
    pending.emit_until(out, u32::MAX, &mut cursor).map_err(fmt)?;
    for (i, step) in block.steps.iter().enumerate() {
        let oks: String = (0..step.end).fold(String::new(), |mut text, k| { text.push_str(&alloc::format!(" {p}ok{k}")); text });
        writeln!(out, "(define-fun {p}done{i} () Bool (and true{oks}))").map_err(fmt)?;
    }
    // 最初に失敗したアクセス (番地と、種類・幅の番号)。全て成功したら 0。
    let mut addr = String::from("#x00000000");
    let mut code = String::from("#x00000000");
    for (k, effect) in block.effects.iter().enumerate().rev() {
        // 例外の番地は 0 (種類の番号で区別する)。
        let at = fault_addr(*effect).map_or_else(|| String::from("#x00000000"), |at| alloc::format!("{p}{}", at.0));
        addr = alloc::format!("(ite {p}ok{k} {addr} {at})");
        code = alloc::format!("(ite {p}ok{k} {code} #x{:08x})", access_code(*effect));
    }
    writeln!(out, "(define-fun {p}fault () (_ BitVec 32) {addr})\n(define-fun {p}access () (_ BitVec 32) {code})").map_err(fmt)?;
    Ok(())
}

/// 作用 `k` の MMX の命令 `step` の未解釈の関数の値を、名前の頭 `p` で `out` の末尾へ書く (`m`・`f` は作用の前のメモリと x87 の状態の
/// 名前)。
///
/// # 契約
/// - 拒む: `out` へ書けなければ、その誤り
/// - 後: 成否・後の x87 の状態・結果の値・書く値の欄の定義を、命令の番地・x87 の状態・読むメモリの相手・汎用レジスタの値の関数として `out` の末尾へ書く @test(outcome_finds_a_wrong_mmx_transformation)
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで書いた問い。outcome は失敗のとき問いを捨てる
///
/// 篩型で絞らない: 番号はどの値でも (SMT の文を書くだけ)
#[flux_rs::spec(fn(&mut String, char, usize, (&str, &str), MmxStep) -> core::fmt::Result)]
fn mmx_definitions(out: &mut String, p: char, k: usize, (m, f): (&str, &str), step: MmxStep) -> core::fmt::Result {
    let addr = alloc::format!("{p}{}", step.addr.0);
    let zero = || String::from("#x00000000");
    // 読むメモリの相手の二つの欄 (2・4 バイトなら二つ目は 0)。
    let (low, high) = match step.memory() {
        Some((Way::Load, 2)) => (read(m, &addr, Width::W16), zero()),
        Some((Way::Load, 8)) => (read(m, &addr, Width::W32), read(m, &alloc::format!("(bvadd {addr} #x00000004)"), Width::W32)),
        Some((Way::Load, _)) => (read(m, &addr, Width::W32), zero()),
        Some((Way::Store, _)) | None => (zero(), zero()),
    };
    let args = alloc::format!("#x{:08x} {f} {low} {high} {p}{}", step.at, step.value.0);
    for (name, sort) in MMX_FUNCTIONS {
        writeln!(out, "(define-fun {p}{name}{k} () {sort} ({name} {args}))")?;
    }
    if step.yields() {
        writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {p}mval{k})")?;
    }
    Ok(())
}

/// 作用 `k` の MMX の命令 `step` の後のメモリの配列の式 (`m` は前の配列)。
///
/// # 契約
/// - 後: 書く命令なら、書く番地に [`mmx_definitions`] の書く値の欄 (4 バイトなら下位だけ) を置いた配列、書かない命令なら `m` @test(outcome_finds_a_wrong_mmx_transformation)
///
/// 篩型で絞らない: 番号はどの値でも (SMT の式を書くだけ)
#[flux_rs::spec(fn(char, usize, String, MmxStep) -> String)]
fn mmx_memory(p: char, k: usize, m: String, step: MmxStep) -> String {
    let Some((Way::Store, bytes)) = step.memory() else { return m };
    let addr = alloc::format!("{p}{}", step.addr.0);
    let low = write(&m, &addr, &alloc::format!("{p}ml0{k}"), Width::W32);
    if bytes == 8 { write(&low, &alloc::format!("(bvadd {addr} #x00000004)"), &alloc::format!("{p}ml1{k}"), Width::W32) } else { low }
}

/// 作用 `k` の SSE の浮動小数点の作用 `float` の未解釈の関数の値を、名前の頭 `p` で `out` の末尾へ書く (`x`・`mx` は作用の前の XMM と
/// MXCSR の名前。値の名前は頭 `p` と番号)。
///
/// # 契約
/// - 拒む: `out` へ書けなければ、その誤り
/// - 後: 成否・結果の下位と上位の欄・後の MXCSR の定義 (パックは上位の組の結果も) を `out` の末尾へ書く @test(outcome_finds_a_wrong_sse_transformation_in_shard_0)
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで書いた問い。outcome は失敗のとき問いを捨てる
///
/// 篩型で絞らない: 番号はどの値でも (SMT の文を書くだけ)
#[flux_rs::spec(fn(&mut String, char, usize, (&str, &str), Float) -> core::fmt::Result)]
fn float_definitions(out: &mut String, p: char, k: usize, (x, mx): (&str, &str), float: Float) -> core::fmt::Result {
    let v = |value: Value| alloc::format!("{p}{}", value.0);
    // 未解釈の関数の入力: (種類の番号、一つ目の下位二つの欄、二つ目の二つの値、MXCSR)。
    let lane = |xmm: u8, at: u8| alloc::format!("(select {x} {})", xmm_index(xmm, at));
    let zero = String::from("#x00000000");
    let code = float_code(float);
    let operands = match float {
        Float::Scalar { dst, low, high, op: _, size: _ } => Some(([lane(dst, 0), lane(dst, 1)], [v(low), v(high)])),
        Float::FromInt { dst, value, size: _ } => Some(([lane(dst, 0), lane(dst, 1)], [v(value), zero])),
        Float::ToInt { low, high, size: _, truncate: _ } => Some(([zero.clone(), zero], [v(low), v(high)])),
        // パック: 下位の 64 ビットの組に関数を当てた後の MXCSR で上位の組に当てる。成否は両方、結果は組ごと。
        Float::Packed { dst, src: [s0, s1, s2, s3], op: _, size: _ } => {
            let low = alloc::format!("#x{code:02x} {} {} {} {} {mx}", lane(dst, 0), lane(dst, 1), v(s0), v(s1));
            writeln!(out, "(define-fun {p}fmxa{k} () (_ BitVec 32) (fmx {low}))")?;
            let high = alloc::format!("#x{code:02x} {} {} {} {} {p}fmxa{k}", lane(dst, 2), lane(dst, 3), v(s2), v(s3));
            writeln!(out, "(define-fun {p}fok{k} () Bool (and (fok {low}) (fok {high})))")?;
            for (name, args) in [("flo", &low), ("fhi", &low), ("fmx", &high)] {
                writeln!(out, "(define-fun {p}{name}{k} () (_ BitVec 32) ({name} {args}))")?;
            }
            for (name, args) in [("flo", &high), ("fhi", &high)] {
                writeln!(out, "(define-fun {p}{name}u{k} () (_ BitVec 32) ({name} {args}))")?;
            }
            None
        }
    };
    if let Some(([f0, f1], [s0, s1])) = operands {
        let args = alloc::format!("#x{code:02x} {f0} {f1} {s0} {s1} {mx}");
        for (name, sort) in FLOAT_FUNCTIONS {
            writeln!(out, "(define-fun {p}{name}{k} () {sort} ({name} {args}))")?;
        }
    }
    Ok(())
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
    for (kind, bits) in [('r', 8), ('r', 16), ('r', 32), ('r', 64), ('r', 128), ('w', 8), ('w', 16), ('w', 32), ('w', 64), ('w', 80), ('w', 128)] {
        out.push_str(&alloc::format!("(declare-fun ok{kind}{bits} ((_ BitVec 32)) Bool)\n"));
    }
    // XMM と MXCSR、浮動小数点の作用の入力の組と、その未解釈の関数。XMM の違いは違う欄 `xprobe` があることとして問う。
    out.push_str("(declare-const xmm (Array (_ BitVec 5) (_ BitVec 32)))\n(declare-const mxcsr (_ BitVec 32))\n(declare-const xprobe (_ BitVec 5))\n");
    for (name, sort) in FLOAT_FUNCTIONS {
        out.push_str(&alloc::format!("(declare-fun {name} ((_ BitVec 8) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32)) {sort})\n"));
    }
    // x87 の状態の印と、x87 の作用の未解釈の関数。
    out.push_str("(declare-const x87 (_ BitVec 32))\n(declare-fun xwait ((_ BitVec 32)) Bool)\n");
    for (name, sort) in X87_FUNCTIONS {
        out.push_str(&alloc::format!("(declare-fun {name} ((_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32)) {sort})\n"));
    }
    for (name, sort) in MMX_FUNCTIONS {
        out.push_str(&alloc::format!("(declare-fun {name} ((_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32) (_ BitVec 32)) {sort})\n"));
    }
    define(&mut out, 'a', a)?;
    define(&mut out, 'b', b)?;
    out.push_str("(assert (or false");
    for (i, (x, y)) in a.steps.iter().zip(&b.steps).enumerate() {
        out.push_str(&alloc::format!("\n  (distinct adone{i} bdone{i})"));
        for (xv, yv) in x.after.values().zip(y.after.values()) {
            out.push_str(&alloc::format!("\n  (and adone{i} (distinct a{} b{}))", xv.0, yv.0));
        }
        // 一歩の後のメモリ・XMM・MXCSR・浮動小数点の作用の状態 (側 `side` の名前)。
        let after = |side: char, end: u32| [alloc::format!("(select {side}m{end} probe)"), alloc::format!("(select {side}x{end} xprobe)"), alloc::format!("{side}mx{end}"), alloc::format!("{side}f{end}")];
        for (xv, yv) in after('a', x.end).iter().zip(&after('b', y.end)) {
            out.push_str(&alloc::format!("\n  (and adone{i} (distinct {xv} {yv}))"));
        }
    }
    out.push_str("\n  (distinct afault bfault)\n  (distinct aaccess baccess)");
    out.push_str("))\n");
    out.push_str(CHECK);
    Ok(out)
}
