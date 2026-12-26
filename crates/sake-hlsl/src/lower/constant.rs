//! 書かれた値だけの演算の答えと、値の分かる引数での書き換え。

use sake_num::{Absent, OrAbsent as _};

use crate::lower::code::{Cell, Op};

/// 1つの成分の演算を書き換えた形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Eased {
    /// 計算しなくてよい。
    Done(Cell),
    /// 別の命令にする。
    Turn(Op, Vec<Cell>),
    /// そのまま。
    Kept,
}

/// 真なら全部のビットが 1。
///
/// # 契約
/// - 後: 真なら全部のビットが 1 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(bool) -> u32)]
const fn mask(value: bool) -> u32 {
    if value { u32::MAX } else { 0 }
}

/// 計算で出る NaN のビット。
const NAN: u32 = 0xffc0_0000;
/// 範囲の外の値で関数を呼んだ時の NaN のビット。
const OUTSIDE: u32 = 0xffc1_0000;

/// 小数の答えのビット。引数に NaN があれば、それを返す。
///
/// # 契約
/// - 後: 小数の答えのビット。引数に NaN があれば、それを返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(f32, &[f32]) -> u32)]
fn settled(value: f32, all: &[f32]) -> u32 {
    let known = all.iter().copied().find(|own| own.is_nan()).absent(Absent::NotFound, value);
    if known.is_nan() && known.to_bits() & 0x7fff_ffff != OUTSIDE & 0x7fff_ffff { NAN } else { known.to_bits() }
}

/// 書かれた値だけの、いくつもの命令になる組み込み関数 `name` の答え。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 書かれた値だけの、いくつもの命令になる組み込み関数 `name` の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&str, f32) -> Option<f32>)]
pub(super) fn curve(name: &str, own: f32) -> Option<f32> {
    let wide = f64::from(own);
    let far = wide.abs() > 1.0;
    let value = match name {
        "asin" if far => return Some(f32::from_bits(OUTSIDE & 0x7fff_ffff)),
        "acos" if far => return Some(f32::from_bits(OUTSIDE)),
        "log10" if own < 0.0 => return Some(f32::from_bits(OUTSIDE)),
        "asin" => libm::asin(wide),
        "acos" => libm::acos(wide),
        "atan" => libm::atan(wide),
        "sinh" => libm::sinh(wide),
        "cosh" => libm::cosh(wide),
        "tanh" => libm::tanh(wide),
        "log10" => libm::log10(wide),
        _ => return None,
    };
    Some(sake_raster::single::narrow(value))
}

/// 書かれた値だけの、答えが2つの演算の答え。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 書かれた値だけの、答えが2つの演算の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, &[&[Cell]], usize) -> Option<[Vec<Cell>; 2]>)]
pub(super) fn pair(op: Op, arguments: &[&[Cell]], width: usize) -> Option<[Vec<Cell>; 2]> {
    let at = |from: usize, lane: usize| arguments.get(from).and_then(|all| all.get(lane).or_else(|| all.first())).copied();
    let made: Vec<(Cell, Cell)> = (0..width)
        .map(|lane| {
            let own = at(0, lane)?;
            if op == Op::SINCOS {
                let value = f64::from(own.as_real()?);
                let narrow = |value: f64| Cell::real(sake_raster::single::narrow(value));
                return Some((narrow(libm::sin(value)), narrow(libm::cos(value))));
            }
            let other = at(1, lane)?;
            let (own, other) = (own.as_word()?, other.as_word()?);
            Some((Cell::word(own.checked_div(other)?), Cell::word(own.checked_rem(other)?)))
        })
        .collect::<Option<_>>()?;
    Some([made.iter().map(|own| own.0).collect(), made.iter().map(|own| own.1).collect()])
}

/// 小数の引数1つの演算。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 小数の引数1つの演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, f32) -> Option<f32>)]
fn real(op: Op, own: f32) -> Option<f32> {
    Some(match op {
        Op::FRC => own - own.floor(),
        Op::ROUND_NE => own.round_ties_even(),
        Op::ROUND_NI => own.floor(),
        Op::ROUND_PI => own.ceil(),
        Op::ROUND_Z if own.abs() >= 2_147_483_648.0 => -2_147_483_648.0,
        Op::ROUND_Z => own.trunc(),
        Op::SQRT | Op::RSQ | Op::LOG if own < 0.0 => f32::from_bits(OUTSIDE),
        Op::SQRT => own.sqrt(),
        Op::RSQ => own.sqrt().recip(),
        Op::EXP => libm::exp2f(own),
        Op::LOG => libm::log2f(own),
        Op::RCP => own.recip(),
        Op::DERIV_X | Op::DERIV_Y | Op::DERIV_X_COARSE | Op::DERIV_X_FINE | Op::DERIV_Y_COARSE | Op::DERIV_Y_FINE => 0.0,
        _ => return None,
    })
}

/// 小数の引数2つの演算。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 小数の引数2つの演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, f32, f32) -> Option<u32>)]
fn reals(op: Op, own: f32, other: f32) -> Option<u32> {
    let value = match op {
        Op::ADD => own + other,
        Op::MUL if (own == 0.0 && !other.is_nan()) || (other == 0.0 && !own.is_nan()) => 0.0,
        Op::MUL => own * other,
        Op::DIV => own / other,
        Op::MIN => own.min(other),
        Op::MAX => own.max(other),
        Op::LT => return Some(mask(own < other)),
        Op::GE => return Some(mask(own >= other)),
        Op::EQ => return Some(mask(own == other)),
        Op::NE => return Some(mask(own != other)),
        _ => return None,
    };
    Some(settled(value, &[own, other]))
}

/// 整数の引数2つの演算。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 整数の引数2つの演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, u32, u32) -> Option<u32>)]
fn words(op: Op, own: u32, other: u32) -> Option<u32> {
    let (left, right) = (own.cast_signed(), other.cast_signed());
    Some(match op {
        Op::IADD => own.wrapping_add(other),
        Op::IMUL | Op::UMUL => own.wrapping_mul(other),
        Op::AND => own & other,
        Op::OR => own | other,
        Op::XOR => own ^ other,
        Op::ISHL => own.wrapping_shl(other & 31),
        Op::USHR => own.wrapping_shr(other & 31),
        Op::ISHR => left.wrapping_shr(other & 31).cast_unsigned(),
        Op::IMIN => left.min(right).cast_unsigned(),
        Op::IMAX => left.max(right).cast_unsigned(),
        Op::UMIN => own.min(other),
        Op::UMAX => own.max(other),
        Op::ILT => mask(left < right),
        Op::IGE => mask(left >= right),
        Op::ULT => mask(own < other),
        Op::UGE => mask(own >= other),
        Op::IEQ => mask(own == other),
        Op::INE => mask(own != other),
        _ => return None,
    })
}

/// 書かれた値 `all` だけの演算 `op` の答え。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 書かれた値 `all` だけの演算 `op` の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, &[u32]) -> Option<u32>)]
pub(super) fn known(op: Op, all: &[u32]) -> Option<u32> {
    match *all {
        [own] => match op {
            Op::MOV => Some(own),
            Op::NOT => Some(!own),
            Op::INEG => Some(own.wrapping_neg()),
            Op::ITOF => Some(sake_raster::single::narrow(f64::from(own.cast_signed())).to_bits()),
            Op::UTOF => Some(sake_raster::single::narrow(f64::from(own)).to_bits()),
            Op::FTOI => Some(crate::numbers::truncate(f64::from(f32::from_bits(own))).cast_unsigned()),
            Op::FTOU => Some(match f32::from_bits(own) {
                own if own >= 4_294_967_296.0 => u32::MAX,
                own if own > 0.0 => crate::numbers::truncate_unsigned(f64::from(own)),
                _ => 0,
            }),
            Op::COUNTBITS => Some(own.count_ones()),
            Op::BFREV => Some(own.reverse_bits()),
            Op::FIRSTBIT_LO => Some(if own == 0 { u32::MAX } else { own.trailing_zeros() }),
            Op::FIRSTBIT_HI => Some(if own == 0 { u32::MAX } else { own.leading_zeros() }),
            _ => real(op, f32::from_bits(own)).map(|value| settled(value, &[f32::from_bits(own)])),
        },
        [own, other] => reals(op, f32::from_bits(own), f32::from_bits(other)).or_else(|| words(op, own, other)),
        [own, other, last] => match op {
            Op::MAD => reals(Op::MUL, f32::from_bits(own), f32::from_bits(other)).and_then(|part| reals(Op::ADD, f32::from_bits(part), f32::from_bits(last))),
            Op::IMAD => Some(own.wrapping_mul(other).wrapping_add(last)),
            Op::MOVC => Some(if own == 0 { last } else { other }),
            Op::MSAD => Some(differences(own, other, last)),
            _ => None,
        },
        _ => None,
    }
}

/// `own` の 0 でないバイトと `other` の同じ位置のバイトの差の和を、`last` に足す。
///
/// # 契約
/// - 後: 上の通り (32 ビットで丸める) @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32, u32, u32) -> u32)]
fn differences(own: u32, other: u32, last: u32) -> u32 {
    let mut sum = last;
    for by in [0, 8, 16, 24] {
        let (byte, against) = (own.wrapping_shr(by) & 0xff, other.wrapping_shr(by) & 0xff);
        if byte != 0 {
            sum = sum.wrapping_add(byte.abs_diff(against));
        }
    }
    sum
}

/// 2 の累乗なら、その指数。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 2 の累乗なら、その指数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(u32) -> Option<u32>)]
fn power(value: u32) -> Option<u32> {
    value.is_power_of_two().then(|| value.trailing_zeros())
}

/// 小数の `+ - * /`。
///
/// # 契約
/// - 後: 小数の `+ - * /` @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, Cell, Cell) -> Eased)]
fn arithmetic(op: Op, own: Cell, other: Cell) -> Eased {
    let (left, right) = (own.as_real(), other.as_real());
    let truth = |value: bool| Eased::Done(Cell::word(mask(value)));
    let both = own.negative && other.negative;
    match op {
        Op::MUL if left.is_some_and(f32::is_nan) => Eased::Done(own),
        Op::MUL if right.is_some_and(f32::is_nan) => Eased::Done(other),
        Op::LT | Op::NE if own == other => truth(false),
        Op::GE | Op::EQ if own == other => truth(true),
        Op::LT | Op::GE if own.absolute && !own.negative && right == Some(0.0) => truth(op == Op::GE),
        Op::LT | Op::GE if both => Eased::Turn(op, vec![other.negate(), own.negate()]),
        Op::MIN | Op::MAX if own == other => Eased::Done(own),
        Op::MAX if own.negate() == other && !own.absolute => Eased::Done(own.positive()),
        Op::MUL if both => Eased::Turn(op, vec![own.negate(), other.negate()]),
        Op::DIV if own == other => Eased::Done(Cell::real(1.0)),
        Op::DIV if left == Some(0.0) => Eased::Done(Cell::word(0)),
        Op::ADD if left == Some(0.0) => Eased::Done(other),
        Op::ADD if right == Some(0.0) => Eased::Done(own),
        Op::MUL if left == Some(0.0) || right == Some(0.0) => Eased::Done(Cell::word(0)),
        Op::MUL if left == Some(1.0) => Eased::Done(other),
        Op::MUL if right == Some(1.0) => Eased::Done(own),
        Op::MUL if left == Some(-1.0) => Eased::Done(other.negate()),
        Op::MUL if right == Some(-1.0) => Eased::Done(own.negate()),
        Op::MUL if left == Some(2.0) => Eased::Turn(Op::ADD, vec![other, other]),
        Op::MUL if right == Some(2.0) => Eased::Turn(Op::ADD, vec![own, own]),
        Op::DIV => match right.map(f32::recip).filter(|over| over.is_normal()) {
            Some(over) => Eased::Turn(Op::MUL, vec![own, Cell::real(over)]),
            None => Eased::Kept,
        },
        _ => Eased::Kept,
    }
}

/// 整数の演算。
///
/// # 契約
/// - 後: 整数の演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, Cell, Cell) -> Eased)]
fn whole(op: Op, own: Cell, other: Cell) -> Eased {
    let (left, right) = (own.as_word(), other.as_word());
    let done = |zero: Option<u32>, kept: Cell| if zero == Some(0) { Eased::Done(kept) } else { Eased::Kept };
    let truth = |value: bool| Eased::Done(Cell::word(mask(value)));
    match op {
        Op::ILT | Op::ULT | Op::INE if own == other => truth(false),
        Op::IGE | Op::UGE | Op::IEQ if own == other => truth(true),
        Op::ULT if right == Some(0) => truth(false),
        Op::UGE if right == Some(0) => truth(true),
        Op::XOR if own == other => Eased::Done(Cell::word(0)),
        Op::OR if own == other || right == Some(u32::MAX) => Eased::Done(other),
        Op::IADD if left == Some(0) && other.negative => Eased::Turn(Op::INEG, vec![other.minus()]),
        Op::IADD if right == Some(0) && own.negative => Eased::Turn(Op::INEG, vec![own.minus()]),
        Op::ISHL | Op::ISHR | Op::USHR if right.is_some_and(|by| by.trailing_zeros() >= 5) => Eased::Done(own),
        Op::IADD if own == other => Eased::Turn(Op::ISHL, vec![own, Cell::word(1)]),
        Op::IMUL if right == Some(u32::MAX) => Eased::Turn(Op::INEG, vec![own]),
        Op::IADD | Op::OR | Op::XOR if left == Some(0) && other.bare() => Eased::Done(other),
        Op::IADD | Op::OR | Op::XOR | Op::ISHL | Op::ISHR | Op::USHR => done(right, own),
        Op::IMUL | Op::AND if left == Some(0) || right == Some(0) => Eased::Done(Cell::word(0)),
        Op::AND if left == Some(u32::MAX) || own == other => Eased::Done(other),
        Op::AND if right == Some(u32::MAX) => Eased::Done(own),
        Op::IMUL if left == Some(1) => Eased::Done(other),
        Op::IMUL if right == Some(1) => Eased::Done(own),
        Op::IMUL => match (left.and_then(power), right.and_then(power)) {
            (_, Some(shift)) => Eased::Turn(Op::ISHL, vec![own, Cell::word(shift)]),
            (Some(shift), None) => Eased::Turn(Op::ISHL, vec![other, Cell::word(shift)]),
            (None, None) => Eased::Kept,
        },
        _ => Eased::Kept,
    }
}

/// 小数の答えのビットを変えずに軽くした形。
///
/// # 契約
/// - 後: 小数の答えのビットを変えずに軽くした形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, &[Cell]) -> Eased)]
fn same(op: Op, all: &[Cell]) -> Eased {
    let &[own, other] = all else { return Eased::Kept };
    let (left, right) = (own.as_real(), other.as_real());
    match op {
        Op::ADD if left == Some(0.0) => Eased::Done(other),
        Op::ADD if right == Some(0.0) => Eased::Done(own),
        Op::MUL if left == Some(1.0) => Eased::Done(other),
        Op::MUL | Op::DIV if right == Some(1.0) => Eased::Done(own),
        Op::MUL if own.negative && other.negative => Eased::Turn(op, vec![own.negate(), other.negate()]),
        _ => Eased::Kept,
    }
}

/// 引数 `all` の演算 `op` を軽くした形。`masked` は、最初の引数が 0 か全部 1 か。`exact` なら、小数の答えのビットを変えない形だけにする。
///
/// # 契約
/// - 後: 引数 `all` の演算 `op` を軽くした形。`masked` は、最初の引数が 0 か全部 1 か。`exact` なら、小数の答えのビットを変えない形だけにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Op, &[Cell], bool, bool) -> Eased)]
pub(super) fn ease(op: Op, all: &[Cell], masked: bool, exact: bool) -> Eased {
    let words: Option<Vec<u32>> = all.iter().map(|cell| cell.as_word()).collect();
    if let Some(value) = words.and_then(|words| known(op, &words)) {
        return Eased::Done(Cell::word(value));
    }
    if exact {
        return same(op, all);
    }
    match *all {
        [own] if op == Op::LOG && own.negative && own.absolute => Eased::Done(Cell::real(f32::NEG_INFINITY)),
        [own, other] => match arithmetic(op, own, other) {
            Eased::Kept => whole(op, own, other),
            eased @ (Eased::Done(_) | Eased::Turn(..)) => eased,
        },
        [test, then, other] if op == Op::MOVC => chosen(test, then, other, masked),
        [own, other, last] if op == Op::MAD => {
            if last.as_real() == Some(0.0) {
                return Eased::Turn(Op::MUL, vec![own, other]);
            }
            match arithmetic(Op::MUL, own, other) {
                Eased::Done(part) => Eased::Turn(Op::ADD, vec![part, last]),
                Eased::Turn(..) | Eased::Kept => Eased::Kept,
            }
        }
        _ => Eased::Kept,
    }
}

/// 書かれた小数の割り算の余り。
///
/// # 契約
/// - 拒む: 書かれた小数でない成分があれば `None`
/// - 後: 書かれた小数の割り算の余り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell], &[Cell]) -> Option<Vec<Cell>>)]
pub(super) fn rest(left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        (0..left.len().max(right.len()))
        .map(|lane| {
            let (own, by) = (Cell::spread(left, lane).as_real()?, Cell::spread(right, lane).as_real()?);
            Some(Cell::word(settled(sake_raster::single::narrow(f64::from(own) % f64::from(by)), &[own, by])))
        })
        .collect()
}

/// `movc` の、選ぶ値 `test` と二つの答えの成分から分かる形。`masked` は、`test` が 0 か全部のビットの立った値。
///
/// # 契約
/// - 後: 選ぶ値が決まっているか、二つが同じなら、その答え。二つが 0 と全部のビットなら、ビットの演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Cell, Cell, Cell, bool) -> Eased)]
fn chosen(test: Cell, then: Cell, other: Cell, masked: bool) -> Eased {
    if let Some(value) = test.as_word() {
        return Eased::Done(if value == 0 { other } else { then });
    }
    if then == other {
        return Eased::Done(then);
    }
    let (first, second) = (then.as_word(), other.as_word());
    if !masked {
        Eased::Kept
    } else if first == Some(u32::MAX) && second == Some(0) {
        Eased::Done(test)
    } else if first == Some(0) && second == Some(u32::MAX) {
        Eased::Turn(Op::NOT, vec![test])
    } else if second == Some(0) && then.bare() {
        Eased::Turn(Op::AND, vec![test, then])
    } else {
        Eased::Kept
    }
}
