//! 定数で割る DIV・IDIV を、掛け算とシフトに置き換える。
//!
//! 被除数が一語に収まる割り算 (符号なしは上位が 0、符号つきは上位が下位の符号の続き) を定数で割るとき、
//! 商は「掛ける数」との積の上位の一語をシフトした値に等しい (Granlund と Montgomery の方法。符号つきは
//! Hacker's Delight 10 章の方法)。余りは `被除数 - 商 × 除数`。どちらの形も #DE にならないので、溢れの判定は
//! 0 になる。符号つきで -1 で割るときは 一語の最小の値 / -1 が #DE になるので置き換えない。

use crate::ir::{Bin, Lanes, Node, Value, Wide};

use crate::isa::{Entry, Word};

use super::{Table, top};

/// 符号なしの一語の値を定数で割る「掛ける数」: 商は `(上位の積(n, multiplier) >> shift)`、`add` なら
/// `t = 上位の積(n, multiplier)` として `(t + ((n - t) >> 1)) >> shift`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnsignedMagic<W = u32> {
    /// 掛ける数。
    pub multiplier: W,
    /// 積の上位の一語を右へずらす量。
    pub shift: u32,
    /// 掛ける数が 一語より 1 ビット多く要るので、足し戻す形で計算するか。
    pub add: bool,
}

/// 符号なしで `divisor` (2 の冪でない 3 以上の値) で割る掛ける数。
///
/// # 契約
/// - 拒む: `divisor` が 2 の冪か 3 より小さければ `None`
/// - 後: 全ての一語の `n` で、[`UnsignedMagic`] の式が `n / divisor` になる掛ける数 (一語に収まれば足し戻さない形) @test(constant_divisions_become_multiplications)
#[must_use]
///
/// 篩型で絞らない: 除数はどの値でも (2 の冪か小さい値は拒み、他は掛ける数を作る)
#[flux_rs::spec(fn(W) -> Option<UnsignedMagic<W>>)]
pub fn unsigned_magic<W: Word>(divisor: W) -> Option<UnsignedMagic<W>> {
    let d: u128 = divisor.into();
    if d < 3 || d.is_power_of_two() {
        return None;
    }
    // 2^(l-1) < divisor < 2^l。l は一語のビットの数 W 以下なので、下の冪はどれも 128 ビットに収まる。
    let l = W::BITS.checked_sub(divisor.leading_zeros())?;
    for shift in 0..l {
        // m = ceil(2^(W+shift) / d) が一語に収まり、m d - 2^(W+shift) <= 2^shift なら、全ての一語の n で
        // floor(m n / 2^(W+shift)) = floor(n / d)。
        let power = 1u128.checked_shl(shift.checked_add(W::BITS)?)?;
        let m = power.div_ceil(d);
        let error = m.checked_mul(d)?.checked_sub(power)?;
        let multiplier = W::truncate(m);
        if multiplier.into() == m && error <= 1u128.checked_shl(shift)? {
            return Some(UnsignedMagic { multiplier, shift, add: false });
        }
    }
    // m = floor(2^W (2^l - d) / d) + 1 (2^W を引いた W + 1 ビットの掛ける数)。
    let power = 1u128.checked_shl(l)?;
    let m = power.checked_sub(d)?.checked_shl(W::BITS)?.checked_div(d)?.checked_add(1)?;
    Some(UnsignedMagic { multiplier: W::truncate(m), shift: l.checked_sub(1)?, add: true })
}

/// 符号つきで `divisor` (絶対値が 2 の冪でなく 3 以上) で割る掛ける数 `(multiplier, shift)`: `t = 符号つきの上位の積(n,
/// multiplier)` に、除数が正で掛ける数が負なら `n` を足し、除数が負で掛ける数が正なら `n` を引き、`shift` だけ
/// 算術シフトして、負なら 1 を足すと `n / divisor` (0 の方向へ丸める)。
///
/// # 契約
/// - 拒む: `divisor` の絶対値が 2 の冪か 3 より小さければ `None`
/// - 後: 全ての一語の符号つきの `n` で、上の式が `n / divisor` になる掛ける数とずらす量 (Hacker's Delight 10-1) @test(constant_divisions_become_multiplications)
#[must_use]
///
/// 篩型で絞らない: 除数はどの値でも (絶対値が 2 の冪か小さい値は拒み、他は掛ける数を作る)
#[flux_rs::spec(fn(W) -> Option<(W, u32)>)]
pub fn signed_magic<W: Word>(divisor: W) -> Option<(W, u32)> {
    let ad = divisor.signed().unsigned_abs();
    if ad < 3 || ad.is_power_of_two() {
        return None;
    }
    let negative = divisor.signed() < 0;
    // 2^(W-1)。
    let half = 1u128.checked_shl(W::BITS.checked_sub(1)?)?;
    let t = half.checked_add(u128::from(negative))?;
    let anc = t.checked_sub(1)?.checked_sub(t.checked_rem(ad)?)?;
    let mut p = W::BITS.checked_sub(1)?;
    let (mut q1, mut r1) = (half.checked_div(anc)?, half.checked_rem(anc)?);
    let (mut q2, mut r2) = (half.checked_div(ad)?, half.checked_rem(ad)?);
    // 2^p を anc と ad で割った商と余りを、p を増やしながら倍にしていく。商は 2^W を越えないので 128 ビットに収まる。
    let double = |q: &mut u128, r: &mut u128, by: u128| {
        *q = q.wrapping_mul(2);
        *r = r.wrapping_mul(2);
        if *r >= by {
            *q = q.wrapping_add(1);
            *r = r.wrapping_sub(by);
        }
    };
    loop {
        p = p.checked_add(1)?;
        double(&mut q1, &mut r1, anc);
        double(&mut q2, &mut r2, ad);
        let delta = ad.checked_sub(r2)?;
        if !(q1 < delta || (q1 == delta && r1 == 0)) {
            break;
        }
    }
    let magic = q2.wrapping_add(1);
    Some((W::truncate(if negative { magic.wrapping_neg() } else { magic }), p.checked_sub(W::BITS)?))
}

impl<W: Word, I: Entry, V: Lanes> Table<W, I, V> {
    /// 被除数が一語に収まる割り算 (`signed` なら `hi` が `lo` の符号だけを残す算術シフト、そうでなければ `hi` が 0) か。
    ///
    /// # 契約
    /// - 後: 符号なしなら `hi` が定数 0、符号つきなら `hi` が `lo` を一語のビットの数 - 1 だけ算術シフトした値
    fn narrow(&self, signed: bool, hi: Value, lo: Value) -> bool {
        if !signed {
            return self.constant(hi) == Some(W::from(0));
        }
        match self.node(hi) {
            Some(Node::Bin(Bin::Sar, x, k)) => x == lo && self.constant(k).is_some_and(top),
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_)) | None => false,
        }
    }

    /// 定数で割る、被除数が一語に収まる割り算を、掛け算とシフトに置き換えた値。
    ///
    /// # 契約
    /// - 拒む: 除数が定数でないか、0 か、符号つきで -1 か、被除数が一語に収まる形 ([`Table::narrow`]) でなければ `None`
    /// - 後: `hi:lo` を `divisor` で割る演算 `op` と同じ値: 商は 2 の冪ならシフト、他は掛ける数との上位の積とシフト、余りは `lo - 商 × 除数`、溢れの判定は 0 @test(constant_divisions_become_multiplications)
    /// - 変える: self.full, self.nodes, self.seen
    pub(super) fn divide_by_constant(&mut self, op: Wide, hi: Value, lo: Value, divisor: Value) -> Option<Value> {
        let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
        let d = self.constant(divisor)?;
        if d == W::from(0) || (signed && d == W::MAX) || !self.narrow(signed, hi, lo) {
            return None;
        }
        let quotient = match op {
            Wide::OverU | Wide::OverS => return Some(self.constant_value(0)),
            Wide::DivU | Wide::RemU => self.unsigned_quotient(lo, d)?,
            Wide::DivS | Wide::RemS => self.signed_quotient(lo, d)?,
        };
        match op {
            Wide::DivU | Wide::DivS => Some(quotient),
            Wide::RemU | Wide::RemS | Wide::OverU | Wide::OverS => {
                let k = self.add(Node::Const(d));
                let product = self.bin(Bin::Mul, quotient, k);
                Some(self.bin(Bin::Sub, lo, product))
            }
        }
    }

    /// 符号なしの `n / d` (d は 0 でない定数)。
    ///
    /// # 契約
    /// - 前: `d` は 0 でない @caller
    /// - 拒む: 掛ける数が作れなければ `None` ([`unsigned_magic`] は 2 の冪でない 3 以上の値で必ず作る)
    /// - 後: `n / d` と同じ値: 2 の冪なら右シフト、他は掛ける数との上位の積とシフト @test(constant_divisions_become_multiplications)
    /// - 変える: self.full, self.nodes, self.seen
    ///
    /// 篩型で絞らない: 除数が 0 でない約束は呼ぶ側の文書 (0 なら割り算の節が残るだけで誤りではない)
    #[flux_rs::spec(fn(&mut Self, Value, W) -> Option<Value>)]
    fn unsigned_quotient(&mut self, n: Value, d: W) -> Option<Value> {
        if d.into().is_power_of_two() {
            let shift = self.constant_value(d.trailing_zeros());
            return Some(self.bin(Bin::Shr, n, shift));
        }
        let magic = unsigned_magic(d)?;
        let multiplier = self.add(Node::Const(magic.multiplier));
        let shift = self.constant_value(magic.shift);
        let t = self.bin(Bin::MulHighU, n, multiplier);
        if !magic.add {
            return Some(self.bin(Bin::Shr, t, shift));
        }
        let one = self.constant_value(1);
        let rest = self.bin(Bin::Sub, n, t);
        let half = self.bin(Bin::Shr, rest, one);
        let sum = self.bin(Bin::Add, t, half);
        Some(self.bin(Bin::Shr, sum, shift))
    }

    /// 符号つきの `n / d` (0 の方向へ丸める。d は 0 でも -1 でもない定数)。
    ///
    /// # 契約
    /// - 前: `d` は 0 でも -1 でもない @caller
    /// - 拒む: 掛ける数が作れなければ `None` ([`signed_magic`] は絶対値が 2 の冪でない 3 以上の値で必ず作る)
    /// - 後: `n / d` (0 の方向へ丸める) と同じ値: 絶対値が 2 の冪なら負の数を偏らせてから算術シフトし、他は掛ける数との符号つきの上位の積・補正・算術シフト・負なら 1 を足す。除数が負で絶対値が 2 の冪なら符号を反す @test(constant_divisions_become_multiplications)
    /// - 変える: self.full, self.nodes, self.seen
    ///
    /// 篩型で絞らない: 除数が 0 でも -1 でもない約束は呼ぶ側の文書 (0 や -1 なら割り算の節が残るだけで誤りではない)
    #[flux_rs::spec(fn(&mut Self, Value, W) -> Option<Value>)]
    fn signed_quotient(&mut self, n: Value, d: W) -> Option<Value> {
        let (ad, negative) = (d.signed().unsigned_abs(), d.signed() < 0);
        let sign_shift = W::BITS.checked_sub(1)?;
        if ad.is_power_of_two() {
            let k = ad.trailing_zeros();
            let quotient = if k == 0 {
                n
            } else {
                let sign_shift = self.constant_value(sign_shift);
                let sign = self.bin(Bin::Sar, n, sign_shift);
                let bias_shift = self.constant_value(W::BITS.checked_sub(k)?);
                let bias = self.bin(Bin::Shr, sign, bias_shift);
                let biased = self.bin(Bin::Add, n, bias);
                let shift = self.constant_value(k);
                self.bin(Bin::Sar, biased, shift)
            };
            if !negative {
                return Some(quotient);
            }
            let zero = self.constant_value(0);
            return Some(self.bin(Bin::Sub, zero, quotient));
        }
        let (magic, shift) = signed_magic(d)?;
        let multiplier = self.add(Node::Const(magic));
        let mut t = self.bin(Bin::MulHigh, n, multiplier);
        let negative_magic = magic.signed() < 0;
        if !negative && negative_magic {
            t = self.bin(Bin::Add, t, n);
        }
        if negative && !negative_magic {
            t = self.bin(Bin::Sub, t, n);
        }
        let shift = self.constant_value(shift);
        let shifted = self.bin(Bin::Sar, t, shift);
        let sign_shift = self.constant_value(sign_shift);
        let sign = self.bin(Bin::Shr, shifted, sign_shift);
        Some(self.bin(Bin::Add, shifted, sign))
    }
}
