//! シェーダーを、隣り合う画素か頂点の [`LANES`] 個ずつ、同じ命令で進める。
//!
//! 画素の並びは横に [`ACROSS`] 個、縦に 2 個で、2×2 の組ごとに座標の差が求まる。

use sake_num::{Absent, OrAbsent as _, host_len};

use super::compute::Bank;
use super::math;
use super::program::{Binary, Recipe, Lod, Moved, PARTS, Place, Read, Sample, Step, Unary, Value, Write, Source};

/// 一度に進める数。
pub(super) const LANES: usize = 16;
/// 画素の並びの、一行の数。
pub(super) const ACROSS: usize = 8;
/// 一つの繰り返しの回数の上限 (Windows は長く終わらないシェーダーの装置を失う)。
pub(super) const MOST_ROUNDS: usize = 1 << 20;

/// 一つの要素の、全ての並びの値。
pub(super) type Lane = [u32; LANES];
/// 一つのレジスタの、全ての並びの値。
pub(super) type Register = [Lane; PARTS];

/// 全てのビットが 1 の並び (真)。
pub(super) const ALL: Lane = [u32::MAX; LANES];
/// 0 の並び。
pub(super) const NONE: Lane = [0; LANES];

/// 標本を取る先。
pub(super) trait Sampling {
    /// 資源 `view` を取り方 `sampler` で、座標 `at` で標本する。
    ///
    /// # 契約
    /// - 後: 並べ替える前の、四つの要素
    fn sample(&self, view: usize, sampler: usize, at: &Register, level: Level<'_>) -> Register;
}

/// 標本する段。
#[derive(Clone, Copy, Debug)]
pub(super) enum Level<'a> {
    /// 隣との座標の差から。
    Slopes,
    /// 渡した段。
    Given(&'a Lane),
}

/// 一つの要素ずつ `act` で求めた並び。
///
/// # 契約
/// - 後: どの番号も `act` の答え
fn each<F: Fn(u32) -> u32>(a: &Lane, act: F) -> Lane {
    let mut made = *a;
    for made in &mut made {
        *made = act(*made);
    }
    made
}

/// 二つの並びから一つずつ `act` で求めた並び。
///
/// # 契約
/// - 後: どの番号も `act` の答え
fn pair<F: Fn(u32, u32) -> u32>(a: &Lane, b: &Lane, act: F) -> Lane {
    let mut made = *a;
    for (made, b) in made.iter_mut().zip(b) {
        *made = act(*made, *b);
    }
    made
}

/// 単精度の二つの並びから一つずつ `act` で求めた並び。
///
/// # 契約
/// - 後: どの番号も `act` の答えの語。小さすぎる値は前も後も 0
fn floats<F: Fn(f32, f32) -> f32>(a: &Lane, b: &Lane, act: F) -> Lane {
    pair(a, b, |a, b| math::flushed(act(math::real(a), math::real(b))))
}

/// 単精度の二つの並びを比べた真偽の並び。
///
/// # 契約
/// - 後: 真の番号は全てのビットが 1、偽は 0
fn compared<F: Fn(f32, f32) -> bool>(a: &Lane, b: &Lane, act: F) -> Lane {
    pair(a, b, |a, b| truth(act(math::real(a), math::real(b))))
}

/// 真偽の語。
///
/// # 契約
/// - 後: 真は全てのビットが 1、偽は 0
const fn truth(value: bool) -> u32 {
    if value { u32::MAX } else { 0 }
}

/// `mask` のビットが 1 の所を `new`、他を `old` にした並び。
///
/// # 契約
/// - 後: ビットごとの選び
fn select(mask: &Lane, new: &Lane, old: &Lane) -> Lane {
    let mut made = *old;
    for ((made, new), mask) in made.iter_mut().zip(new).zip(mask) {
        *made = (*new & mask) | (*made & !mask);
    }
    made
}

/// 引数一つの命令 `op` の答え。
///
/// # 契約
/// - 後: 並びの一つずつの答え @test(sake::guests d3d11draw::the_default_host_matches_windows)
fn unary(op: Unary, a: &Lane) -> Lane {
    let of = |act: fn(f32) -> f32| each(a, |a| math::flushed(act(math::real(a))));
    match op {
        Unary::Move => *a,
        Unary::Exp => of(math::exp2),
        Unary::Fraction => of(|a| a - a.floor()),
        Unary::ToInt => each(a, |a| math::int(f32::from_bits(a)).cast_unsigned()),
        Unary::ToUint => each(a, |a| math::uint(f32::from_bits(a))),
        Unary::FromInt => each(a, |a| math::from_int(a.cast_signed()).to_bits()),
        Unary::FromUint => each(a, |a| math::from_uint(a).to_bits()),
        Unary::Log => of(math::log2),
        Unary::Nearest => of(f32::round_ties_even),
        Unary::Floor => of(f32::floor),
        Unary::Ceil => of(f32::ceil),
        Unary::Trunc => of(f32::trunc),
        Unary::InverseRoot => of(|a| 1.0 / a.sqrt()),
        Unary::Root => of(f32::sqrt),
        Unary::Not => each(a, |a| !a),
        Unary::Negate => each(a, u32::wrapping_neg),
    }
}

/// 引数二つの命令 `op` の答え。
///
/// # 契約
/// - 後: 並びの一つずつの答え @test(sake::guests d3d11draw::the_default_host_matches_windows)
fn binary(op: Binary, a: &Lane, b: &Lane) -> Lane {
    let signed = |act: fn(i32, i32) -> bool| pair(a, b, |a, b| truth(act(a.cast_signed(), b.cast_signed())));
    match op {
        Binary::Add => floats(a, b, |a, b| a + b),
        Binary::Mul => floats(a, b, |a, b| a * b),
        Binary::Div => floats(a, b, |a, b| a / b),
        Binary::Min => floats(a, b, f32::min),
        Binary::Max => floats(a, b, f32::max),
        Binary::Equal => compared(a, b, |a, b| a == b),
        Binary::Unequal => compared(a, b, |a, b| a != b),
        Binary::Less => compared(a, b, |a, b| a < b),
        Binary::AtLeast => compared(a, b, |a, b| a >= b),
        Binary::And => pair(a, b, |a, b| a & b),
        Binary::Or => pair(a, b, |a, b| a | b),
        Binary::Xor => pair(a, b, |a, b| a ^ b),
        Binary::AddInt => pair(a, b, u32::wrapping_add),
        Binary::SubtractInt => pair(a, b, u32::wrapping_sub),
        Binary::EqualInt => pair(a, b, |a, b| truth(a == b)),
        Binary::UnequalInt => pair(a, b, |a, b| truth(a != b)),
        Binary::LessInt => signed(|a, b| a < b),
        Binary::AtLeastInt => signed(|a, b| a >= b),
        Binary::MinInt => pair(a, b, |a, b| a.cast_signed().min(b.cast_signed()).cast_unsigned()),
        Binary::MaxInt => pair(a, b, |a, b| a.cast_signed().max(b.cast_signed()).cast_unsigned()),
        Binary::LessUint => pair(a, b, |a, b| truth(a < b)),
        Binary::MinUint => pair(a, b, u32::min),
        Binary::MaxUint => pair(a, b, u32::max),
        Binary::AtLeastUint => pair(a, b, |a, b| truth(a >= b)),
        Binary::Left => pair(a, b, u32::wrapping_shl),
        Binary::Right => pair(a, b, |a, b| a.cast_signed().wrapping_shr(b).cast_unsigned()),
        Binary::RightUint => pair(a, b, u32::wrapping_shr),
    }
}

/// 引数二つの命令の引数の値。整数の命令の符号の印は 2 の補数なので、`integer` で読む。
///
/// # 契約
/// - 後: 整数の命令なら `integer`、他は `plain` で読んだ二つ @test(a_shader_runs_every_lane)
#[inline]
pub(super) fn operands<T, P: Fn(&Read) -> T, I: Fn(&Read) -> T>(op: Binary, [a, b]: [&Read; 2], plain: P, integer: I) -> [T; 2] {
    // 配列の map は wasm で展開されず、命令を回す所が値を写し続けるので、二つを書き下す。
    if op.integral() { [integer(a), integer(b)] } else { [plain(a), plain(b)] }
}

/// 符号の無い整数の積の上の 32 ビット。
///
/// # 契約
/// - 後: 64 ビットの積の上の半分 @test(integer_halves_match_wide_arithmetic)
pub(super) fn unsigned_high(a: u32, b: u32) -> u32 {
    let [_, _, _, _, p, q, r, s] = u64::from(a).wrapping_mul(u64::from(b)).to_le_bytes();
    u32::from_le_bytes([p, q, r, s])
}

/// 符号のある整数の積の上の 32 ビット。
///
/// # 契約
/// - 後: 符号を保って広げた積の上の半分 @test(integer_halves_match_wide_arithmetic)
pub(super) fn signed_high(a: u32, b: u32) -> u32 {
    let [_, _, _, _, p, q, r, s] = i64::from(a.cast_signed()).wrapping_mul(i64::from(b.cast_signed())).to_le_bytes();
    u32::from_le_bytes([p, q, r, s])
}

/// 初めの `width` 個の要素の内積。足す順は前の要素から。WGSL への書き直しも同じ順にする。
///
/// # 契約
/// - 後: `factors` の要素の積を `act` で順に足したもの @test(a_shader_runs_every_lane)
pub(super) fn inner<T, F: Fn(usize) -> (T, T), G: Fn(Binary, &T, &T) -> T>(width: usize, factors: F, act: G) -> T {
    let product = |part| {
        let (a, b) = factors(part);
        act(Binary::Mul, &a, &b)
    };
    let mut sum = product(0);
    for part in 1..width {
        sum = act(Binary::Add, &sum, &product(part));
    }
    sum
}

/// 番号 `at` に、足し分 `more` を 32 ビットで足した番号。
///
/// # 契約
/// - 後: ホストの番地の幅に依らず同じ番号 @test(a_moved_index_wraps_at_32_bits)
pub(super) fn moved_to(at: usize, more: u32) -> usize {
    host_len(word(at).wrapping_add(more))
}

/// 番号の下位の 32 ビット。
///
/// # 契約
/// - 後: ホストの番地の幅に依らず同じ値 @test(a_moved_index_wraps_at_32_bits)
pub(super) fn word(at: usize) -> u32 {
    let [b0, b1, b2, b3, ..] = sake_num::len64(at).to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// 開いた条件か繰り返しの、終わったら戻す並び。
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// 条件: 入る前に続いていた並びと、替わりに続ける並び。
    If(Lane, Lane),
    /// 繰り返し: 入る前に続いていた並びと、回った数。
    Loop(Lane, usize),
}

/// 一つのシェーダーの、レジスタの全て。
#[derive(Debug)]
pub(super) struct Machine<'a> {
    /// シェーダー。
    code: &'a Recipe,
    /// 定数のバッファの口ごとの、四つの要素の並び。
    constants: &'a [Vec<[u32; PARTS]>],
    /// 一時のレジスタ。
    temps: Vec<Register>,
    /// 番号で引く並び。
    arrays: Vec<Vec<Register>>,
    /// 入力。
    pub(super) inputs: Vec<Register>,
    /// 出力。
    pub(super) outputs: Vec<Register>,
    /// 書いた深さ。
    pub(super) depth: Lane,
    /// 捨てていない並び。
    pub(super) kept: Lane,
    /// 動かす並び。
    pub(super) active: Lane,
    /// 計算の段の読み書きするバッファ。
    pub(super) bank: Bank,
}

impl<'a> Machine<'a> {
    /// シェーダー `code` を定数 `constants` で進める所。
    ///
    /// # 契約
    /// - 後: レジスタは全て 0 @test(a_shader_runs_every_lane)
    pub(super) fn new(code: &'a Recipe, constants: &'a [Vec<[u32; PARTS]>]) -> Self {
        let zero = [NONE; PARTS];
        Machine {
            code, constants, temps: vec![zero; code.temps], arrays: code.arrays.iter().map(|len| vec![zero; *len]).collect(),
            inputs: vec![zero; code.inputs], outputs: vec![zero; code.outputs], depth: NONE, kept: ALL, active: ALL, bank: Bank::default(),
        }
    }

    /// 置き場所 `place` の、番号に `more` を足した所の要素 `part`。足し算は 32 ビットで折り返す (負の足し分は前の番号を指す)。
    ///
    /// # 契約
    /// - 後: 並びの外は 0 @test(a_shader_runs_every_lane)
    fn stored(&self, place: Place, more: u32, part: usize) -> Lane {
        let from = |file: &[Register], at: usize| file.get(moved_to(at, more)).and_then(|register| register.get(part)).copied().absent(Absent::PastEnd, NONE);
        let word = |file: &[[u32; PARTS]], at: usize| [file.get(moved_to(at, more)).and_then(|register| register.get(part)).copied().absent(Absent::PastEnd, 0); LANES];
        match place {
            Place::Temp(at) => from(&self.temps, at),
            Place::Input(at) => from(&self.inputs, at),
            Place::Output(at) => from(&self.outputs, at),
            Place::Array(array, at) => self.arrays.get(array).map(|file| from(file, at)).absent(Absent::PastEnd, NONE),
            Place::Constant(slot, at) => self.constants.get(slot).map(|file| word(file, at)).absent(Absent::PastEnd, NONE),
            Place::Table(at) => word(&self.code.table, at),
            Place::Depth => self.depth,
        }
    }

    /// 番号に足す値の並び。
    ///
    /// # 契約
    /// - 後: レジスタの要素の値 @test(a_shader_runs_every_lane)
    fn shift(&self, moved: Moved) -> Lane {
        self.stored(Place::Temp(moved.temp), 0, moved.part)
    }

    /// 読む引数 `read` の要素 `part`。
    ///
    /// # 契約
    /// - 後: 並べ替え・番号のずれ・絶対値・符号の順に求めた値 @test(a_shader_runs_every_lane)
    fn read(&self, read: &Read, part: usize) -> Lane {
        let value = match &read.value {
            Value::Literal(parts) => [parts.get(part).copied().absent(Absent::PastEnd, 0); LANES],
            Value::Register { place, moved, parts } => {
                let part = parts.get(part).copied().absent(Absent::PastEnd, 0);
                match moved.map(|moved| self.shift(moved)) {
                    None => self.stored(*place, 0, part),
                    Some(shift) => {
                        let mut made = NONE;
                        let mut last = None;
                        for (at, (made, more)) in made.iter_mut().zip(&shift).enumerate() {
                            // 隣の並びは同じ番号のことが多いので、同じ所は一度だけ引く。
                            let found = match last {
                                Some((known, found)) if known == *more => found,
                                _ => self.stored(*place, *more, part),
                            };
                            last = Some((*more, found));
                            *made = found.get(at).copied().absent(Absent::PastEnd, 0);
                        }
                        made
                    }
                }
            }
        };
        // 印の無い値は、正規の数より小さくてもそのまま写る。
        match (read.absolute, read.negative) {
            (false, false) => value,
            (false, true) => each(&value, |word| math::real(word).to_bits() ^ 0x8000_0000),
            (true, false) => each(&value, |word| math::real(word).to_bits() & 0x7FFF_FFFF),
            (true, true) => each(&value, |word| math::real(word).to_bits() | 0x8000_0000),
        }
    }

    /// 読む引数 `read` の四つの要素。
    ///
    /// # 契約
    /// - 後: 要素ごとの [`Machine::read`]
    fn register(&self, read: &Read) -> Register {
        [self.read(read, 0), self.read(read, 1), self.read(read, 2), self.read(read, 3)]
    }

    /// 書く引数 `to` へ、続いている並び `live` だけ `value` を書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素の、続いている並びだけが変わる。並びの外は書かない @test(a_shader_runs_every_lane)
    fn write(&mut self, to: &Write, value: &Register, live: &Lane) {
        let Some(place) = to.place else { return };
        let shift = to.moved.map(|moved| self.shift(moved));
        for (part, (value, wanted)) in value.iter().zip(to.mask).enumerate() {
            if !wanted {
                continue;
            }
            let value = if to.saturate { each(value, |word| math::unit(math::real(word)).to_bits()) } else { *value };
            let put = |machine: &mut Self, more: u32, live: &Lane| {
                let register = match place {
                    Place::Temp(at) => machine.temps.get_mut(moved_to(at, more)),
                    Place::Output(at) => machine.outputs.get_mut(moved_to(at, more)),
                    Place::Array(array, at) => machine.arrays.get_mut(array).and_then(|file| file.get_mut(moved_to(at, more))),
                    Place::Depth => {
                        machine.depth = select(live, &value, &machine.depth);
                        None
                    }
                    Place::Input(_) | Place::Constant(..) | Place::Table(_) => None,
                };
                if let Some(old) = register.and_then(|register| register.get_mut(part)) {
                    *old = if *live == ALL { value } else { select(live, &value, old) };
                }
            };
            match shift {
                None => put(self, 0, live),
                Some(shift) => {
                    for (at, (more, live)) in shift.iter().zip(live).enumerate() {
                        let mut one = NONE;
                        if let Some(one) = one.get_mut(at) {
                            *one = *live;
                        }
                        put(self, *more, &one);
                    }
                }
            }
        }
    }

    /// 要素ごとに `act` で求めた値を `to` へ書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素の値を全て求めてから書く (書く先を読む命令も、前の値を読む) @test(a_shader_runs_every_lane)
    fn parts<F: Fn(&Self, usize) -> Lane>(&mut self, to: &Write, live: &Lane, act: F) {
        let mut made = [NONE; PARTS];
        for (part, (made, wanted)) in made.iter_mut().zip(to.mask).enumerate() {
            if wanted {
                *made = act(self, part);
            }
        }
        self.write(to, &made, live);
    }

    /// 並びごとの、構造の番号 `index` と中の位置 `offset` の指すバイトの位置。
    ///
    /// # 契約
    /// - 後: 番号と構造のバイト数の積に位置を足した値 (32 ビットに収まらなければ範囲の外) @test(a_compute_shader_is_read)
    fn addresses(&self, source: &Source, index: &Read, offset: &Read) -> Lane {
        pair(&self.integer(index, 0), &self.integer(offset, 0), |index, offset| index.saturating_mul(source.stride).saturating_add(offset))
    }

    /// 並びごとの、番地から続く 4 語。
    ///
    /// # 契約
    /// - 後: 範囲の外と結び付いていない口は 0 @test(a_compute_shader_is_read)
    fn load(&self, source: &Source, index: &Read, offset: &Read) -> Register {
        let base = self.addresses(source, index, offset);
        core::array::from_fn(|word| {
            let past = sake_num::len32(word).absent(Absent::PastEnd, u32::MAX).saturating_mul(4);
            base.map(|at| self.bank.load(source, at.saturating_add(past)))
        })
    }

    /// 並びごとの、型のあるバッファの要素 (x は値、w は 1)。
    ///
    /// # 契約
    /// - 後: 範囲の外と結び付いていない口は全ての要素が 0 @test(a_compute_shader_is_read)
    fn fetch(&self, source: &Source, element: &Read) -> Register {
        let at = self.integer(element, 0).map(|element| element.saturating_mul(4));
        let value = at.map(|at| self.bank.load(source, at));
        let one = at.map(|at| u32::from(self.bank.holds(source, at)));
        [value, NONE, NONE, one]
    }

    /// 生きた並びごとに、番地へ値の初めの `count` 語を書く。
    ///
    /// # 契約
    /// - 後: 範囲の中の語だけを書く @test(a_compute_shader_is_read)
    fn poke(&mut self, source: &Source, count: usize, (index, offset): (&Read, &Read), value: &Read, live: &Lane) {
        let base = self.addresses(source, index, offset);
        let words: [Lane; PARTS] = core::array::from_fn(|part| self.integer(value, part));
        for (lane, (live, base)) in live.iter().zip(base).enumerate() {
            if *live == 0 {
                continue;
            }
            for (word, values) in words.iter().take(count).enumerate() {
                let past = sake_num::len32(word).absent(Absent::PastEnd, u32::MAX).saturating_mul(4);
                if let Some(value) = values.get(lane) {
                    self.bank.store(source.slot, base.saturating_add(past), *value);
                }
            }
        }
    }

    /// 読んだ 4 語 `words` を `parts` の順に並べ替えて書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素だけを書く @test(a_compute_shader_is_read)
    fn pick(&mut self, to: &Write, words: &Register, parts: &[usize; PARTS], live: &Lane) {
        self.parts(to, live, |_, part| parts.get(part).and_then(|at| words.get(*at)).copied().absent(Absent::PastEnd, NONE));
    }

    /// 生きた並びの順に、口の数えを足すか引いて書く。
    ///
    /// # 契約
    /// - 後: 足すときは前の値、引くときは後の値 @test(a_compute_shader_is_read)
    fn count(&mut self, to: &Write, slot: u32, taking: bool, live: &Lane) {
        let mut values = [0; LANES];
        for (value, live) in values.iter_mut().zip(live) {
            if *live != 0 {
                *value = self.bank.count(slot, taking);
            }
        }
        self.parts(to, live, |_, _| values);
    }

    /// 整数として読む引数 `read` の要素 `part`。符号の印は 2 の補数。
    ///
    /// # 契約
    /// - 後: 整数の並び @test(a_shader_runs_every_lane)
    fn integer(&self, read: &Read, part: usize) -> Lane {
        let value = self.read(&Read { negative: false, ..*read }, part);
        if read.negative { unary(Unary::Negate, &value) } else { value }
    }

    /// 二つの書く先の命令。両方の値を求めてから書く。
    ///
    /// # 契約
    /// - 後: `act` の二つの値を、二つの書く先の覆いの要素に書いた @test(a_shader_runs_every_lane)
    fn both<F: Fn(&Self, usize) -> [Lane; 2]>(&mut self, to: [&Write; 2], live: &Lane, act: F) {
        let mut made = [[NONE; PARTS]; 2];
        let [first, second] = &mut made;
        for (part, (first, second)) in first.iter_mut().zip(second).enumerate() {
            [*first, *second] = act(self, part);
        }
        for (to, made) in to.into_iter().zip(&made) {
            self.write(to, made, live);
        }
    }

    /// 条件 `test` の、真偽が `wanted` の並び。
    ///
    /// # 契約
    /// - 後: 0 でないことが `wanted` に等しい並びは全てのビットが 1 @test(a_shader_runs_every_lane)
    fn passes(&self, wanted: bool, test: &Read) -> Lane {
        each(&self.read(test, 0), |word| truth((word != 0) == wanted))
    }

    /// 標本の命令 `sample`。
    ///
    /// # 契約
    /// - 後: 並べ替えた標本を書いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
    fn sample<S: Sampling>(&mut self, sample: &Sample, live: &Lane, from: &S) {
        let at = self.register(&sample.at);
        let found = match &sample.lod {
            Lod::Slopes => from.sample(sample.view, sample.sampler, &at, Level::Slopes),
            Lod::Given(level) => from.sample(sample.view, sample.sampler, &at, Level::Given(&self.read(level, 0))),
        };
        let made = sample.parts.map(|part| found.get(part).copied().absent(Absent::PastEnd, NONE));
        self.write(&sample.to, &made, live);
    }

    /// 入力から終わりまで進める。
    ///
    /// # 契約
    /// - 後: 出力・深さ・捨てていない並びは、全ての並びを別々に進めたものと同じ @test(a_shader_runs_every_lane) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn run<S: Sampling>(&mut self, from: &S) {
        let mut live = self.active;
        self.kept = ALL;
        let mut frames: Vec<Frame> = Vec::new();
        let mut at = 0usize;
        let code = self.code;
        while let Some(step) = code.steps.get(at) {
            at = at.saturating_add(1);
            match step {
                Step::One(op, to, a) => self.parts(to, &live, |machine, part| unary(*op, &machine.read(a, part))),
                Step::Two(op, to, a, b) => self.parts(to, &live, |machine, part| {
                    let [a, b] = operands(*op, [a, b], |read| machine.read(read, part), |read| machine.integer(read, part));
                    binary(*op, &a, &b)
                }),
                Step::Mad(to, a, b, c) => self.parts(to, &live, |machine, part| {
                    let product = binary(Binary::Mul, &machine.read(a, part), &machine.read(b, part));
                    binary(Binary::Add, &product, &machine.read(c, part))
                }),
                Step::IntMad(to, a, b, c) => self.parts(to, &live, |machine, part| {
                    let product = pair(&machine.integer(a, part), &machine.integer(b, part), u32::wrapping_mul);
                    pair(&product, &machine.integer(c, part), u32::wrapping_add)
                }),
                Step::Product(signed, high, low, a, b) => self.both([high, low], &live, |machine, part| {
                    let (a, b) = (machine.integer(a, part), machine.integer(b, part));
                    let upper = if *signed { signed_high } else { unsigned_high };
                    [pair(&a, &b, upper), pair(&a, &b, u32::wrapping_mul)]
                }),
                Step::Quotient(quotient, rest, a, b) => self.both([quotient, rest], &live, |machine, part| {
                    let (a, b) = (machine.integer(a, part), machine.integer(b, part));
                    [pair(&a, &b, |a, b| a.checked_div(b).absent(Absent::DividedByZero, u32::MAX)), pair(&a, &b, |a, b| a.checked_rem(b).absent(Absent::DividedByZero, u32::MAX))]
                }),
                Step::Choose(to, test, a, b) => self.parts(to, &live, |machine, part| {
                    let mask = each(&machine.read(test, part), |word| truth(word != 0));
                    select(&mask, &machine.read(a, part), &machine.read(b, part))
                }),
                Step::Dot(width, to, a, b) => {
                    let sum = inner(*width, |part| (self.read(a, part), self.read(b, part)), binary);
                    self.write(to, &[sum; PARTS], &live);
                }
                Step::Sample(sample) => self.sample(sample, &live, from),
                Step::Store(slot, at, value) => {
                    let element = self.integer(at, 0);
                    let value = self.integer(value, 0);
                    if let Ok(slot) = u32::try_from(*slot) {
                        for ((live, element), value) in live.iter().zip(element).zip(value) {
                            if *live != 0 {
                                self.bank.store(slot, element.saturating_mul(4), value);
                            }
                        }
                    }
                }
                Step::Load(to, source, index, offset, parts) => self.pick(to, &self.load(source, index, offset), parts, &live),
                Step::Fetch(to, source, element, parts) => self.pick(to, &self.fetch(source, element), parts, &live),
                Step::Count(to, slot, taking) => self.count(to, *slot, *taking, &live),
                Step::Poke(source, count, index, offset, value) => self.poke(source, *count, (index, offset), value, &live),
                Step::Discard(wanted, test) => {
                    let gone = pair(&live, &self.passes(*wanted, test), |live, passed| live & passed);
                    self.kept = pair(&self.kept, &gone, |kept, gone| kept & !gone);
                }
                Step::If(wanted, test, other) => {
                    let passed = self.passes(*wanted, test);
                    let before = live;
                    live = pair(&before, &passed, |live, passed| live & passed);
                    frames.push(Frame::If(before, pair(&before, &passed, |live, passed| live & !passed)));
                    if live == NONE {
                        at = *other;
                    }
                }
                Step::Else(other) => {
                    if let Some(Frame::If(_, rest)) = frames.last() {
                        live = *rest;
                    }
                    if live == NONE {
                        at = *other;
                    }
                }
                Step::EndIf => {
                    if let Some(Frame::If(before, _)) = frames.pop() {
                        live = before;
                    }
                }
                Step::Loop => frames.push(Frame::Loop(live, 0)),
                Step::Leave(wanted, test) => {
                    let left = pair(&live, &self.passes(*wanted, test), |live, passed| live & passed);
                    let stay = |lane: &mut Lane| *lane = pair(lane, &left, |live, left| live & !left);
                    stay(&mut live);
                    // 繰り返しの中の条件の後でも、出た並びは続かない。
                    for frame in frames.iter_mut().rev() {
                        let Frame::If(before, rest) = frame else { break };
                        stay(before);
                        stay(rest);
                    }
                }
                Step::EndLoop(start) => {
                    if let Some(Frame::Loop(before, rounds)) = frames.last_mut() {
                        *rounds = rounds.saturating_add(1);
                        if live != NONE && *rounds < MOST_ROUNDS {
                            at = *start;
                        } else {
                            live = *before;
                            frames.pop();
                        }
                    }
                }
                Step::Return => return,
            }
        }
    }
}
