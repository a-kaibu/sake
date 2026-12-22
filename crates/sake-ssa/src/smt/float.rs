//! 浮動小数点の演算の、SMT-LIB2 の関数。欄 (32・64 ビットのビット列) から欄への関数の名前で式を書く。
//!
//! 同値の問いでは、関数を中身の無い関数として宣言する: 同じ引数なら同じ値、ということだけを使って証明する (中身をビットに展開すると、
//! 倍精度の積や商は解けない)。簡約は浮動小数点の演算の中身を使わないので、これで足りる。関数の中身 (IEEE 754 の理論で書いた定義) は
//! [`interpreted`] が与え、試験が評価の値と照合する。

use alloc::format;
use alloc::string::String;

use sake_cpu::ieee::Size;

use crate::ir::vector::{Change, FloatBin, FloatUn, Order, Sign, Toward};

/// 関数の名前の始まり (他の名前とは重ならない)。
const PREFIX: &str = "f_";

/// 中身の無い関数の混じる問いの解き方: 同じ関数の呼び出しの組ごとの等式へ直してから、ビット列の手順で解く。
const CHECK: &str = "(check-sat-using (then simplify ackermannize_bv qfbv))\n";

/// 大きさのビットの数。
///
/// # 契約
/// - 後: 単精度なら 32、倍精度なら 64 @flux
#[flux_rs::spec(fn(Size) -> u32{v: v == 32 || v == 64})]
pub(super) const fn bits(size: Size) -> u32 {
    match size {
        Size::Single => 32,
        Size::Double => 64,
    }
}

/// 順序の問いの関数の名前。
///
/// # 契約
/// - 後: 問いと大きさごとに違う名前
pub(super) fn order(order: Order, size: Size) -> String {
    let name = match order {
        Order::Equal => "eq",
        Order::NotEqual => "ne",
        Order::Less => "lt",
        Order::LessEqual => "le",
    };
    format!("{PREFIX}{name}{}", bits(size))
}

/// 二項演算の関数の名前。
///
/// # 契約
/// - 後: 演算と大きさごとに違う名前
pub(super) fn bin(op: FloatBin, size: Size) -> String {
    let name = match op {
        FloatBin::Add => "add",
        FloatBin::Sub => "sub",
        FloatBin::Mul => "mul",
        FloatBin::Div => "div",
        FloatBin::Least => "least",
        FloatBin::Most => "most",
        FloatBin::Compare(asked) => return order(asked, size),
    };
    format!("{PREFIX}{name}{}", bits(size))
}

/// 丸めの向きの名前。
///
/// # 契約
/// - 後: 向きごとに違う、IEEE 754 の理論の丸めの名前
const fn rounding(toward: Toward) -> &'static str {
    match toward {
        Toward::Nearest => "RNE",
        Toward::Zero => "RTZ",
        Toward::Down => "RTN",
        Toward::Up => "RTP",
    }
}

/// 単項演算の関数の名前。
///
/// # 契約
/// - 後: 演算と大きさごとに違う名前
pub(super) fn un(op: FloatUn, size: Size) -> String {
    let name = match op {
        FloatUn::Abs => "abs",
        FloatUn::Neg => "neg",
        FloatUn::Sqrt => "sqrt",
        FloatUn::Round(toward) => rounding(toward),
    };
    format!("{PREFIX}{name}{}", bits(size))
}

/// 大きさ `from` の値をもう一方の大きさにする関数の名前。
///
/// # 契約
/// - 後: 大きさごとに違う名前
pub(super) fn resize(from: Size) -> String {
    format!("{PREFIX}resize{}", bits(from))
}

/// 幅 `width` の整数と大きさ `size` の値の間の変換の関数の名前。
///
/// # 契約
/// - 後: 向き・符号・幅・大きさごとに違う名前
///
/// 篩型で絞らない: 幅はどの値でも (名前に書くだけ)
#[flux_rs::spec(fn(bool, Sign, u32, Size) -> String)]
pub(super) fn whole(to: bool, sign: Sign, width: u32, size: Size) -> String {
    let way = if to { "to" } else { "from" };
    let sign = match sign {
        Sign::Signed => "s",
        Sign::Unsigned => "u",
    };
    format!("{PREFIX}{way}_{sign}{width}_{}", bits(size))
}

/// 変換の関数の名前。
///
/// # 契約
/// - 後: 変換ごとに違う名前
pub(super) fn change(op: Change) -> String {
    match op {
        Change::Promote => resize(Size::Single),
        Change::Demote => resize(Size::Double),
        Change::FromInts(sign, size) => whole(false, sign, 32, size),
        Change::ToInts(sign, size) => whole(true, sign, 32, size),
    }
}

/// 関数の型と中身。
struct Function {
    name: String,
    /// 引数のビットの数。
    from: u32,
    /// 引数が二つか。
    two: bool,
    /// 結果のビットの数。
    to: u32,
    /// 引数 `x`・`y` での中身。
    body: String,
}

/// ビット列 `x` を大きさ `size` の値と読む式。
///
/// # 契約
/// - 後: IEEE 754 の理論の値の式
fn read(size: Size, x: &str) -> String {
    format!("((_ to_fp {}) {x})", shape(size))
}

/// 指数部と仮数部 (隠れたビットを含む) のビットの数。
///
/// # 契約
/// - 後: IEEE 754 の理論の型の番号
const fn shape(size: Size) -> &'static str {
    match size {
        Size::Single => "8 24",
        Size::Double => "11 53",
    }
}

/// 値の式 `r` のビット列。NaN なら決まった NaN。
///
/// # 契約
/// - 後: 大きさ `size` のビット列の式
fn written(size: Size, r: &str) -> String {
    let nan = match size {
        Size::Single => "#x7fc00000",
        Size::Double => "#x7ff8000000000000",
    };
    format!("(let ((r {r})) (ite (fp.isNaN r) {nan} (fp.to_ieee_bv r)))")
}

/// 全ての関数。
///
/// # 契約
/// - 後: [`bin`]・[`un`]・[`change`]・[`whole`] の返す名前の関数を一度ずつ @test(vector_formulas_mean_what_the_lane_functions_compute)
fn functions() -> alloc::vec::Vec<Function> {
    let mut all = alloc::vec::Vec::new();
    for size in [Size::Single, Size::Double] {
        let width = bits(size);
        let (x, y) = (read(size, "x"), read(size, "y"));
        for (op, name) in [(FloatBin::Add, "fp.add"), (FloatBin::Sub, "fp.sub"), (FloatBin::Mul, "fp.mul"), (FloatBin::Div, "fp.div")] {
            all.push(Function { name: bin(op, size), from: width, two: true, to: width, body: written(size, &format!("({name} RNE {x} {y})")) });
        }
        for (op, body) in [(FloatBin::Least, format!("(ite (fp.lt {y} {x}) y x)")), (FloatBin::Most, format!("(ite (fp.lt {x} {y}) y x)"))] {
            all.push(Function { name: bin(op, size), from: width, two: true, to: width, body });
        }
        for (asked, holds) in [(Order::Equal, format!("(fp.eq {x} {y})")), (Order::NotEqual, format!("(not (fp.eq {x} {y}))")), (Order::Less, format!("(fp.lt {x} {y})")), (Order::LessEqual, format!("(fp.leq {x} {y})"))] {
            all.push(Function { name: order(asked, size), from: width, two: true, to: 1, body: format!("(ite {holds} #b1 #b0)") });
        }
        let top = width.saturating_sub(1);
        let sign = format!("(bvshl (_ bv1 {width}) (_ bv{top} {width}))");
        for (op, body) in [(FloatUn::Abs, format!("(bvand x (bvnot {sign}))")), (FloatUn::Neg, format!("(bvxor x {sign})")), (FloatUn::Sqrt, written(size, &format!("(fp.sqrt RNE {x})")))] {
            all.push(Function { name: un(op, size), from: width, two: false, to: width, body });
        }
        for toward in Toward::ALL {
            all.push(Function { name: un(FloatUn::Round(toward), size), from: width, two: false, to: width, body: written(size, &format!("(fp.roundToIntegral {} {x})", rounding(toward))) });
        }
        all.push(Function { name: resize(size), from: width, two: false, to: bits(size.other()), body: written(size.other(), &format!("((_ to_fp {}) RNE {x})", shape(size.other()))) });
        for integer in [32u32, 64] {
            for (sign, from, to) in [(Sign::Signed, "to_fp", "fp.to_sbv"), (Sign::Unsigned, "to_fp_unsigned", "fp.to_ubv")] {
                all.push(Function { name: whole(false, sign, integer, size), from: integer, two: false, to: width, body: written(size, &format!("((_ {from} {}) RNE x)", shape(size))) });
                all.push(Function { name: whole(true, sign, integer, size), from: width, two: false, to: integer, body: saturated(sign, integer, size, to) });
            }
        }
    }
    all
}

/// 引数 `x` を 0 の方へ丸めた、幅 `width` の整数の式。
///
/// # 契約
/// - 後: 範囲の外は近い方の端、NaN は 0 の整数の式
///
/// 篩型で絞らない: 幅はどの値でも (式を書くだけ)
#[flux_rs::spec(fn(Sign, u32, Size, &str) -> String)]
fn saturated(sign: Sign, width: u32, size: Size, convert: &str) -> String {
    let x = read(size, "x");
    let real = |power: u32, negative: bool| {
        // 2 の `power` 乗: 1 を `power` だけずらした、幅の広い整数から作る。
        let whole = format!("(bvshl (_ bv1 66) (_ bv{power} 66))");
        let whole = if negative { format!("(bvneg {whole})") } else { whole };
        format!("((_ to_fp {}) RNE {whole})", shape(size))
    };
    let last = width.saturating_sub(1);
    let top = format!("(bvshl (_ bv1 {width}) (_ bv{last} {width}))");
    let (above, below, most, least) = match sign {
        Sign::Signed => (real(last, false), format!("(fp.lt {x} {})", real(last, true)), format!("(bvnot {top})"), top),
        Sign::Unsigned => (real(width, false), format!("(fp.lt {x} ((_ to_fp {}) RNE (_ bv0 66)))", shape(size)), format!("(bvnot (_ bv0 {width}))"), format!("(_ bv0 {width})")),
    };
    format!("(ite (fp.isNaN {x}) (_ bv0 {width}) (ite (fp.geq {x} {above}) {most} (ite {below} {least} ((_ {convert} {width}) RTZ {x}))))")
}

/// 問いの始めに置く、関数の宣言 (`defined` なら中身のある定義)。
///
/// # 契約
/// - 後: 全ての関数の宣言か定義
fn prelude(defined: bool) -> String {
    let mut out = String::new();
    for Function { name, from, two, to, body } in functions() {
        let sort = format!("(_ BitVec {from})");
        out.push_str(&match (defined, two) {
            (true, true) => format!("(define-fun {name} ((x {sort}) (y {sort})) (_ BitVec {to}) {body})\n"),
            (true, false) => format!("(define-fun {name} ((x {sort})) (_ BitVec {to}) {body})\n"),
            (false, true) => format!("(declare-fun {name} ({sort} {sort}) (_ BitVec {to}))\n"),
            (false, false) => format!("(declare-fun {name} ({sort}) (_ BitVec {to}))\n"),
        });
    }
    out
}

/// 問いの本体 `body` に、使う関数の宣言と解き方を足した問い。`check` は関数を使わない問いの解き方。
///
/// # 契約
/// - 後: `body` が関数を使えば、宣言と、中身の無い関数の混じる問いの解き方を足したもの。使わなければビット列の問い
pub(super) fn asked(body: &str, check: &str) -> String {
    if body.contains(&format!("({PREFIX}")) {
        format!("(set-logic ALL)\n{}{body}{CHECK}", prelude(false))
    } else {
        format!("(set-logic QF_BV)\n{body}{check}")
    }
}

/// 同値の問い `query` の浮動小数点の関数に、IEEE 754 の理論で書いた中身を与えた問い。
///
/// # 契約
/// - 後: 関数の宣言を定義に置き換え、浮動小数点の理論の解き方を使う問い。浮動小数点の関数を使わない問いは、そのまま @test(vector_formulas_mean_what_the_lane_functions_compute)
#[must_use]
pub fn interpreted(query: &str) -> String {
    query.replacen(&prelude(false), &prelude(true), 1).replacen(CHECK, "(check-sat-using qffp)\n", 1)
}
