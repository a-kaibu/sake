//! 演算の意味: 値とフラグだけで決まる純粋な関数。
//!
//! 参照実行器はここを呼び、コンパイラは同じ定義から出発する。メモリ・レジスタ・fault は
//! 扱わない。未定義のフラグは [`Update::undefined`] に載せ、実機との比較ではそこを除く。

use crate::state::{Flags, Width};

mod bcd;

pub use self::bcd::{Bcd, bcd};

/// 演算によるフラグの変更。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
///
/// 値と未定義のビットは、作るときに必ず `mask` の中へ切り詰める (フィールドは非公開)。
pub struct Update {
    mask: u32,
    value: u32,
    undefined: u32,
}

impl Update {
    /// 何も変えない。
    pub const NONE: Update = Update::new(0, 0, 0);

    /// `mask` のビットを `value` へ書き換え、そのうち `undefined` を未定義とする変更。
    /// `mask` の外の `value`・`undefined` のビットは捨てる。
    ///
    /// # 契約
    /// - 後: `mask` のビットを書き換え、値と未定義のビットを `mask` の中へ切り詰めた変更 @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    ///
    /// 篩型で絞らない: フラグの変更はビットの入れ物で、切り詰めはビット演算 (値は篩型に載らない)
    #[flux_rs::spec(fn(u32, u32, u32) -> Update)]
    pub const fn new(mask: u32, value: u32, undefined: u32) -> Update {
        Update { mask, value: value & mask, undefined: undefined & mask }
    }

    /// 書き換えるビット。
    ///
    /// # 契約
    /// - 後: 書き換えるビット @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    ///
    /// 篩型で絞らない: フラグのビットの並びをそのまま返し、添字・長さには使わない
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn mask(self) -> u32 {
        self.mask
    }

    /// 書き換える値 (`mask` の外は常に 0)。
    ///
    /// # 契約
    /// - 後: 書き換える値 (`mask` の外は 0) @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    ///
    /// 篩型で絞らない: フラグのビットの並びをそのまま返し、添字・長さには使わない
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn value(self) -> u32 {
        self.value
    }

    /// `mask` のうち、命令の仕様が値を定めていないビット。
    ///
    /// # 契約
    /// - 後: `mask` のうち命令の仕様が値を定めていないビット @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    ///
    /// 篩型で絞らない: フラグのビットの並びをそのまま返し、添字・長さには使わない
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn undefined(self) -> u32 {
        self.undefined
    }

    /// 書き換えるビットを `mask` に狭めたもの。
    ///
    /// # 契約
    /// - 後: 書き換えるビットを `mask` との共通部分に狭め、値と未定義のビットもそこへ切り詰めた変更 @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    ///
    /// 篩型で絞らない: ビットの共通部分はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(Self, u32) -> Update)]
    pub const fn within(self, mask: u32) -> Update {
        Update::new(self.mask & mask, self.value, self.undefined)
    }

    /// `flags` に適用した結果。
    ///
    /// # 契約
    /// - 後: `flags` の `mask` のビットを値で置き換え、他は同じフラグ @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    pub const fn apply(self, flags: Flags) -> Flags {
        flags.with(self.mask, self.value)
    }
}

/// 0 か `bit`。
///
/// # 契約
/// - 後: `condition` なら `bit`、でなければ 0
#[flux_rs::spec(fn(condition: bool, bit: u32) -> u32[if condition { bit } else { 0 }])]
const fn when(condition: bool, bit: u32) -> u32 {
    if condition { bit } else { 0 }
}

/// 結果から決まる符号・ゼロ・パリティ。
///
/// # 契約
/// - 後: 幅 `width` の `result` から決まる SF・ZF・PF のビット
///
/// 篩型で絞らない: フラグのビットは結果のビットを読んで決め、ビット演算の値は篩型に載らない
#[flux_rs::spec(fn(Width, u32) -> u32)]
const fn szp(width: Width, result: u32) -> u32 {
    let result = result & width.mask();
    when(result & width.sign() != 0, Flags::SF)
        | when(result == 0, Flags::ZF)
        | when((result & 0xFF).count_ones() & 1 == 0, Flags::PF)
}

/// 64 ビットの下位 32 ビット。
///
/// # 契約
/// - 後: `value` の下位 32 ビット @test(the_reference_interpreter_matches_the_real_cpu) @test(mmx_instructions_match_the_cpu)
///
/// 篩型で絞らない: バイト列からの再構成はビット演算で、値の関係は篩型に載らない
#[flux_rs::spec(fn(u64) -> u32)]
#[must_use]
pub const fn low32(value: u64) -> u32 {
    let bytes = value.to_le_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// 32 ビットの下位 16 ビット。
///
/// # 契約
/// - 後: `value` の下位 16 ビット @test(files_match_linux)
///
/// 篩型で絞らない: バイト列からの再構成はビット演算で、値の関係は篩型に載らない
#[flux_rs::spec(fn(u32) -> u16)]
#[must_use]
pub const fn low16(value: u32) -> u16 {
    let [low, high, ..] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 32 ビットを 0 拡張する (`u64::from` は const fn で使えない)。
///
/// # 契約
/// - 後: `value` を 0 拡張した 64 ビットの値
///
/// 篩型で絞らない: 0 拡張はバイト列の再構成で書く (const fn では u64::from が使えない) ので、値の関係は篩型に載らない
#[flux_rs::spec(fn(u32) -> u64)]
const fn wide(value: u32) -> u64 {
    let bytes = value.to_le_bytes();
    u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], 0, 0, 0, 0])
}

/// 幅 `width` の符号つき整数として 64 ビットへ広げる。
///
/// # 契約
/// - 後: `value` の下位を幅 `width` の符号つき整数として読んだ値
///
/// 篩型で絞らない: 符号の拡張はバイト列の再構成で書くので、値の関係は篩型に載らない
#[flux_rs::spec(fn(Width, u32) -> i64)]
const fn signed(width: Width, value: u32) -> i64 {
    let bytes = width.sign_extend(value).to_le_bytes();
    let fill = if bytes[3] & 0x80 == 0 { 0 } else { 0xFF };
    i64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], fill, fill, fill, fill])
}

/// 64 ビットの符号つき整数の下位 32 ビット。
///
/// # 契約
/// - 後: `value` の 2 の補数の下位 32 ビット
///
/// 篩型で絞らない: バイト列からの再構成はビット演算で、値の関係は篩型に載らない
#[flux_rs::spec(fn(i64) -> u32)]
const fn low32_signed(value: i64) -> u32 {
    let bytes = value.to_le_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// `a + b + carry`。
///
/// # 契約
/// - 後: 幅 `width` の `a + b + carry` (切り詰めた値) と、6 つの状態フラグの変更 @test(the_reference_interpreter_matches_the_real_cpu) @kani(add_and_sub_stay_in_width)
#[must_use]
///
/// 篩型で絞らない: 結果とフラグは幅に合わせたビットの切り詰めとビット演算で、値は篩型に載らない。幅の外のビットは読まないので全ての値を受け付ける
#[flux_rs::spec(fn(Width, u32, u32, bool) -> (u32, Update))]
pub const fn add(width: Width, a: u32, b: u32, carry: bool) -> (u32, Update) {
    let (a, b) = (a & width.mask(), b & width.mask());
    let sum = wide(a).wrapping_add(wide(b)).wrapping_add(if carry { 1 } else { 0 });
    let result = low32(sum) & width.mask();
    let value = szp(width, result)
        | when(sum >> width.bits() != 0, Flags::CF)
        | when((a ^ b ^ result) & 0x10 != 0, Flags::AF)
        | when((a ^ result) & (b ^ result) & width.sign() != 0, Flags::OF);
    (result, Update::new(Flags::STATUS, value, 0))
}

/// `a - b - borrow`。
///
/// # 契約
/// - 後: 幅 `width` の `a - b - borrow` (切り詰めた値) と、6 つの状態フラグの変更 @test(the_reference_interpreter_matches_the_real_cpu) @kani(add_and_sub_stay_in_width)
#[must_use]
///
/// 篩型で絞らない: 結果とフラグは幅に合わせたビットの切り詰めとビット演算で、値は篩型に載らない。幅の外のビットは読まないので全ての値を受け付ける
#[flux_rs::spec(fn(Width, u32, u32, bool) -> (u32, Update))]
pub const fn sub(width: Width, a: u32, b: u32, borrow: bool) -> (u32, Update) {
    let (a, b) = (a & width.mask(), b & width.mask());
    let taken = wide(b).wrapping_add(if borrow { 1 } else { 0 });
    let result = low32(wide(a).wrapping_sub(taken)) & width.mask();
    let value = szp(width, result)
        | when(wide(a) < taken, Flags::CF)
        | when((a ^ b ^ result) & 0x10 != 0, Flags::AF)
        | when((a ^ b) & (a ^ result) & width.sign() != 0, Flags::OF);
    (result, Update::new(Flags::STATUS, value, 0))
}

/// ビットごとの演算 (AND・OR・XOR・TEST) の結果に対するフラグ。
///
/// # 契約
/// - 後: 幅 `width` に切り詰めた `result` と、CF・OF を 0、SF・ZF・PF を結果から決め、AF を未定義とする変更 @test(the_reference_interpreter_matches_the_real_cpu)
#[must_use]
///
/// 篩型で絞らない: 結果とフラグは幅に合わせたビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32) -> (u32, Update))]
pub const fn logic(width: Width, result: u32) -> (u32, Update) {
    let result = result & width.mask();
    (result, Update::new(Flags::STATUS, szp(width, result), Flags::AF))
}

/// `a + 1`。キャリーは変えない。
///
/// # 契約
/// - 後: 幅 `width` の `a + 1` と、CF を除く状態フラグの変更 @test(the_reference_interpreter_matches_the_real_cpu) @kani(unary_operations_stay_in_width)
#[must_use]
///
/// 篩型で絞らない: 結果とフラグは幅に合わせたビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32) -> (u32, Update))]
pub const fn inc(width: Width, a: u32) -> (u32, Update) {
    let (result, update) = add(width, a, 1, false);
    (result, update.within(!Flags::CF))
}

/// `a - 1`。キャリーは変えない。
///
/// # 契約
/// - 後: 幅 `width` の `a - 1` と、CF を除く状態フラグの変更 @test(the_reference_interpreter_matches_the_real_cpu) @kani(unary_operations_stay_in_width)
#[must_use]
///
/// 篩型で絞らない: 結果とフラグは幅に合わせたビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32) -> (u32, Update))]
pub const fn dec(width: Width, a: u32) -> (u32, Update) {
    let (result, update) = sub(width, a, 1, false);
    (result, update.within(!Flags::CF))
}

/// `0 - a`。
///
/// # 契約
/// - 後: 幅 `width` の `0 - a` と、状態フラグの変更 (CF は `a` が 0 でないとき) @test(the_reference_interpreter_matches_the_real_cpu) @kani(unary_operations_stay_in_width)
#[must_use]
///
/// 篩型で絞らない: 結果とフラグは幅に合わせたビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32) -> (u32, Update))]
pub const fn neg(width: Width, a: u32) -> (u32, Update) {
    sub(width, 0, a, false)
}

/// シフトと回転の種類。命令の中の 3 ビットの番号の順 (6 は 4 と同じ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// 左回転。
    Rol,
    /// 右回転。
    Ror,
    /// キャリーを含む左回転。
    Rcl,
    /// キャリーを含む右回転。
    Rcr,
    /// 左シフト。
    Shl,
    /// 論理右シフト。
    Shr,
    /// 算術右シフト。
    Sar,
}

impl Shift {
    /// 命令の中の 3 ビットの番号から決める。
    ///
    /// # 契約
    /// - 後: 番号の下位 3 ビットのシフトの種類 (6 は 4 と同じ左シフト) @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号は下位 3 ビットだけを見るので全ての値を受け付け、戻り値は列挙型
    #[flux_rs::spec(fn(u8) -> Shift)]
    pub const fn from_bits(bits: u8) -> Shift {
        match bits & 7 {
            0 => Shift::Rol,
            1 => Shift::Ror,
            2 => Shift::Rcl,
            3 => Shift::Rcr,
            5 => Shift::Shr,
            7 => Shift::Sar,
            _ => Shift::Shl,
        }
    }
}

/// 最上位ビットが立っているか。
///
/// # 契約
/// - 後: 幅 `width` の最上位のビットが立っていれば `true`
///
/// 篩型で絞らない: 戻り値は真偽で、読むビットの位置は幅から決まる
#[flux_rs::spec(fn(Width, u32) -> bool)]
const fn msb(width: Width, value: u32) -> bool {
    value & width.sign() != 0
}

/// 回数が 1 でないときに未定義になる OF を含めた、シフトの未定義ビット。
///
/// # 契約
/// - 後: AF と、回数が 1 でなければ OF
///
/// 篩型で絞らない: フラグのビットの並びを返し、添字・長さには使わない
#[flux_rs::spec(fn(u32) -> u32)]
const fn shift_undefined(count: u32) -> u32 {
    Flags::AF | when(count != 1, Flags::OF)
}

/// シフト・回転。`count` は下位 5 ビットだけを使う。`flags` はキャリーつき回転が読む。
///
/// # 契約
/// - 後: 回数の下位 5 ビットでずらした・回した幅 `width` の値とフラグの変更。回数が 0 なら値はそのままでフラグを変えない。キャリーつき回転は `flags` の CF を読む @test(the_reference_interpreter_matches_the_real_cpu) @kani(shifts_never_panic_and_stay_in_width) @kani(shifts_write_carry_and_overflow_when_the_count_is_not_zero)
#[must_use]
///
/// 篩型で絞らない: ずらしと回転はビット演算で、値は篩型に載らない。回数は下位 5 ビットだけを使うので全ての値を受け付ける
#[flux_rs::spec(fn(Shift, Width, u32, u32, Flags) -> (u32, Update))]
pub const fn shift(op: Shift, width: Width, a: u32, count: u32, flags: Flags) -> (u32, Update) {
    let a = a & width.mask();
    // 下位 5 ビット (& 31 と同じ。篩型の検査器が範囲を追えるよう剰余で書く)。
    let count = count % 32;
    if count == 0 {
        return (a, Update::NONE);
    }
    let bits = width.bits();
    match op {
        Shift::Shl => {
            let shifted = wide(a) << count;
            let result = low32(shifted) & width.mask();
            let carry = (shifted >> bits) & 1 != 0;
            let value = szp(width, result) | when(carry, Flags::CF) | when(msb(width, result) != carry, Flags::OF);
            (result, Update::new(Flags::STATUS, value, shift_undefined(count)))
        }
        Shift::Shr => {
            let carry = (wide(a) >> (count - 1)) & 1 != 0;
            let result = low32(wide(a) >> count);
            let value = szp(width, result) | when(carry, Flags::CF) | when(msb(width, a), Flags::OF);
            (result, Update::new(Flags::STATUS, value, shift_undefined(count)))
        }
        Shift::Sar => {
            let wide_a = signed(width, a);
            let carry = (wide_a >> (count - 1)) & 1 != 0;
            let result = low32_signed(wide_a >> count) & width.mask();
            let value = szp(width, result) | when(carry, Flags::CF);
            (result, Update::new(Flags::STATUS, value, shift_undefined(count)))
        }
        Shift::Rol => {
            let by = count % bits;
            let result = if by == 0 { a } else { ((a << by) | (a >> (bits - by))) & width.mask() };
            let carry = result & 1 != 0;
            let value = when(carry, Flags::CF) | when(msb(width, result) != carry, Flags::OF);
            (result, Update::new(Flags::CF | Flags::OF, value, when(count != 1, Flags::OF)))
        }
        Shift::Ror => {
            let by = count % bits;
            let result = if by == 0 { a } else { ((a >> by) | (a << (bits - by))) & width.mask() };
            let carry = msb(width, result);
            let next = result & (width.sign() >> 1) != 0;
            let value = when(carry, Flags::CF) | when(carry != next, Flags::OF);
            (result, Update::new(Flags::CF | Flags::OF, value, when(count != 1, Flags::OF)))
        }
        Shift::Rcl | Shift::Rcr => {
            // キャリーを最上位に足した bits + 1 ビットの回転。
            let ring = bits + 1;
            // 回数が 9 または 17 の倍数でも、切り詰めた回数が 0 でなければ実機は OF を書く
            // (未定義の値として)。CF と結果は回転しないのと同じになる。
            let by = count % ring;
            // 下位 ring (= bits + 1) ビットが全て 1。
            let all = u64::MAX >> (63 - bits);
            let joined = wide(a) | (if flags.any(Flags::CF) { 1u64 << bits } else { 0 });
            let rotated = match op {
                Shift::Rcl => ((joined << by) | (joined >> (ring - by))) & all,
                Shift::Rol | Shift::Ror | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => {
                    ((joined >> by) | (joined << (ring - by))) & all
                }
            };
            let result = low32(rotated) & width.mask();
            let carry = (rotated >> bits) & 1 != 0;
            let overflow = match op {
                Shift::Rcl => msb(width, result) != carry,
                Shift::Rol | Shift::Ror | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => {
                    msb(width, result) != (result & (width.sign() >> 1) != 0)
                }
            };
            let value = when(carry, Flags::CF) | when(overflow, Flags::OF);
            (result, Update::new(Flags::CF | Flags::OF, value, when(count != 1, Flags::OF)))
        }
    }
}

/// 二つの値をつないだシフト (SHLD・SHRD)。`count` は下位 5 ビットだけを使う。
///
/// 16 ビットで回数が 16 を超えるとき、仕様は結果もフラグも定めていない。ここでは
/// `a`・`b`・`a` をつないだ列をずらす (回数が 16 以下なら仕様どおりになる)。
///
/// # 契約
/// - 後: `a` と `b` をつないで回数の下位 5 ビットだけずらした幅 `width` の値と、フラグの変更 (回数が幅を超えれば状態フラグは全て未定義)。回数が 0 なら値はそのままでフラグを変えない @test(the_reference_interpreter_matches_the_real_cpu)
#[must_use]
///
/// 篩型で絞らない: ずらしはビット演算で、値は篩型に載らない。回数は下位 5 ビットだけを使うので全ての値を受け付ける
#[flux_rs::spec(fn(bool, Width, u32, u32, u32) -> (u32, Update))]
pub const fn double_shift(left: bool, width: Width, a: u32, b: u32, count: u32) -> (u32, Update) {
    let (a, b) = (a & width.mask(), b & width.mask());
    // 下位 5 ビット (& 31 と同じ。篩型の検査器が範囲を追えるよう剰余で書く)。
    let count = count % 32;
    if count == 0 {
        return (a, Update::NONE);
    }
    let bits = width.bits();
    let wild = when(count > bits, Flags::STATUS);
    let (result, carry) = if left {
        // 上から a、b、a の順につなぐ (幅が 32 のときは a、b だけで足りる)。
        let joined = if bits == 32 { (wide(a) << 32) | wide(b) } else { (wide(a) << 32) | (wide(b) << 16) | wide(a) };
        let top = if bits == 32 { 64 } else { 48 };
        let carry = (joined >> (top - count)) & 1 != 0;
        let shifted = joined << count;
        (low32(shifted >> (top - bits)) & width.mask(), carry)
    } else {
        let joined = if bits == 32 { (wide(b) << 32) | wide(a) } else { (wide(a) << 32) | (wide(b) << 16) | wide(a) };
        let carry = (joined >> (count - 1)) & 1 != 0;
        (low32(joined >> count) & width.mask(), carry)
    };
    let overflow = (a ^ result) & width.sign() != 0;
    let value = szp(width, result) | when(carry, Flags::CF) | when(overflow, Flags::OF);
    (result, Update::new(Flags::STATUS, value, shift_undefined(count) | wild))
}

/// 掛け算・割り算の後の、累算器の二つの半分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 下位 (AL・AX・EAX)。8 ビットの掛け算では AX 全体の下位 8 ビット。
    pub low: u32,
    /// 上位 (AH・DX・EDX)。
    pub high: u32,
}

/// 掛け算で未定義になるフラグ。
const MUL_UNDEFINED: u32 = Flags::SF | Flags::ZF | Flags::AF | Flags::PF;

/// 符号なしの掛け算 `a * b`。結果は幅の 2 倍。
///
/// # 契約
/// - 後: 幅 `width` の符号なしの積の下位と上位、上位が 0 でなければ CF・OF を立てる変更 (SF・ZF・AF・PF は未定義) @test(the_reference_interpreter_matches_the_real_cpu) @kani(multiplications_never_panic_and_stay_in_width)
#[must_use]
///
/// 篩型で絞らない: 積とフラグはビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32, u32) -> (Pair, Update))]
pub const fn mul(width: Width, a: u32, b: u32) -> (Pair, Update) {
    let product = wide(a & width.mask()).wrapping_mul(wide(b & width.mask()));
    let pair = Pair { low: low32(product) & width.mask(), high: low32(product >> width.bits()) & width.mask() };
    let value = when(pair.high != 0, Flags::CF | Flags::OF);
    (pair, Update::new(Flags::STATUS, value, MUL_UNDEFINED))
}

/// 符号つきの掛け算 `a * b`。結果は幅の 2 倍。
///
/// # 契約
/// - 後: 幅 `width` の符号つきの積の下位と上位、積が下位に収まらなければ CF・OF を立てる変更 (SF・ZF・AF・PF は未定義) @test(the_reference_interpreter_matches_the_real_cpu) @kani(multiplications_never_panic_and_stay_in_width)
#[must_use]
///
/// 篩型で絞らない: 積とフラグはビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32, u32) -> (Pair, Update))]
pub const fn imul(width: Width, a: u32, b: u32) -> (Pair, Update) {
    let product = signed(width, a).wrapping_mul(signed(width, b));
    let low = low32_signed(product) & width.mask();
    let high = low32_signed(product >> width.bits()) & width.mask();
    let value = when(signed(width, low) != product, Flags::CF | Flags::OF);
    (Pair { low, high }, Update::new(Flags::STATUS, value, MUL_UNDEFINED))
}

/// 割り算の失敗。CPU はどちらも同じ例外 (#DE) にするが、OS は区別して報告する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DivideError {
    /// 0 で割った。
    ByZero,
    /// 商が幅に収まらない。
    Overflow,
}

/// 符号なしの割り算。`high:low` を `divisor` で割り、商を `low`、余りを `high` に返す。
///
/// # 契約
/// - 拒む: 除数が 0 なら `ByZero`、商が幅に収まらなければ `Overflow`
/// - 後: `high:low` を `divisor` で割った商 (下位) と余り (上位)、状態フラグは全て未定義 @test(the_reference_interpreter_matches_the_real_cpu) @test(unsigned_division_is_exact_in_16_bits) @test(unsigned_division_is_exact_in_32_bits) @kani(unsigned_division_is_exact_in_8_bits)
///
/// 篩型で絞らない: 商と余りはビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32, u32, u32) -> Result<(Pair, Update), DivideError>)]
pub const fn div(width: Width, low: u32, high: u32, divisor: u32) -> Result<(Pair, Update), DivideError> {
    let divisor = wide(divisor & width.mask());
    if divisor == 0 {
        return Err(DivideError::ByZero);
    }
    let dividend = (wide(high & width.mask()) << width.bits()) | wide(low & width.mask());
    let quotient = dividend / divisor;
    if quotient > wide(width.mask()) {
        return Err(DivideError::Overflow);
    }
    let pair = Pair { low: low32(quotient), high: low32(dividend % divisor) };
    Ok((pair, Update::new(Flags::STATUS, 0, Flags::STATUS)))
}

/// 符号つきの割り算。商は 0 の方向へ丸め、余りは被除数と同じ符号になる。
///
/// # 契約
/// - 拒む: 除数が 0 なら `ByZero`、商が幅に収まらなければ `Overflow`
/// - 後: 符号つきの `high:low` を `divisor` で割った、0 の方向へ丸めた商 (下位) と被除数と同じ符号の余り (上位)、状態フラグは全て未定義 @test(the_reference_interpreter_matches_the_real_cpu) @kani(signed_division_never_panics)
///
/// 篩型で絞らない: 商と余りはビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32, u32, u32) -> Result<(Pair, Update), DivideError>)]
pub const fn idiv(width: Width, low: u32, high: u32, divisor: u32) -> Result<(Pair, Update), DivideError> {
    let divisor = signed(width, divisor);
    if divisor == 0 {
        return Err(DivideError::ByZero);
    }
    let joined = (wide(high & width.mask()) << width.bits()) | wide(low & width.mask());
    // 被除数は幅の 2 倍の符号つき整数。幅が 32 なら 64 ビットそのもの、それ以外は符号を広げる。
    let dividend = match width {
        Width::W8 => signed(Width::W16, low32(joined)),
        Width::W16 => signed(Width::W32, low32(joined)),
        Width::W32 => i64::from_le_bytes(joined.to_le_bytes()),
    };
    // i64::MIN / -1 だけは 64 ビットでも表せない。商が幅に収まらない場合の一つである。
    let Some(quotient) = dividend.checked_div(divisor) else { return Err(DivideError::Overflow) };
    let Some(remainder) = dividend.checked_rem(divisor) else { return Err(DivideError::Overflow) };
    if signed(width, low32_signed(quotient)) != quotient {
        return Err(DivideError::Overflow);
    }
    let pair = Pair { low: low32_signed(quotient) & width.mask(), high: low32_signed(remainder) & width.mask() };
    Ok((pair, Update::new(Flags::STATUS, 0, Flags::STATUS)))
}

/// 切り詰める符号つきの掛け算 (オペランドが 2 つ・3 つの IMUL)。
///
/// # 契約
/// - 後: 幅 `width` の符号つきの積の下位と、`imul` と同じフラグの変更 @test(the_reference_interpreter_matches_the_real_cpu)
#[must_use]
///
/// 篩型で絞らない: 積とフラグはビットの切り詰めとビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Width, u32, u32) -> (u32, Update))]
pub const fn imul_truncating(width: Width, a: u32, b: u32) -> (u32, Update) {
    let (pair, update) = imul(width, a, b);
    (pair.low, update)
}

/// 最も下の 1 のビットの位置。`a` が 0 なら `None` (ZF が立ち、宛先は変わらない)。
///
/// # 契約
/// - 後: `a` が 0 なら `None` と ZF を立てる変更、でなければ最も下 (`reverse` なら最も上) の 1 のビットの位置と ZF を落とす変更 (他の状態フラグは未定義) @test(the_reference_interpreter_matches_the_real_cpu) @kani(bit_scan_finds_a_set_bit)
#[must_use]
///
/// 篩型で絞らない: ビットの位置はビット演算 (trailing_zeros など) で求まる。位置は幅に収まるが、ビット演算の値は篩型に載らない
#[flux_rs::spec(fn(bool, Width, u32) -> (Option<u32>, Update))]
pub const fn bit_scan(reverse: bool, width: Width, a: u32) -> (Option<u32>, Update) {
    let a = a & width.mask();
    let found = if a == 0 {
        None
    } else if reverse {
        a.checked_ilog2()
    } else {
        Some(a.trailing_zeros())
    };
    let update =
        Update::new(Flags::STATUS, when(a == 0, Flags::ZF), Flags::STATUS & !Flags::ZF);
    (found, update)
}

/// ビット検査 (BT 系) のフラグ: キャリーに選んだビットが入る。
///
/// # 契約
/// - 後: CF に `bit` を入れ、ZF は変えず、OF・SF・AF・PF を未定義とする変更 @test(the_reference_interpreter_matches_the_real_cpu)
#[must_use]
pub const fn bit_test(bit: bool) -> Update {
    Update::new(Flags::STATUS & !Flags::ZF, when(bit, Flags::CF), Flags::OF | Flags::SF | Flags::AF | Flags::PF)
}

/// 条件。命令の中の 4 ビットの番号の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    /// OF = 1
    O,
    /// OF = 0
    No,
    /// CF = 1
    B,
    /// CF = 0
    Ae,
    /// ZF = 1
    E,
    /// ZF = 0
    Ne,
    /// CF = 1 または ZF = 1
    Be,
    /// CF = 0 かつ ZF = 0
    A,
    /// SF = 1
    S,
    /// SF = 0
    Ns,
    /// PF = 1
    P,
    /// PF = 0
    Np,
    /// SF ≠ OF
    L,
    /// SF = OF
    Ge,
    /// ZF = 1 または SF ≠ OF
    Le,
    /// ZF = 0 かつ SF = OF
    G,
}

impl Cond {
    /// 命令の中の番号の下位 4 ビットから決める。
    ///
    /// # 契約
    /// - 後: 番号の下位 4 ビットの条件 @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号は下位 4 ビットだけを見るので全ての値を受け付け、戻り値は列挙型
    #[flux_rs::spec(fn(u8) -> Cond)]
    pub const fn from_bits(bits: u8) -> Cond {
        match bits & 15 {
            0 => Cond::O,
            1 => Cond::No,
            2 => Cond::B,
            3 => Cond::Ae,
            4 => Cond::E,
            5 => Cond::Ne,
            6 => Cond::Be,
            7 => Cond::A,
            8 => Cond::S,
            9 => Cond::Ns,
            10 => Cond::P,
            11 => Cond::Np,
            12 => Cond::L,
            13 => Cond::Ge,
            14 => Cond::Le,
            _ => Cond::G,
        }
    }

    /// `flags` のもとで成り立つか。
    ///
    /// # 契約
    /// - 後: `flags` のもとで条件が成り立てば `true` @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn holds(self, flags: Flags) -> bool {
        let (cf, zf, sf, of, pf) = (
            flags.any(Flags::CF),
            flags.any(Flags::ZF),
            flags.any(Flags::SF),
            flags.any(Flags::OF),
            flags.any(Flags::PF),
        );
        match self {
            Cond::O => of,
            Cond::No => !of,
            Cond::B => cf,
            Cond::Ae => !cf,
            Cond::E => zf,
            Cond::Ne => !zf,
            Cond::Be => cf || zf,
            Cond::A => !cf && !zf,
            Cond::S => sf,
            Cond::Ns => !sf,
            Cond::P => pf,
            Cond::Np => !pf,
            Cond::L => sf != of,
            Cond::Ge => sf == of,
            Cond::Le => zf || sf != of,
            Cond::G => !zf && sf == of,
        }
    }
}
