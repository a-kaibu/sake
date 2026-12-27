//! 64 ビットの呼び出しを、32 ビットの stdcall の呼び出しにする計算。
//!
//! 引数は [`types`](crate::types) の表の種類の通りに狭め、形の変わる値を指す番地には写しを作る。どこを読み書きするかだけを答え、メモリには
//! 触れない (読み書きは呼ぶ側が行う)。

use sake_save::Save;
use crate::types::{Count, Direction, Function, Kind, Lost, Pointed, Value, narrow_word, widen_word};

/// 写しの一つの長さの上限 (バイト)。写しは 32 ビットのスタックに置く。
const MAX_COPY: usize = 0x1_0000;

/// 形の変わる値の並びの写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copy {
    /// 64 ビットの形の値がある番地。
    #[save(1)]
    pub at: u32,
    /// 値の種類。
    #[save(2)]
    pub kind: Kind,
    /// 数。
    #[save(3)]
    pub count: usize,
    /// 関数の使い方。
    #[save(4)]
    pub direction: Direction,
}

/// 32 ビットの関数に積む引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    /// 一語。
    Word(u32),
    /// 二語 (下位が先)。
    Long(u64),
    /// 番地にある値を、そのまま積む (64 ビットでは 8 バイトを超える値を番地で渡す)。
    Inline {
        /// 番地。
        at: u32,
        /// 長さ (バイト)。
        len: usize,
    },
    /// 写しを作り、その番地を積む。
    Copy(Copy),
}

/// 大きさ `len` の、どちらの幅でも同じ値 `value` を積む形。
///
/// # 契約
/// - 拒む: 番地で渡す大きさの値で、番地が 32 ビットに収まらなければ [`Lost::Large`] @test(sake-win64::call tests::values_are_pushed_by_size)
/// - 後: 4 バイトまでは一語、8 バイトは二語、他は番地にある値 @test(sake-win64::call tests::values_are_pushed_by_size)
///
/// 篩型で絞らない: 値はどれでも (収まらなければ断る)
fn same(len: usize, value: u64) -> Result<Arg, Lost> {
    Ok(match len {
        1 | 2 | 4 => Arg::Word(low(value)),
        8 => Arg::Long(value),
        _ => Arg::Inline { at: narrow_word(Kind::Pointer, value)?, len },
    })
}

/// `value` の下の 32 ビット。
///
/// # 契約
/// - 後: 下の 32 ビット @test(sake-win64::call tests::values_are_pushed_by_size)
///
/// 篩型で絞らない: 値はどれでも (半分を取るだけ)
const fn low(value: u64) -> u32 {
    let [a, b, c, d, _, _, _, _] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 関数 `function` の 64 ビットの引数 `values` (小数の引数は XMM の下の 64 ビット) を、32 ビットの関数に積む引数にする。
///
/// # 契約
/// - 拒む: 引数の数が違えば [`Lost::Length`]。32 ビットに収まらない値、写せない番地、割り切れない長さか長すぎる並びなら [`Lost`] @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
/// - 後: 書いた順の引数。写しの長さをバイトで持つ引数は、32 ビットの形の長さになる @test(sake-win64::call tests::copies_follow_the_count)
///
/// 篩型で絞らない: 値はどれでも (収まらなければ断る)
pub fn lower(function: &Function, values: &[u64]) -> Result<Vec<Arg>, Lost> {
    if values.len() != function.params.len() {
        return Err(Lost::Length);
    }
    let number = |at: usize| values.get(at).copied().map(low).and_then(|value| usize::try_from(value).ok()).ok_or(Lost::Length);
    let mut lowered = Vec::new();
    let mut lengths = Vec::new();
    for (param, value) in function.params.iter().zip(values) {
        lowered.push(match *param {
            Value::Word | Value::Single => Arg::Word(low(*value)),
            Value::Double => Arg::Long(*value),
            Value::Plain(Kind::Same(len)) => same(len, *value)?,
            Value::Plain(kind) => Arg::Word(narrow_word(kind, *value)?),
            Value::Pointed(_) if *value == 0 => Arg::Word(0),
            Value::Pointed(Pointed { direction, to, count }) => {
                let (narrow, wide) = to.sizes().ok_or(Lost::Length)?;
                let count = match count {
                    Count::One => 1,
                    Count::Param(at) => number(at)?,
                    Count::Bytes(at) => {
                        let bytes = number(at)?;
                        let count = bytes.checked_div(wide).filter(|count| count.checked_mul(wide) == Some(bytes)).ok_or(Lost::Length)?;
                        lengths.push((at, count.checked_mul(narrow).ok_or(Lost::Length)?));
                        count
                    }
                };
                if count.checked_mul(wide).is_none_or(|bytes| bytes > MAX_COPY) {
                    return Err(Lost::Length);
                }
                Arg::Copy(Copy { at: narrow_word(Kind::Pointer, *value)?, kind: to, count, direction })
            }
        });
    }
    for (at, bytes) in lengths {
        *lowered.get_mut(at).ok_or(Lost::Length)? = Arg::Word(u32::try_from(bytes).map_err(|_| Lost::Length)?);
    }
    Ok(lowered)
}

/// レジスタで渡る引数の数 (RCX・RDX・R8・R9。小数は同じ番の XMM0 から XMM3)。
pub const REGISTERS: usize = 4;

/// `function` の引数のうち、スタックに積まれる数。
///
/// # 契約
/// - 後: [`REGISTERS`] を超える引数の数 @test(sake-win64::call tests::values_come_from_registers_then_the_stack)
///
/// 篩型で絞らない: 引数の数はどの値でも (引くだけ)
#[must_use]
pub const fn spilled(function: &Function) -> usize {
    stacked(function.params.len())
}

/// `count` 個の引数のうち、スタックに積まれる数。
///
/// # 契約
/// - 後: [`REGISTERS`] を超える数 @test(sake-win64::call tests::values_come_from_registers_then_the_stack)
///
/// 篩型で絞らない: 数はどの値でも (引くだけ)
#[must_use]
pub const fn stacked(count: usize) -> usize {
    count.saturating_sub(REGISTERS)
}

/// x64 の呼び出しの引数の値を、前から順に集める。`integers` は RCX・RDX・R8・R9、`floats` は XMM0 から XMM3、`stack` はスタックに積まれた値。
///
/// # 契約
/// - 拒む: `stack` が [`spilled`] より短ければ `None`
/// - 後: 引数ごとに一つ。初めの四つは小数なら同じ番の XMM の下の 64 ビット、他は同じ番のレジスタ。五つ目からはスタックの値 @test(sake-win64::call tests::values_come_from_registers_then_the_stack)
///
/// 篩型で絞らない: 値はどれでも (並べるだけ)
#[must_use]
pub fn gather(function: &Function, integers: [u64; REGISTERS], floats: [u128; REGISTERS], stack: &[u64]) -> Option<Vec<u64>> {
    let registers = integers.into_iter().zip(floats).map(Some).chain(core::iter::repeat(None));
    let mut pushed = stack.iter().copied();
    function
        .params
        .iter()
        .zip(registers)
        .map(|(param, registers)| match (registers, param) {
            (Some((_, float)), Value::Single | Value::Double) => Some(sake_cpu::f80::low(float)),
            (Some((integer, _)), Value::Word | Value::Plain(_) | Value::Pointed(_)) => Some(integer),
            (None, _) => pushed.next(),
        })
        .collect()
}

/// 整数と番地の引数だけを持つ x64 の呼び出しの、`count` 個の引数の値。`integers` は RCX・RDX・R8・R9、`stack` はスタックに積まれた値。
///
/// # 契約
/// - 拒む: `stack` が足りなければ `None`
/// - 後: 全ての引数が整数の関数の [`gather`] と同じ値 @test(sake-win64::call tests::integer_arguments_are_gathered_like_any_other)
///
/// 篩型で絞らない: 値はどれでも (並べるだけ)
#[must_use]
pub fn integer_values(count: usize, integers: [u64; REGISTERS], stack: &[u64]) -> Option<Vec<u64>> {
    let values: Vec<u64> = integers.into_iter().chain(stack.iter().copied()).take(count).collect();
    (values.len() == count).then_some(values)
}

/// 64 ビットの引数の値を、32 ビットのスタックに置く語の並びにする (一つの値は二語、下の語が先)。
///
/// # 契約
/// - 後: [`Form::slots`] で元の値に戻る @test(sake-win64::call tests::slots_survive_the_flat_stack)
///
/// 篩型で絞らない: 値はどれでも (分けるだけ)
#[must_use]
pub fn slot_words(values: &[u64]) -> Vec<u32> {
    values.iter().flat_map(|value| value.to_le_bytes().as_chunks().0.iter().copied().map(u32::from_le_bytes).collect::<Vec<u32>>()).collect()
}

/// EDX:EAX の 64 ビットの値。
///
/// # 契約
/// - 後: 下の半分が EAX、上の半分が EDX @test(sake-win64::call tests::slots_survive_the_flat_stack)
///
/// 篩型で絞らない: 値はどれでも (つなぐだけ)
#[must_use]
pub fn joined(Returned { eax, edx }: Returned) -> u64 {
    u64::from(edx) << 32 | u64::from(eax)
}

/// 呼び出しの引数の語の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// 32 ビットの stdcall のスタックの語。
    Stdcall,
    /// 64 ビットの呼び出しの値を、一つにつき二語 ([`slot_words`])。
    Slots,
}

impl Form {
    /// この並べ方の語 `words` を、引数ごとの 64 ビットの値にして `out` の先頭に置く (呼び出しのたびに確保しない)。
    ///
    /// # 契約
    /// - 拒む: スロットで語の数が奇数か、値が `out` に入らなければ `None`
    /// - 後: stdcall は語を 0 で伸ばした値、スロットは二語ごとの値 ([`slot_words`] の逆) @test(sake-win64::call tests::slots_survive_the_flat_stack)
    /// - 変える: out
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどれでも (並べるだけ)
    pub fn slots<'a>(self, words: &[u32], out: &'a mut [u64]) -> Option<&'a [u64]> {
        match self {
            Form::Stdcall => {
                let used = out.get_mut(..words.len())?;
                for (to, from) in used.iter_mut().zip(words) {
                    *to = u64::from(*from);
                }
                Some(used)
            }
            Form::Slots => {
                let (pairs, []) = words.as_chunks::<2>() else { return None };
                let used = out.get_mut(..pairs.len())?;
                for (to, &[low, high]) in used.iter_mut().zip(pairs) {
                    *to = joined(Returned { eax: low, edx: high });
                }
                Some(used)
            }
        }
    }

    /// stdcall で `args` 語を捨てる関数を、この並べ方で呼ぶときの語の数。
    ///
    /// # 契約
    /// - 後: stdcall なら `args`、スロットなら引数ごとに二語 @test(sake-win64::call tests::slots_survive_the_flat_stack)
    ///
    /// 篩型で絞らない: 数はどの値でも (掛けるだけ)
    #[must_use]
    pub const fn words(self, args: u8) -> u8 {
        match self {
            Form::Stdcall => args,
            Form::Slots => args.saturating_mul(2),
        }
    }
}

/// 手続きを呼ぶ前のスタックと、戻り先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 呼ぶ前の RSP。
    pub rsp: u64,
    /// 戻り先の番地。
    pub back: u64,
}

/// 32 ビットの関数の答えのレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Returned {
    /// EAX。
    pub eax: u32,
    /// EDX (8 バイトの値の上の半分)。
    pub edx: u32,
}

/// 手続きに入ったときのスタック: 戻り先、レジスタの引数の置き場 (32 バイト)、五つ目からの引数。戻り先を積む前の RSP は 16 の倍数。
///
/// # 契約
/// - 後: 入ったときの RSP と、そこから上へ書く語。RSP は 16 の倍数より 8 小さい @test(sake-win64::call tests::the_frame_of_a_callback_is_aligned_and_keeps_the_spilled_arguments)
///
/// 篩型で絞らない: 番地はどの値でも (書けなければ書くときに断る)
#[must_use]
pub fn entry_frame(entry: Entry, args: &[u64]) -> (u64, Vec<u64>) {
    let Entry { rsp, back } = entry;
    let mut words = vec![back];
    words.extend([0; REGISTERS]);
    words.extend(args.iter().skip(REGISTERS));
    let bytes = words.iter().skip(1).fold(0u64, |bytes, _| bytes.wrapping_add(8));
    ((rsp.wrapping_sub(bytes) & !15).wrapping_sub(8), words)
}

/// 出力の構造体を書いたと分かる答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// 出力の構造体は無い。
    Nothing,
    /// いつも書く。
    Always,
    /// 答えが 0 でないとき。
    NonZero,
    /// 答えが 0 のとき。
    Zero,
    /// 答えが -1 でないとき (GetMessage は WM_QUIT の 0 でも書く)。
    NotMinusOne,
}

impl Written {
    /// 32 ビットの関数の答え `eax` のとき、出力を書いたか。
    ///
    /// # 契約
    /// - 後: 上の種類の通り @test(sake-win64::call tests::outputs_are_copied_back_only_when_written)
    ///
    /// 篩型で絞らない: 答えはどの値でも (比べるだけ)
    #[must_use]
    pub const fn applies(self, eax: u32) -> bool {
        match self {
            Written::Nothing => false,
            Written::Always => true,
            Written::NonZero => eax != 0,
            Written::Zero => eax == 0,
            Written::NotMinusOne => eax != u32::MAX,
        }
    }
}

/// 32 ビットの関数の答え (EAX と EDX) を、RAX の値にする。
///
/// # 契約
/// - 拒む: 答えが無いか、小数か、形の変わる値を指す番地なら `None` @test(sake-win64::call tests::answers_are_widened)
/// - 後: 4 バイトまでの整数は上を 0 にし、8 バイトの値は EDX が上、大きさの -1 は幅いっぱいの -1、他は [`widen_word`] @test(sake-win64::call tests::answers_are_widened)
///
/// 篩型で絞らない: 値はどれでも (幅を広げるだけ)
#[must_use]
pub fn answer(value: Option<Value>, returned: Returned) -> Option<u64> {
    let Returned { eax, edx } = returned;
    match value? {
        Value::Word => Some(u64::from(eax)),
        Value::Plain(Kind::Same(8)) => Some(u64::from(edx) << 32 | u64::from(eax)),
        // 大きさの答えの -1 は失敗の印 (HeapSize)。32 ビットの大きさには無い値なので、幅いっぱいの -1 にする。
        Value::Plain(Kind::Unsigned) => Some(if eax == u32::MAX { u64::MAX } else { u64::from(eax) }),
        Value::Plain(kind) => Some(widen_word(kind, eax)),
        Value::Single | Value::Double | Value::Pointed(_) => None,
    }
}

impl Copy {
    /// 32 ビットと 64 ビットの長さ (バイト)。
    ///
    /// # 契約
    /// - 拒む: 表に無い構造体なら [`Lost::Length`]
    /// - 後: 一つの大きさと数の積 @test(sake-win64::call tests::copies_follow_the_count)
    ///
    /// 篩型で絞らない: 長さは表の値のまま
    pub fn lengths(&self) -> Result<(usize, usize), Lost> {
        let (narrow, wide) = self.kind.sizes().ok_or(Lost::Length)?;
        Ok((narrow.checked_mul(self.count).ok_or(Lost::Length)?, wide.checked_mul(self.count).ok_or(Lost::Length)?))
    }

    /// 関数へ渡す写し。`wide` は番地にある 64 ビットの形の並び。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、写せない値があれば [`Lost`] @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    /// - 後: 32 ビットの形の並び。書くだけの関数へは 0 (番地の先はまだ値でない) @test(sake-win64::call tests::copies_come_back)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ断る)
    pub fn narrowed(&self, wide: &[u8]) -> Result<Vec<u8>, Lost> {
        let (narrow_len, wide_len) = self.lengths()?;
        if wide.len() != wide_len {
            return Err(Lost::Length);
        }
        if self.direction == Direction::Write || self.count == 0 {
            return Ok(vec![0; narrow_len]);
        }
        let mut out = Vec::new();
        for one in wide.chunks_exact(wide_len.checked_div(self.count).ok_or(Lost::Length)?) {
            out.extend(self.kind.narrowed(one)?);
        }
        Ok(out)
    }

    /// 関数が書いた写し `narrow` を、番地にあった 64 ビットの形の並び `wide` へ戻す。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、写せない値があれば [`Lost`] @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    /// - 後: 欄は広げた値、欄の間は変えない @test(sake-win64::call tests::copies_come_back)
    /// - 変える: wide
    /// - 失敗: 変えうる wide — 写せない値の前は写してある @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ断る)
    #[flux_rs::spec(fn(&Copy, &[u8], &mut [u8]) -> Result<(), Lost>)]
    pub fn widened(&self, narrow: &[u8], wide: &mut [u8]) -> Result<(), Lost> {
        if self.lengths()? != (narrow.len(), wide.len()) {
            return Err(Lost::Length);
        }
        if self.count == 0 {
            return Ok(());
        }
        let sizes = self.kind.sizes().ok_or(Lost::Length)?;
        for (index, from) in narrow.chunks_exact(sizes.0).enumerate() {
            let start = index.saturating_mul(sizes.1);
            self.kind.widened(from, wide.get_mut(start..start.saturating_add(sizes.1)).ok_or(Lost::Length)?)?;
        }
        Ok(())
    }
}
