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
//! - `sake.jit_packed(index, word, a0, a1, a2, a3, a4) -> i64`: `Import::ALL[index]` の演算を
//!   引数 (足りない分は 0) で呼び、結果の語 `word` ([`pack`])。約束に合わない呼び出しなら負。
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
    MemArg, MemoryType, Module, TypeSection, ValType,
};

use crate::abi::{Import, RUNNING, SCRATCH};
use crate::helpers;

/// 受け口が import する関数の名前 (module の名前、関数の名前)。関数の番号の順。
pub const HOST_IMPORTS: [(&str, &str); 5] =
    [("sake", "jit_packed"), ("sake", "jit_load"), ("sake", "jit_store"), ("env", "load_block"), ("env", "store_block")];

const PACKED: u32 = 0;
const LOAD: u32 = 1;
const STORE: u32 = 2;
const LOAD_BLOCK: u32 = 3;
const STORE_BLOCK: u32 = 4;

/// `jit_packed` に渡す引数の数 (演算の引数の数の上限)。
pub const PACKED_ARGS: usize = helpers::MAX_ARGS;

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
#[must_use]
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
fn words(import: Import) -> u32 {
    fields(import).iter().map(|field| field.word.saturating_add(1)).max().unwrap_or(0)
}

/// 結果 `results` (`fields` の順) の語 `word`。どれかの結果が幅に収まらないなら None。
#[must_use]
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

/// 演算 `import` を一度呼び、全ての語。約束に合わない呼び出しなら全て -1。
fn all_words(import: Import, args: [i32; PACKED_ARGS]) -> [i64; MAX_WORDS] {
    let failed = [-1; MAX_WORDS];
    let (params, results) = import.arity();
    let Some(given) = args.get(..usize::from(params)) else { return failed };
    let mut out = [0i32; helpers::MAX_RESULTS];
    let Some(out) = out.get_mut(..usize::from(results)) else { return failed };
    let count = usize::try_from(words(import)).unwrap_or(usize::MAX);
    if count > MAX_WORDS || helpers::call(import, given, out).is_err() {
        return failed;
    }
    let mut packed = failed;
    for (word, slot) in (0u32..).zip(packed.iter_mut()).take(count) {
        *slot = pack(import, out, word).unwrap_or(-1);
    }
    packed
}

fn import_of(index: u32) -> Option<Import> {
    usize::try_from(index).ok().and_then(|index| Import::ALL.get(index)).copied()
}

fn word_of(words: [i64; MAX_WORDS], word: u32) -> i64 {
    usize::try_from(word).ok().and_then(|word| words.get(word)).copied().unwrap_or(-1)
}

/// `jit_packed` の答え: `Import::ALL[index]` の演算を引数 `args` で呼び、結果の語 `word`。
/// 約束に合わない呼び出しなら -1。呼ぶたびに演算する ([`Packer`] は同じ呼び出しの語を覚える)。
#[must_use]
pub fn packed(index: u32, word: u32, args: [i32; PACKED_ARGS]) -> i64 {
    import_of(index).map_or(-1, |import| word_of(all_words(import, args), word))
}

/// 最後の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Last {
    index: u32,
    args: [i32; PACKED_ARGS],
    words: [i64; MAX_WORDS],
}

/// `jit_packed` の答えを、同じ演算と引数の二つ目からの語には覚えた値で返す。受け口は語の数
/// だけ続けて呼ぶので (掛け算と割り算は二語)、演算は一度で済む。覚えた値は演算と引数が全て
/// 同じときにしか使わない (演算は引数だけで決まる)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Packer {
    last: Option<Last>,
    computed: u64,
}

impl Packer {
    /// まだ何も覚えていない。
    #[must_use]
    pub const fn new() -> Packer {
        Packer { last: None, computed: 0 }
    }

    /// [`packed`] と同じ答え。
    pub fn packed(&mut self, index: u32, word: u32, args: [i32; PACKED_ARGS]) -> i64 {
        if let Some(last) = self.last
            && last.index == index
            && last.args == args
        {
            return word_of(last.words, word);
        }
        let Some(import) = import_of(index) else { return -1 };
        let words = all_words(import, args);
        self.computed = self.computed.saturating_add(1);
        self.last = Some(Last { index, args, words });
        word_of(words, word)
    }

    /// 演算した回数。
    #[must_use]
    pub const fn computed(&self) -> u64 {
        self.computed
    }
}

fn scratch(align: u32) -> MemArg {
    crate::emit::at(SCRATCH, align)
}

/// スタックの上の値が負なら trap する (値は残す)。`local` は同じ型の局所変数。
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
fn len_is(body: &mut Function, len: i32) {
    body.instruction(&Instruction::LocalGet(1));
    body.instruction(&Instruction::I32Const(len));
    body.instruction(&Instruction::I32Eq);
}

/// `len` が 1・2・4 か。
fn word_sized(body: &mut Function) {
    len_is(body, 1);
    len_is(body, 2);
    body.instruction(&Instruction::I32Or);
    len_is(body, 4);
    body.instruction(&Instruction::I32Or);
}

/// `len` が 1・2・4 なら入る `if` を開き、`addr`・`len` を積む ([`otherwise_block`] が閉じる)。
fn word_path(body: &mut Function) {
    word_sized(body);
    body.instruction(&Instruction::If(BlockType::Result(ValType::I32)));
    body.instruction(&Instruction::LocalGet(0));
    body.instruction(&Instruction::LocalGet(1));
}

/// 1・2・4 バイトでない長さの道: `call(addr, len)` の答えを局所変数 `local` に置き、負なら止める。
/// 1・2・4 バイトの道の `if` を閉じる。
fn otherwise_block(body: &mut Function, call: u32, local: u32) {
    body.instruction(&Instruction::Else);
    body.instruction(&Instruction::LocalGet(0));
    body.instruction(&Instruction::LocalGet(1));
    body.instruction(&Instruction::Call(call));
    body.instruction(&Instruction::End);
    trap_if_negative(body, local, false);
}

/// `load(addr, len) -> status`。局所変数 2 は jit_load の答え (i64)。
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

/// 演算の import。引数の後の局所変数は語 (i64) が二つ。
fn arith(body: &mut Function, index: u32, import: Import) {
    let (params, _) = import.arity();
    let params = u32::from(params);
    for word in 0..words(import) {
        body.instruction(&Instruction::I32Const(index.cast_signed()));
        body.instruction(&Instruction::I32Const(word.cast_signed()));
        for at in 0u32..5 {
            body.instruction(&if at < params { Instruction::LocalGet(at) } else { Instruction::I32Const(0) });
        }
        body.instruction(&Instruction::Call(PACKED));
        trap_if_negative(body, params.saturating_add(word), true);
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
#[must_use]
pub fn module() -> Vec<u8> {
    let mut types = TypeSection::new();
    let host_types: [(&[ValType], &[ValType]); 5] = [
        (&[ValType::I32; 7], &[ValType::I64]),
        (&[ValType::I32; 2], &[ValType::I64]),
        (&[ValType::I32; 4], &[ValType::I32]),
        (&[ValType::I32; 2], &[ValType::I32]),
        (&[ValType::I32; 2], &[ValType::I32]),
    ];
    let mut imports = ImportSection::new();
    for (at, ((module, name), (params, results))) in (0u32..).zip(HOST_IMPORTS.iter().zip(host_types)) {
        types.ty().function(params.iter().copied(), results.iter().copied());
        imports.import(module, name, EntityType::Function(at));
    }
    imports.import("env", "state", EntityType::Memory(MemoryType { minimum: 1, maximum: None, memory64: false, shared: false, page_size_log2: None }));
    let mut functions = FunctionSection::new();
    let mut exports = ExportSection::new();
    let mut code = CodeSection::new();
    let imported = u32::try_from(HOST_IMPORTS.len()).unwrap_or(0);
    for (index, import) in (0u32..).zip(Import::ALL) {
        let (params, results) = import.arity();
        let ty = imported.saturating_add(index);
        types.ty().function(vec![ValType::I32; usize::from(params)], vec![ValType::I32; usize::from(results)]);
        functions.function(ty);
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
            | Import::Pushed => arith(&mut body, index, import),
        }
        body.instruction(&Instruction::End);
        code.function(&body);
    }
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}
