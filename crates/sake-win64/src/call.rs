//! 64 ビットの呼び出しの引数と答えを、32 ビットのスタックとレジスタに写す計算。どこを読み書きするかだけを答え、メモリには触れない (読み書きは
//! 呼ぶ側が行う)。

mod arity;
pub use arity::{Arity, listed_at};

use crate::types::{Kind, Value, widen_word};

/// レジスタで渡る引数の数 (RCX・RDX・R8・R9。小数は同じ番の XMM0 から XMM3)。
pub const REGISTERS: usize = 4;

/// `count` 個の引数のうち、スタックに積まれる数。
///
/// # 契約
/// - 後: [`REGISTERS`] を超える数 @test(sake-win64::call tests::integer_arguments_come_from_registers_then_the_stack)
#[must_use]
pub const fn stacked(count: usize) -> usize {
    count.saturating_sub(REGISTERS)
}

/// 整数と番地の引数だけを持つ x64 の呼び出しの、`count` 個の引数の値。`integers` は RCX・RDX・R8・R9、`stack` はスタックに積まれた値。
///
/// # 契約
/// - 拒む: `stack` が足りなければ `None`
/// - 後: 初めの四つはレジスタ、五つ目からはスタックの値 @test(sake-win64::call tests::integer_arguments_come_from_registers_then_the_stack)
#[must_use]
pub fn integer_values(count: usize, integers: [u64; REGISTERS], stack: &[u64]) -> Option<Vec<u64>> {
    let values: Vec<u64> = integers.into_iter().chain(stack.iter().copied()).take(count).collect();
    (values.len() == count).then_some(values)
}

/// 64 ビットの引数の値を、32 ビットのスタックに置く語の並びにする (一つの値は二語、下の語が先)。
///
/// # 契約
/// - 後: [`Form::slots`] で元の値に戻る @test(sake-win64::call tests::slots_survive_the_flat_stack)
#[must_use]
pub fn slot_words(values: &[u64]) -> Vec<u32> {
    values.iter().flat_map(|value| value.to_le_bytes().as_chunks().0.iter().copied().map(u32::from_le_bytes).collect::<Vec<u32>>()).collect()
}

/// EDX:EAX の 64 ビットの値。
///
/// # 契約
/// - 後: 下の半分が EAX、上の半分が EDX @test(sake-win64::call tests::slots_survive_the_flat_stack)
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
#[must_use]
pub fn entry_frame(entry: Entry, args: &[u64]) -> (u64, Vec<u64>) {
    let Entry { rsp, back } = entry;
    let mut words = vec![back];
    words.extend([0; REGISTERS]);
    words.extend(args.iter().skip(REGISTERS));
    let bytes = words.iter().skip(1).fold(0u64, |bytes, _| bytes.wrapping_add(8));
    ((rsp.wrapping_sub(bytes) & !15).wrapping_sub(8), words)
}

/// 長さ `length` の写しを `top` の下の 16 の倍数の番地に置くときの番地。置けなければ `None`。
///
/// # 契約
/// - 後: 番地は 16 の倍数で、写しの終わりは `top` 以下 @test(sake-win64::call tests::a_copy_fits_below_the_top)
#[must_use]
pub fn copy_below(top: u64, length: usize) -> Option<u64> {
    Some(top.checked_sub(u64::try_from(length).ok()?)? & !15)
}

/// 見張りの構造体を置く場所と中身の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Observing {
    /// 置く所の上の番地。
    pub top: u64,
    /// 手続きの引数 (hwnd・message・wParam・lParam)。
    pub arguments: [u64; 4],
}

/// 手続きの前の見張り (WH_CALLWNDPROC) に渡す構造体 (CWPSTRUCT: lParam・wParam・message・hwnd) を、手続きの引数
/// (hwnd・message・wParam・lParam) から作り、`top` の下の 16 の倍数の番地に置く。番地と中身を返す。置けなければ `None`。
///
/// # 契約
/// - 後: 番地は 16 の倍数で、中身の終わりは `top` 以下。message の上の 32 ビットは 0 @test(sake-win64::call tests::an_observed_block_reverses_the_arguments_below_the_top)
#[must_use]
pub fn observed(Observing { top, arguments: [hwnd, message, wparam, lparam] }: Observing) -> Option<(u64, [u64; 4])> {
    let at = top.checked_sub(32)? & !15;
    Some((at, [lparam, wparam, message & u64::from(u32::MAX), hwnd]))
}

/// 32 ビットの関数の答え (EAX と EDX) を、RAX の値にする。
///
/// # 契約
/// - 拒む: 答えが無いか、小数か、形の変わる値を指す番地なら `None` @test(sake-win64::call tests::answers_are_widened)
/// - 後: 4 バイトまでの整数は上を 0 にし、8 バイトの値は EDX が上、大きさの -1 は幅いっぱいの -1、他は [`widen_word`] @test(sake-win64::call tests::answers_are_widened)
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
