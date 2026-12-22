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
//!   ことだけを置く。CVTDQ2PD は必ず成功して MXCSR を変えず、半分ごとの結果は整数だけの関数。
//! - x87 の状態は 32 ビットの印 `x87` で表す。x87 の命令の計算の成否・後の状態・返す値・書くか・書く値の二つの欄は、命令の
//!   番地と入力 (前の状態、読んだ値の二つの欄、メモリの相手の実効アドレス、EFLAGS) の未解釈の関数 (`xok`・`xst`・`xval`・`xw`・`xl0`・`xl1`)、待つ
//!   確かめの成否は前の状態の未解釈の関数 `xwait`。同じ命令と入力なら同じ結果になることだけを置く。書く命令は、書くなら
//!   書く番地の書き込みの成否も要る。

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use sake_cpu::{Reg, Width};

use super::{CHECK, Shape, expr, input_name};
use sake_cpu::alu::DivideError;
use sake_cpu::inst::Trap;
use sake_cpu::inst::sse::{Convert, Int, Lane, Mix, Shift};

use crate::ir::{Arith, Block, Effect, Float, Input, Node, Value, Vector};

/// 浮動小数点の作用の種類の番号 (違う種類は違う番号、16 ビット)。
///
/// # 契約
/// - 後: 作用の形 (スカラーとパックの演算・整数からの変換 (一つと二つ)・整数への変換・COMIS・シフト)、演算、大きさ、切り捨てか、静かな NaN でも無効か、欄の幅を区別する 16 ビットの番号 @test(outcome_finds_a_wrong_transformation_in_shard_0)
///
/// 篩型で絞らない: 16 ビットに収まることはビットごとの積和の性質で、Flux はビット演算の範囲を追えない (docs/flux.md)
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
        // 二つの大きさの分を空けた 0x80 からの番号 (パックは 0x40 が立つ)。
        Arith::Compare(predicate) => 0x40 | predicate.number(),
    };
    let shift = |op: Shift| match op {
        Shift::Left => 0,
        Shift::Right => 1,
        Shift::Arithmetic => 2,
    };
    match float {
        Float::Scalar { op, size: s, dst: _, low: _, high: _ } => (arith(op) << 1) | size(s),
        Float::Packed { op, size: s, dst: _, src: _ } => 0x40 | (arith(op) << 1) | size(s),
        Float::FromInt { size: s, dst: _, value: _ } => 0x10 | size(s),
        Float::FromInts { dst: _, values: _ } => 0x18,
        Float::ToInt { size: s, truncate, low: _, high: _ } => 0x20 | (u32::from(truncate) << 1) | size(s),
        Float::CompareFlags { size: s, signaling, a: _, low: _, high: _ } => 0x30 | (u32::from(signaling) << 1) | size(s),
        Float::Resize { from, dst: _, low: _, high: _ } => 0x38 | size(from),
        Float::Vector { op, dst: _, src: _ } => 0x100 | vector_code(op),
        Float::Shift { op, lane: width, dst: _, count: _ } => 0xA0 | (shift(op) << 2) | lane_code(width),
    }
}

/// 欄の幅の番号。
///
/// # 契約
/// - 後: B・W・D・Q の順に 0 から 3 @flux
#[flux_rs::spec(fn(Lane) -> u32{v: v < 4})]
const fn lane_code(lane: Lane) -> u32 {
    match lane {
        Lane::B => 0,
        Lane::W => 1,
        Lane::D => 2,
        Lane::Q => 3,
    }
}

/// 128 ビットの演算の番号 (違う演算は違う番号、8 ビット)。
///
/// # 契約
/// - 後: 整数の演算は演算の番号と欄の幅、並べ替え・詰め込みは 0x40 から、変換は 0x60 から @test(vector_codes_tell_every_operation_apart)
///
/// 篩型で絞らない: 8 ビットに収まることはビットごとの積和の性質で、Flux はビット演算の範囲を追えない (docs/flux.md)
#[flux_rs::spec(fn(Vector) -> u32)]
fn vector_code(op: Vector) -> u32 {
    let size = |size: sake_cpu::ieee::Size| match size {
        sake_cpu::ieee::Size::Single => 0,
        sake_cpu::ieee::Size::Double => 1,
    };
    let int = |op: Int| match op {
        Int::Add => 0,
        Int::Sub => 1,
        Int::AddSigned => 2,
        Int::AddUnsigned => 3,
        Int::SubSigned => 4,
        Int::SubUnsigned => 5,
        Int::Equal => 6,
        Int::Greater => 7,
        Int::MulLow => 8,
        Int::MulHigh => 9,
        Int::MulHighUnsigned => 10,
        Int::Average => 11,
        Int::MinUnsigned => 12,
        Int::MaxUnsigned => 13,
        Int::MinSigned => 14,
        Int::MaxSigned => 15,
    };
    match op {
        Vector::Int(op, lane) => (int(op) << 2) | lane_code(lane),
        Vector::Mix(Mix::UnpackLow(lane)) => 0x40 | lane_code(lane),
        Vector::Mix(Mix::UnpackHigh(lane)) => 0x44 | lane_code(lane),
        Vector::Mix(Mix::PackSigned(lane)) => 0x48 | lane_code(lane),
        Vector::Mix(Mix::PackUnsigned) => 0x4C,
        Vector::Mix(Mix::MulWide) => 0x4D,
        Vector::Mix(Mix::MulAdd) => 0x4E,
        Vector::Mix(Mix::SumAbsDiff) => 0x4F,
        Vector::Convert(Convert::Packed(from)) => 0x60 | size(from),
        Vector::Convert(Convert::IntsToSingles) => 0x62,
        Vector::Convert(Convert::IntsToDoubles) => 0x63,
        Vector::Convert(Convert::SinglesToInts(truncate)) => 0x64 | u32::from(truncate),
        Vector::Convert(Convert::DoublesToInts(truncate)) => 0x66 | u32::from(truncate),
    }
}

/// 128 ビットの演算の未解釈の関数 (名前と値の種類): 成否、結果の四つの欄 (下位から)、後の MXCSR。入力は (種類の番号、一つ目の
/// 四つの欄、二つ目の四つの値、MXCSR)。整数の演算の成否と後の MXCSR は使わず、MXCSR の入力は 0 にする。
const VECTOR_FUNCTIONS: [(&str, &str); 6] = [("vok", "Bool"), ("vl0", "(_ BitVec 32)"), ("vl1", "(_ BitVec 32)"), ("vl2", "(_ BitVec 32)"), ("vl3", "(_ BitVec 32)"), ("vmx", "(_ BitVec 32)")];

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
        Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr => return String::from("true"),
        Effect::Float(_) => return alloc::format!("{p}fok{k}"),
        Effect::X87Wait => return alloc::format!("(xwait {p}f{k})"),
        Effect::X87(step) => {
            return match step.stored_bits() {
                Some(bits) => alloc::format!("(and {p}xok{k} (=> {p}xw{k} (okw{bits} {p}{})))", step.addr.0),
                None => alloc::format!("{p}xok{k}"),
            };
        }
    };
    alloc::format!("(ok{kind}{bits} {p}{})", addr.0)
}

/// 失敗した作用の種類の番号。
///
/// # 契約
/// - 後: 作用 `effect` の種類と幅の番号 (読み出し 0・書き込み 4 に、幅 8・16・32 で 1・2・3 を足す。広い読み出しは 32、広い書き込みは 64 にバイト数を足す。例外は 8 に例外の種類と値の組を 16 ビット左へずらして足す。浮動小数点の作用は 16 に種類の番号を 16 ビット左へずらして足す。x87 の待つ確かめは 128、x87 の命令の計算は 256。欄と XMM の欄の作用は失敗しないので 0)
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
        Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr => 0,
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
        Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait => None,
    }
}

/// x87 の命令の計算の未解釈の関数 (名前と値の種類): 成否、後の状態、返す値、書くか、書く値の 32 ビットの欄 (下位から三つ)。入力は (命令の
/// 番地、前の状態、読んだ値の三つの欄、メモリの相手の実効アドレス、EFLAGS)。
const X87_FUNCTIONS: [(&str, &str); 7] = [("xok", "Bool"), ("xst", "(_ BitVec 32)"), ("xval", "(_ BitVec 32)"), ("xw", "Bool"), ("xl0", "(_ BitVec 32)"), ("xl1", "(_ BitVec 32)"), ("xl2", "(_ BitVec 32)")];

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
            Effect::Float(Float::ToInt { .. } | Float::CompareFlags { .. }) => {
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

/// XMM `dst` の最下位の欄 (大きさ `size`) だけを書く作用 `k` の後の (メモリ、XMM、MXCSR) の式 (`m`・`x` は作用の前)。
///
/// # 契約
/// - 後: メモリはそのまま、XMM は単精度なら欄 0、倍精度なら欄 0 と 1 を作用の結果にし、MXCSR は作用の後の値
///
/// 篩型で絞らない: 番号はどの値でも (式の文字列に埋めるだけ)
#[flux_rs::spec(fn(char, usize, (String, &str), u8, sake_cpu::ieee::Size) -> (String, String, String))]
fn low_written(p: char, k: usize, (m, x): (String, &str), dst: u8, size: sake_cpu::ieee::Size) -> (String, String, String) {
    let low = alloc::format!("(store {x} {} {p}flo{k})", xmm_index(dst, 0));
    let written = match size {
        sake_cpu::ieee::Size::Single => low,
        sake_cpu::ieee::Size::Double => alloc::format!("(store {low} {} {p}fhi{k})", xmm_index(dst, 1)),
    };
    (m, written, alloc::format!("{p}fmx{k}"))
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
        Float::Scalar { dst, low, high, op: _, size: _ } | Float::Resize { dst, low, high, from: _ } => Some(([lane(dst, 0), lane(dst, 1)], [v(low), v(high)])),
        Float::FromInt { dst, value, size: _ } => Some(([lane(dst, 0), lane(dst, 1)], [v(value), zero])),
        Float::ToInt { low, high, size: _, truncate: _ } => Some(([zero.clone(), zero], [v(low), v(high)])),
        // 128 ビットの演算: 整数の演算は必ず成功して MXCSR を読まず変えず、変換は一つ目を読まない。
        Float::Vector { op, dst, src } => {
            let convert = matches!(op, Vector::Convert(_));
            let [a0, a1, a2, a3] = [0, 1, 2, 3].map(|at| if convert { zero.clone() } else { lane(dst, at) });
            let [b0, b1, b2, b3] = src.map(v);
            let args = alloc::format!("#x{code:04x} {a0} {a1} {a2} {a3} {b0} {b1} {b2} {b3} {}", if convert { mx } else { &zero });
            if convert {
                writeln!(out, "(define-fun {p}fok{k} () Bool (vok {args}))\n(define-fun {p}fmx{k} () (_ BitVec 32) (vmx {args}))")?;
            } else {
                writeln!(out, "(define-fun {p}fok{k} () Bool true)\n(define-fun {p}fmx{k} () (_ BitVec 32) {mx})")?;
            }
            for (name, function) in [("flo", "vl0"), ("fhi", "vl1"), ("flou", "vl2"), ("fhiu", "vl3")] {
                writeln!(out, "(define-fun {p}{name}{k} () (_ BitVec 32) ({function} {args}))")?;
            }
            None
        }
        Float::CompareFlags { a, low, high, size: _, signaling: _ } => Some(([lane(a, 0), lane(a, 1)], [v(low), v(high)])),
        // シフト: 必ず成功し、MXCSR を読まず変えない。半分ごとの値は、その半分と量だけの関数。
        Float::Shift { dst, count: [low, high], op: _, lane: _ } => {
            writeln!(out, "(define-fun {p}fok{k} () Bool true)\n(define-fun {p}fmx{k} () (_ BitVec 32) {mx})")?;
            for (name, half, first) in [("flo", "", 0), ("fhi", "", 0), ("flo", "u", 2), ("fhi", "u", 2)] {
                writeln!(out, "(define-fun {p}{name}{half}{k} () (_ BitVec 32) ({name} #x{code:04x} {} {} {} {} {zero}))", lane(dst, first), lane(dst, first | 1), v(low), v(high))?;
            }
            None
        }
        // CVTDQ2PD: 必ず成功し、MXCSR に依らず変えない。半分ごとの値は整数だけの関数。
        Float::FromInts { dst: _, values: [low, high] } => {
            writeln!(out, "(define-fun {p}fok{k} () Bool true)\n(define-fun {p}fmx{k} () (_ BitVec 32) {mx})")?;
            for (name, half, value) in [("flo", "", low), ("fhi", "", low), ("flo", "u", high), ("fhi", "u", high)] {
                writeln!(out, "(define-fun {p}{name}{half}{k} () (_ BitVec 32) ({name} #x{code:04x} {zero} {zero} {} {zero} {zero}))", v(value))?;
            }
            None
        }
        // パック: 下位の 64 ビットの組に関数を当てた後の MXCSR で上位の組に当てる。成否は両方、結果は組ごと。
        Float::Packed { dst, src: [s0, s1, s2, s3], op: _, size: _ } => {
            let low = alloc::format!("#x{code:04x} {} {} {} {} {mx}", lane(dst, 0), lane(dst, 1), v(s0), v(s1));
            writeln!(out, "(define-fun {p}fmxa{k} () (_ BitVec 32) (fmx {low}))")?;
            let high = alloc::format!("#x{code:04x} {} {} {} {} {p}fmxa{k}", lane(dst, 2), lane(dst, 3), v(s2), v(s3));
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
        let args = alloc::format!("#x{code:04x} {f0} {f1} {s0} {s1} {mx}");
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
