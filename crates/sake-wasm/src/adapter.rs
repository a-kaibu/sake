//! 受け口の module: ブロックの import (複数の i32 の結果) を、ホストの Wasm が export する
//! 単一の結果の関数に繋ぐ。
//!
//! ホストが Rust を Wasm にしたもの (sake_node.wasm) なら、その export は結果を一つしか返せない。
//! ブロックの import をホストの言語 (JavaScript) で受けると、演算とメモリのアクセスのたびに
//! 言語の境を二度越える。受け口の module は、ブロックの import と同じ型の関数を export し、
//! 中でホストの export を直に呼んで、結果を一つの i64 に詰めたもの ([`pack`]) からほどく。
//! Wasm から Wasm への呼び出しだけになる。
//!
//! 受け口の import ([`HOST_IMPORTS`] の順):
//!
//! - `sake.jit_<演算の名前>(引数…) -> i64` ([`host_name`]): 演算ごとの口。演算の import と同じ数の
//!   引数を受け、結果の一語目 ([`pack`]) を返す。約束に合わない呼び出しなら負。演算の番号で振り分ける
//!   汎用の口を通らない (呼び出し境界の特殊化)。
//! - `sake.jit_high() -> i64`: 直前の演算の結果の二語目 (二語の演算、掛け算と割り算だけが呼ぶ)。
//! - `sake.jit_float(op, control, a, a の符号と指数, b, b の符号と指数) -> i64`: 80 ビットの値の x87 の計算
//!   ([`crate::float`]) の値。残り ([`crate::float::Answer::meta`]) は `jit_high` が返す。
//! - `sake.jit_load(addr, len) -> i64`: `len` が 1・2・4 の読み出し。値 (下位 32 ビット)、
//!   失敗なら 1 << 32、約束に合わない呼び出しなら負。
//! - `sake.jit_store(addr, len, value, running) -> i32`: `len` が 1・2・4 の書き込み。`running` は
//!   状態の記憶の [`RUNNING`] (書いたブロックの先頭。つないだブロックへ移った後でも、その書き込みを
//!   照らすブロックが分かる)。[`Stored`] の番号、約束に合わない呼び出しなら負。
//! - `env.load_block(addr, len) -> i32`・`env.store_block(addr, len) -> i32`: それ以外の長さの
//!   読み書き。ブロックの import の `load`・`store` と同じ約束で、受け渡しの領域を使う (書き込みの
//!   [`RUNNING`] はホストが状態の記憶から読む)。
//! - 記憶 `env.state`: ブロックと同じ状態の記憶。読み出した値は受け渡しの領域へ書き、書き込む
//!   値はそこから読む。
//!
//! 約束に合わない答え (負) を受けたら、受け口は trap する。
//!
//! [`Stored`]: crate::abi::Stored

use wasm_encoder::{
    BlockType, CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, Instruction,
    MemArg, Module, TypeSection, ValType,
};

use crate::abi::{Import, RUNNING, SCRATCH};
use crate::helpers;

/// 受け口が import する、演算でない関数の名前 (module の名前、関数の名前)。関数の番号の順。演算の口
/// ([`host_name`]) はこの後に [`ARITH`] の順に並ぶ。
pub const HOST_IMPORTS: [(&str, &str); 6] =
    [("sake", "jit_load"), ("sake", "jit_store"), ("env", "load_block"), ("env", "store_block"), ("sake", "jit_high"), ("sake", "jit_float")];

const LOAD: u32 = 0;
const STORE: u32 = 1;
const LOAD_BLOCK: u32 = 2;
const STORE_BLOCK: u32 = 3;
const HIGH: u32 = 4;
const FLOAT: u32 = 5;

/// 演算の import (メモリのアクセスでないもの)。受け口はこの順に演算の口を import する
/// (Import::ALL からメモリのアクセスを除いた全てと同じ順であることは tests/adapter.rs が確かめる)。
pub const ARITH: [Import; 15] = [
    Import::Add,
    Import::Sub,
    Import::Logic,
    Import::Inc,
    Import::Dec,
    Import::Neg,
    Import::Shift,
    Import::DoubleShift,
    Import::MulDiv,
    Import::ImulTruncating,
    Import::BitScan,
    Import::BitTest,
    Import::Cond,
    Import::Popped,
    Import::Pushed,
];

/// 演算 `import` の口の名前 (`jit_` と演算の import の名前)。
///
/// # 契約
/// - 後: 演算 `import` の口の名前 (`jit_` と import の名前) @test(exports_every_import_with_its_type)
#[must_use]
pub fn host_name(import: Import) -> String {
    ["jit_", import.name()].concat()
}

/// 演算 `import` の口の、受け口の中の関数の番号。演算でなければ `None`。
///
/// # 契約
/// - 拒む: 演算でない (メモリのアクセスの) import なら `None`
/// - 後: 演算 `import` の口の、受け口の中の関数の番号 (演算でない口の後に ARITH の順)
///
/// 篩型で絞らない: 番号は並びの位置 (探索を辿るので絞らない)
#[flux_rs::spec(fn(Import) -> Option<u32>)]
fn arith_function(import: Import) -> Option<u32> {
    let at = ARITH.iter().position(|arith| *arith == import)?;
    u32::try_from(HOST_IMPORTS.len().checked_add(at)?).ok()
}

/// 一つの結果を、詰めた語 `word` の `shift` ビット目から `bits` ビットに置く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// 語の番号 (0 か 1)。
    pub word: u32,
    /// 置く位置。
    pub shift: u32,
    /// 幅。
    pub bits: u32,
}

/// # 契約
/// - 後: 語 `word` の `shift` ビット目からの `bits` ビットの置き場
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32, u32, u32) -> Field)]
const fn f(word: u32, shift: u32, bits: u32) -> Field {
    Field { word, shift, bits }
}

/// 結果, 変えるフラグ, フラグの値。
const UPDATE: [Field; 3] = [f(0, 0, 32), f(0, 32, 12), f(0, 44, 12)];
/// 見つけたか, 位置, 変えるフラグ, フラグの値。
const BIT_SCAN: [Field; 4] = [f(0, 56, 1), f(0, 0, 32), f(0, 32, 12), f(0, 44, 12)];
/// 変えるフラグ, フラグの値。
const BIT_TEST: [Field; 2] = [f(0, 32, 12), f(0, 44, 12)];
/// 割り算の結果の番号, 下位, 上位, 変えるフラグ, フラグの値。
const MUL_DIV: [Field; 5] = [f(1, 32, 2), f(0, 0, 32), f(1, 0, 32), f(0, 32, 12), f(0, 44, 12)];
/// 値一つ。
const SINGLE: [Field; 1] = [f(0, 0, 32)];

/// 演算の import の結果の置き方 (結果の順)。メモリのアクセスは空。
///
/// # 契約
/// - 後: 演算 `import` の結果の置き場 (結果の順)。メモリのアクセスは空。どの置き場も語の 63 ビット目を使わない @test(every_result_fits_its_field)
#[must_use]
///
/// 篩型で絞らない: 決まった並びを返すだけ (長さは型に出ない)
#[flux_rs::spec(fn(Import) -> &[Field])]
pub const fn fields(import: Import) -> &'static [Field] {
    match import {
        Import::Load | Import::Store => &[],
        Import::Add
        | Import::Sub
        | Import::Logic
        | Import::Inc
        | Import::Dec
        | Import::Neg
        | Import::Shift
        | Import::DoubleShift
        | Import::ImulTruncating => &UPDATE,
        Import::MulDiv => &MUL_DIV,
        Import::BitScan => &BIT_SCAN,
        Import::BitTest => &BIT_TEST,
        Import::Cond | Import::Popped | Import::Pushed => &SINGLE,
    }
}

/// 語の数。
///
/// # 契約
/// - 後: 演算 `import` の結果が使う語の数 (メモリのアクセスは 0)
///
/// 篩型で絞らない: 欄の数は並びで決まる (数えを辿るので絞らない)
#[flux_rs::spec(fn(Import) -> u32)]
fn words(import: Import) -> u32 {
    fields(import).iter().map(|field| field.word.saturating_add(1)).max().unwrap_or(0)
}

/// 結果 `results` (`fields` の順) の語 `word`。どれかの結果が幅に収まらないなら None。
///
/// # 契約
/// - 拒む: 結果の数が置き場の数と違うか、どれかの結果が幅に収まらないか、詰めた語が負なら `None`
/// - 後: 結果 `results` のうち語 `word` に置くものを詰めた語 (0 以上) @test(every_result_fits_its_field) @test(arith_matches_helpers)
#[must_use]
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(Import, &[i32], u32) -> Option<i64>)]
pub fn pack(import: Import, results: &[i32], word: u32) -> Option<i64> {
    let layout = fields(import);
    if layout.len() != results.len() {
        return None;
    }
    let mut packed: u64 = 0;
    for (field, value) in layout.iter().zip(results) {
        let value = u64::from(value.cast_unsigned());
        if field.bits < 32 && value.checked_shr(field.bits).unwrap_or(0) != 0 {
            return None;
        }
        if field.word == word {
            packed |= value.checked_shl(field.shift)?;
        }
    }
    let packed = packed.cast_signed();
    // 負は約束に合わない呼び出しの印なので、最上位のビットは使わない。
    (packed >= 0).then_some(packed)
}

/// 語の数の上限。
pub const MAX_WORDS: usize = 2;

/// 演算 `import` を引数 `args` (`import` の引数の数) で一度呼び、全ての語。約束に合わない呼び出し
/// (演算でない、引数の数が違う、結果が欄に収まらない) なら全て -1。
///
/// # 契約
/// - 後: 演算 `import` を引数 `args` で一度だけ計算した全ての語。演算でない、引数の数が違う、計算が失敗する、結果が置き場に収まらないなら全て -1 @test(arith_matches_helpers) @test(answer_refuses_other_arities) @test(each_arith_call_through_the_adapter_computes_once)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(Import, &[i32]) -> [i64; _])]
pub fn answer(import: Import, args: &[i32]) -> [i64; MAX_WORDS] {
    let failed = [-1; MAX_WORDS];
    let (params, results) = import.arity();
    if args.len() != usize::from(params) || fields(import).is_empty() {
        return failed;
    }
    let mut out = [0i32; helpers::MAX_RESULTS];
    let Some(out) = out.get_mut(..usize::from(results)) else { return failed };
    let count = usize::try_from(words(import)).unwrap_or(usize::MAX);
    if count > MAX_WORDS || helpers::call(import, args, out).is_err() {
        return failed;
    }
    let mut packed = failed;
    for (word, slot) in (0u32..).zip(packed.iter_mut()).take(count) {
        *slot = pack(import, out, word).unwrap_or(-1);
    }
    packed
}

/// # 契約
/// - 後: 受け渡しの領域の先頭への、揃え `align` の記憶の番地
///
/// 篩型で絞らない: 位置はどの値でも (即値へ写すだけ)
#[flux_rs::spec(fn(u32) -> MemArg)]
fn scratch(align: u32) -> MemArg {
    crate::emit::at(SCRATCH, align)
}

/// スタックの上の値が負なら trap する (値は残す)。`local` は同じ型の局所変数。
///
/// # 契約
/// - 後: スタックの上の値 (`wide` なら i64) を局所変数 `local` に置き、負なら trap し、値を積み直す命令を書く
/// - 変える: body
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Function, u32, bool) -> ())]
fn trap_if_negative(body: &mut Function, local: u32, wide: bool) {
    body.instruction(&Instruction::LocalTee(local));
    if wide {
        body.instruction(&Instruction::I64Const(0));
        body.instruction(&Instruction::I64LtS);
    } else {
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::I32LtS);
    }
    body.instruction(&Instruction::If(BlockType::Empty));
    body.instruction(&Instruction::Unreachable);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::LocalGet(local));
}

/// 引数 1 (`len`) が `len` と等しいか。
///
/// # 契約
/// - 後: 引数 1 (`len`) が `len` と等しいか (i32 の 0 か 1) を積む命令を書く
/// - 変える: body
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Function, i32) -> ())]
fn len_is(body: &mut Function, len: i32) {
    body.instruction(&Instruction::LocalGet(1));
    body.instruction(&Instruction::I32Const(len));
    body.instruction(&Instruction::I32Eq);
}

/// `len` が 1・2・4 か。
///
/// # 契約
/// - 後: `len` が 1・2・4 か (i32 の 0 か 1) を積む命令を書く
/// - 変える: body
fn word_sized(body: &mut Function) {
    len_is(body, 1);
    len_is(body, 2);
    body.instruction(&Instruction::I32Or);
    len_is(body, 4);
    body.instruction(&Instruction::I32Or);
}

/// `len` が 1・2・4 なら入る `if` を開き、`addr`・`len` を積む ([`otherwise_block`] が閉じる)。
///
/// # 契約
/// - 後: `len` が 1・2・4 なら入る i32 の `if` を開き、`addr`・`len` を積む命令を書く (otherwise_block が閉じる)
/// - 変える: body
fn word_path(body: &mut Function) {
    word_sized(body);
    body.instruction(&Instruction::If(BlockType::Result(ValType::I32)));
    body.instruction(&Instruction::LocalGet(0));
    body.instruction(&Instruction::LocalGet(1));
}

/// 1・2・4 バイトでない長さの道: `call(addr, len)` の答えを局所変数 `local` に置き、負なら止める。
/// 1・2・4 バイトの道の `if` を閉じる。
///
/// # 契約
/// - 前: word_path が開いた `if` の中 @caller
/// - 後: 1・2・4 バイトでない道で `call(addr, len)` を呼んで `if` を閉じ、答えを局所変数 `local` に置いて負なら trap する命令を書く
/// - 変える: body
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Function, u32, u32) -> ())]
fn otherwise_block(body: &mut Function, call: u32, local: u32) {
    body.instruction(&Instruction::Else);
    body.instruction(&Instruction::LocalGet(0));
    body.instruction(&Instruction::LocalGet(1));
    body.instruction(&Instruction::Call(call));
    body.instruction(&Instruction::End);
    trap_if_negative(body, local, false);
}

/// `load(addr, len) -> status`。局所変数 2 は jit_load の答え (i64)。
///
/// # 契約
/// - 後: `load(addr, len) -> status` の本体: 1・2・4 バイトは jit_load の答えを受け渡しの領域へ置き、他の長さは load_block を呼ぶ。約束に合わない答えは trap @test(memory_matches_ram)
/// - 変える: body
fn load(body: &mut Function) {
    word_path(body);
    body.instruction(&Instruction::Call(LOAD));
    trap_if_negative(body, 2, true);
    body.instruction(&Instruction::I64Const(32));
    body.instruction(&Instruction::I64ShrU);
    body.instruction(&Instruction::I32WrapI64);
    body.instruction(&Instruction::If(BlockType::Result(ValType::I32)));
    body.instruction(&Instruction::I32Const(1));
    body.instruction(&Instruction::Else);
    for (len, store) in [(1, Instruction::I32Store8(scratch(0))), (2, Instruction::I32Store16(scratch(1)))] {
        len_is(body, len);
        body.instruction(&Instruction::If(BlockType::Empty));
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::LocalGet(2));
        body.instruction(&Instruction::I32WrapI64);
        body.instruction(&store);
        body.instruction(&Instruction::Else);
    }
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::LocalGet(2));
    body.instruction(&Instruction::I32WrapI64);
    body.instruction(&Instruction::I32Store(scratch(2)));
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::End);
    otherwise_block(body, LOAD_BLOCK, 3);
}

/// `store(addr, len) -> status`。局所変数 2 は jit_store の答え (i32)。
///
/// # 契約
/// - 後: `store(addr, len) -> status` の本体: 1・2・4 バイトは受け渡しの領域の値と RUNNING で jit_store を呼び、他の長さは store_block を呼ぶ。約束に合わない答えは trap @test(memory_matches_ram)
/// - 変える: body
fn store(body: &mut Function) {
    word_path(body);
    for (len, load) in [(1, Instruction::I32Load8U(scratch(0))), (2, Instruction::I32Load16U(scratch(1)))] {
        len_is(body, len);
        body.instruction(&Instruction::If(BlockType::Result(ValType::I32)));
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&load);
        body.instruction(&Instruction::Else);
    }
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Load(scratch(2)));
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Load(crate::emit::at(RUNNING, 2)));
    body.instruction(&Instruction::Call(STORE));
    otherwise_block(body, STORE_BLOCK, 2);
}

/// 演算の import: 演算の口を引数のまま呼び、二語の演算なら二語目も受ける。引数の後の局所変数は
/// 語 (i64) が二つ。
///
/// # 契約
/// - 前: `import` は演算の import @caller
/// - 後: 演算の口を引数のまま呼び、二語の演算なら jit_high も受け、負なら trap し、置き場ごとに結果を取り出して積む命令を書く @test(arith_matches_helpers)
/// - 変える: body
fn arith(body: &mut Function, import: Import) {
    let (params, _) = import.arity();
    let params = u32::from(params);
    for at in 0..params {
        body.instruction(&Instruction::LocalGet(at));
    }
    // 演算の口の無い import はここへ来ない (module が演算の import にだけ使う)。
    body.instruction(&arith_function(import).map_or(Instruction::Unreachable, Instruction::Call));
    trap_if_negative(body, params, true);
    body.instruction(&Instruction::Drop);
    if words(import) > 1 {
        body.instruction(&Instruction::Call(HIGH));
        trap_if_negative(body, params.saturating_add(1), true);
        body.instruction(&Instruction::Drop);
    }
    for field in fields(import) {
        body.instruction(&Instruction::LocalGet(params.saturating_add(field.word)));
        body.instruction(&Instruction::I64Const(i64::from(field.shift)));
        body.instruction(&Instruction::I64ShrU);
        body.instruction(&Instruction::I32WrapI64);
        if field.bits < 32 {
            let mask = 1u32.checked_shl(field.bits).unwrap_or(0).wrapping_sub(1);
            body.instruction(&Instruction::I32Const(mask.cast_signed()));
            body.instruction(&Instruction::I32And);
        }
    }
}

/// 受け口の module。ブロックの import と同じ名前・型の関数を、[`Import::ALL`] の順に export する。
///
/// # 契約
/// - 後: 受け口の module: ブロックの import と同じ名前・型の関数を Import::ALL の順に、その後に `float` を export し、ホストの口 (HOST_IMPORTS と演算の口) を import する @test(exports_every_import_with_its_type) @test(arith_lists_every_operation_in_order)
#[must_use]
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
#[flux_rs::spec(fn() -> Vec<u8>)]
pub fn module() -> Vec<u8> {
    let mut types = TypeSection::new();
    let host_types: [(&[ValType], &[ValType]); 6] = [
        (&[ValType::I32; 2], &[ValType::I64]),
        (&[ValType::I32; 4], &[ValType::I32]),
        (&[ValType::I32; 2], &[ValType::I32]),
        (&[ValType::I32; 2], &[ValType::I32]),
        (&[], &[ValType::I64]),
        (&crate::float::PARAMS, &[ValType::I64]),
    ];
    let mut imports = ImportSection::new();
    let mut ty = 0u32;
    for ((module, name), (params, results)) in HOST_IMPORTS.iter().zip(host_types) {
        types.ty().function(params.iter().copied(), results.iter().copied());
        imports.import(module, name, EntityType::Function(ty));
        ty = ty.saturating_add(1);
    }
    for import in ARITH {
        let (params, _) = import.arity();
        types.ty().function(vec![ValType::I32; usize::from(params)], [ValType::I64]);
        imports.import("sake", &host_name(import), EntityType::Function(ty));
        ty = ty.saturating_add(1);
    }
    imports.import("env", "state", EntityType::Memory(crate::emit::SHARED_MEMORY));
    let mut functions = FunctionSection::new();
    let mut exports = ExportSection::new();
    let mut code = CodeSection::new();
    let imported = u32::try_from(HOST_IMPORTS.len().saturating_add(ARITH.len())).unwrap_or(0);
    let mut last = 0u32;
    for (index, import) in (0u32..).zip(Import::ALL) {
        last = index.saturating_add(1);
        crate::emit::import_type(&mut types, import);
        functions.function(ty.saturating_add(index));
        exports.export(import.name(), ExportKind::Func, imported.saturating_add(index));
        let mut body = match import {
            Import::Load => Function::new([(1, ValType::I64), (1, ValType::I32)]),
            Import::Store => Function::new([(1, ValType::I32)]),
            Import::Add
            | Import::Sub
            | Import::Logic
            | Import::Inc
            | Import::Dec
            | Import::Neg
            | Import::Shift
            | Import::DoubleShift
            | Import::MulDiv
            | Import::ImulTruncating
            | Import::BitScan
            | Import::BitTest
            | Import::Cond
            | Import::Popped
            | Import::Pushed => Function::new([(2, ValType::I64)]),
        };
        match import {
            Import::Load => load(&mut body),
            Import::Store => store(&mut body),
            Import::Add
            | Import::Sub
            | Import::Logic
            | Import::Inc
            | Import::Dec
            | Import::Neg
            | Import::Shift
            | Import::DoubleShift
            | Import::MulDiv
            | Import::ImulTruncating
            | Import::BitScan
            | Import::BitTest
            | Import::Cond
            | Import::Popped
            | Import::Pushed => arith(&mut body, import),
        }
        body.instruction(&Instruction::End);
        code.function(&body);
    }
    types.ty().function(crate::float::PARAMS, crate::float::RESULTS);
    functions.function(ty.saturating_add(last));
    exports.export(crate::float::EXPORT, ExportKind::Func, imported.saturating_add(last));
    let mut body = Function::new([]);
    for at in (0u32..).take(crate::float::PARAMS.len()) {
        body.instruction(&Instruction::LocalGet(at));
    }
    body.instruction(&Instruction::Call(FLOAT));
    body.instruction(&Instruction::Call(HIGH));
    body.instruction(&Instruction::I32WrapI64);
    body.instruction(&Instruction::End);
    code.function(&body);
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}
