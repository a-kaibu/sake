//! 関数 `run` の本体を頭の後に足して module にする (局所変数の宣言と code section)。

use crate::body::{Body, unsigned, unsigned_len};
use crate::head::Head;

/// 関数 `run` の本体 `body` (局所変数は引数 0 の後に i64 を一つ、i32 を `i32_locals` 個) を頭 `head`
/// の後に足して module を作る。
///
/// # 契約
/// - 後: 頭 `head` の後に、関数 `run` (局所変数は i64 を一つと i32 を `i32_locals` 個、本体 `body`) の code section を足した module @test(a_block_module_is_the_head_and_a_code_section_like_wasm_encoder)
///
/// 篩型で絞らない: 個数はどの値でも (module のバイト列を作るだけ)
#[flux_rs::spec(fn(&Head, &Body, u32) -> Vec<u8>)]
pub(crate) fn wrap(head: &Head, body: &Body, i32_locals: u32) -> Vec<u8> {
    wrap_with(head.bytes(), body, i32_locals, false, (0, 0), (0, 0))
}

/// [`wrap`] と同じ。`floats` なら i32 の局所変数の後に f64 を [`FLOAT_LOCALS`] 個、f32 を [`FLOAT_LOCALS`] 個置く
/// (最適化の段の SSE の計算の作業用)。その後に i64 を `halves` 個 (最適化の段の XMM の半分)、v128 を `vectors` 個
/// (パックの計算の XMM の写しと作業用) 置き、さらに i64 を `wides` 個、f64 を `reals` 個 (最適化の段の x87) 置く。
///
/// # 契約
/// - 後: wrap と同じ module。`floats` なら i32 の局所変数の後に f64 と f32 を FLOAT_LOCALS 個ずつ、その後に i64 を halves 個、v128 を vectors 個、i64 を wides 個、f64 を reals 個宣言する @test(optimized_blocks_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 個数はどの値でも (module のバイト列を作るだけ)
#[flux_rs::spec(fn(&[u8], &Body, u32, bool, (u32, u32), (u32, u32)) -> Vec<u8>)]
pub(crate) fn wrap_with(head: &[u8], body: &Body, i32_locals: u32, floats: bool, (halves, vectors): (u32, u32), (wides, reals): (u32, u32)) -> Vec<u8> {
    let compact = body.compact_i32_locals(i32_locals);
    let (code, i32_locals) = compact.as_ref().map_or((body.bytes(), i32_locals), |(bytes, count)| (bytes.as_ref(), *count));
    let code_len = u64::try_from(code.len()).unwrap_or(u64::MAX);
    // 局所変数の宣言: 二組 (i64 を一つ、i32 を i32_locals 個)、floats なら二組 (f64 と f32 を FLOAT_LOCALS 個ずつ)、
    // halves があれば一組 (i64 を halves 個)、vectors があれば一組 (v128 を vectors 個)。
    let groups: u64 = 2u64.saturating_add(if floats { 2 } else { 0 }).saturating_add(u64::from(halves > 0)).saturating_add(u64::from(vectors > 0)).saturating_add(u64::from(wides > 0)).saturating_add(u64::from(reals > 0));
    let float_len = if floats { 4 } else { 0 };
    let group_len = |count: u32| if count > 0 { unsigned_len(u64::from(count)).saturating_add(1) } else { 0 };
    let locals_len = 4u64.saturating_add(unsigned_len(u64::from(i32_locals))).saturating_add(float_len).saturating_add(group_len(halves)).saturating_add(group_len(vectors)).saturating_add(group_len(wides)).saturating_add(group_len(reals));
    let function_len = locals_len.saturating_add(code_len);
    let section_len = 1u64.saturating_add(unsigned_len(function_len)).saturating_add(function_len);
    let total = u64::try_from(head.len()).unwrap_or(u64::MAX).saturating_add(6).saturating_add(section_len);
    let mut module = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    module.extend_from_slice(head);
    module.push(CODE_SECTION);
    unsigned(&mut module, section_len);
    unsigned(&mut module, 1);
    unsigned(&mut module, function_len);
    unsigned(&mut module, groups);
    unsigned(&mut module, 1);
    module.push(I64_TYPE);
    unsigned(&mut module, u64::from(i32_locals));
    module.push(I32_TYPE);
    if floats {
        unsigned(&mut module, u64::from(FLOAT_LOCALS));
        module.push(F64_TYPE);
        unsigned(&mut module, u64::from(FLOAT_LOCALS));
        module.push(F32_TYPE);
    }
    if halves > 0 {
        unsigned(&mut module, u64::from(halves));
        module.push(I64_TYPE);
    }
    if vectors > 0 {
        unsigned(&mut module, u64::from(vectors));
        module.push(V128_TYPE);
    }
    if wides > 0 {
        unsigned(&mut module, u64::from(wides));
        module.push(I64_TYPE);
    }
    if reals > 0 {
        unsigned(&mut module, u64::from(reals));
        module.push(F64_TYPE);
    }
    module.extend_from_slice(code);
    module
}

/// SSE の計算の作業用の局所変数の数 (f64・f32 それぞれ): 一つ目・二つ目のオペランドと結果。
pub(crate) const FLOAT_LOCALS: u32 = 3;
const _: () = assert!(FLOAT_LOCALS < 128, "宣言の数は 1 バイトの LEB128");

/// code section の番号。
const CODE_SECTION: u8 = 10;
/// 値の型 i64 と i32 の符号。
const I64_TYPE: u8 = 0x7E;
const I32_TYPE: u8 = 0x7F;
/// 値の型 f32 と f64 の符号。
const F32_TYPE: u8 = 0x7D;
const F64_TYPE: u8 = 0x7C;
/// 値の型 v128 の符号。
const V128_TYPE: u8 = 0x7B;
