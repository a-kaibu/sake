//! 構造化例外 (SEH) の配送: FS:[0] に積んだ例外ハンドラの連なりを、Windows の x86 の
//! KiUserExceptionDispatcher・RtlDispatchException・RtlUnwind と同じ順と引数で呼ぶ。
//!
//! 例外が起きると、スレッドのスタックの下へ CONTEXT ([`context`])、例外の記録 ([`ExceptionRecord`])、配送の
//! 状態 ([`Block`]) を置き、連なりの登録を内側から順に確かめて、ハンドラを
//! `handler(記録, 登録, CONTEXT, 配送の文脈)` (cdecl) で呼ぶ。呼ぶ間は、入れ子の例外のための登録を
//! 連なりの先頭に積む (Windows の RtlpExecuteHandler2 と同じ)。ハンドラは境界の入口
//! ([`EXCEPTION_RETURN`]) へ戻り、その答え (EAX) で次を決める。配送の状態はゲストのスタックに
//! 置くので、ハンドラが RtlUnwind で抜け出せば (Windows と同じく) 捨てられる。
//!
//! スレッドは連なりの底に登録を一つ持って始まる (Windows の RtlUserThreadStart の __except)。底の
//! ハンドラ ([`bottom`]) は未処理の例外の関数 (SetUnhandledExceptionFilter) を呼び、続けるのでなければ
//! 底まで巻き戻してプロセスを例外の番号で終える。底に届く前に連なりが終わるか壊れていれば (呼べない
//! ハンドラ、NO_SEH の像、SafeSEH の表に無いハンドラ)、関数も巻き戻しも無しに例外の番号で終える。
//! 番号・フラグ・引数・CONTEXT の欄は Windows 実機の値 (guest/seh*.golden)。

mod bottom;
pub(super) mod context;
mod dispatch;
pub(in crate::win) mod print;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
pub(in crate::win) mod unwind;
pub(in crate::win) mod vectored;

pub use self::unwind::Request;

use crate::win::*;
use crate::end::Violation;
use crate::win::error::{STATUS_ACCESS_VIOLATION, STATUS_BREAKPOINT, STATUS_FLOAT_DENORMAL_OPERAND, STATUS_FLOAT_MULTIPLE_FAULTS, STATUS_FLOAT_MULTIPLE_TRAPS, STATUS_FLOAT_UNDERFLOW};

/// 例外の記録 (EXCEPTION_RECORD) のバイト数。
const RECORD_BYTES: u32 = 80;
/// 例外の記録の引数の数の上限 (EXCEPTION_MAXIMUM_PARAMETERS)。
const MAX_PARAMS: u32 = 15;
/// 配送の状態のバイト数。
const BLOCK_BYTES: u32 = 88;
/// 配送の状態の印 (置いたアドレスと排他的論理和を取って書く)。
const BLOCK_MAGIC: u32 = 0x4845_5344;

/// 例外の記録のフラグ。
const EXCEPTION_NONCONTINUABLE: u32 = 0x01;
const EXCEPTION_UNWINDING: u32 = 0x02;
const EXCEPTION_EXIT_UNWIND: u32 = 0x04;
const EXCEPTION_STACK_INVALID: u32 = 0x08;
const EXCEPTION_NESTED_CALL: u32 = 0x10;
/// 巻き戻しのどちらかのフラグ。
const EXCEPTION_UNWIND: u32 = EXCEPTION_UNWINDING | EXCEPTION_EXIT_UNWIND;

/// 配送が上げる例外の番号。
const STATUS_NONCONTINUABLE_EXCEPTION: u32 = 0xC000_0025;
const STATUS_INVALID_DISPOSITION: u32 = 0xC000_0026;
const STATUS_UNWIND: u32 = 0xC000_0027;
const STATUS_BAD_STACK: u32 = 0xC000_0028;
const STATUS_INVALID_UNWIND_TARGET: u32 = 0xC000_0029;

/// ハンドラの答え (EXCEPTION_DISPOSITION)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Disposition {
    /// ExceptionContinueExecution (0)。
    ContinueExecution,
    /// ExceptionContinueSearch (1)。
    ContinueSearch,
    /// ExceptionNestedException (2)。
    Nested,
    /// ExceptionCollidedUnwind (3)。
    Collided,
    /// それ以外の値。
    Invalid,
}

impl Disposition {
    /// EAX の値の答え。
    ///
    /// # 契約
    /// - 後: 0 から 3 はその答え、他は Invalid
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Disposition)]
    const fn of(value: u32) -> Disposition {
        match value {
            0 => Disposition::ContinueExecution,
            1 => Disposition::ContinueSearch,
            2 => Disposition::Nested,
            3 => Disposition::Collided,
            _ => Disposition::Invalid,
        }
    }
}

/// 例外の記録 (EXCEPTION_RECORD)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExceptionRecord {
    code: u32,
    flags: u32,
    /// 前の例外の記録のアドレス (無ければ 0)。
    record: u32,
    address: u32,
    params: u32,
    info: [u32; 15],
}

impl ExceptionRecord {
    /// 引数の無い記録。
    ///
    /// # 契約
    /// - 後: 番号 `code`、フラグ `flags`、前の記録 `record`、アドレス `address` で、引数の無い記録
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32, u32, u32, u32) -> ExceptionRecord)]
    const fn plain(code: u32, flags: u32, record: u32, address: u32) -> ExceptionRecord {
        ExceptionRecord { code, flags, record, address, params: 0, info: [0; 15] }
    }

    /// CPU が起こした例外の記録。アクセス違反は触れ方 (読み 0、書き 1、実行 8) とアドレスの二つの引数を
    /// 持つ。SSE の例外は 0 と MXCSR の二つの引数を持つ (guest/sse.golden)。ブレークポイントと x87 の例外は
    /// 0 の引数を一つ持つ (guest/seh.golden の break と wait)。
    ///
    /// # 契約
    /// - 後: 例外の番号とアドレス、アクセス違反なら触れ方とアドレスの二つの引数、SSE の例外なら 0 と MXCSR の二つの引数、ブレークポイントと x87 の例外なら 0 の引数一つ、他は引数なし @test(sake::guests seh::the_default_host_matches_windows)
    fn of(exception: Exception) -> ExceptionRecord {
        let mut record = ExceptionRecord::plain(exception.code, 0, 0, exception.eip);
        if exception.code == STATUS_BREAKPOINT || (STATUS_FLOAT_DENORMAL_OPERAND..=STATUS_FLOAT_UNDERFLOW).contains(&exception.code) {
            record.params = 1;
        }
        let pair = match exception.detail {
            Detail::Plain => None,
            Detail::Access(violation) => Some((
                match violation.access {
                    Touch::Read => 0,
                    Touch::Write => 1,
                    Touch::Execute => 8,
                },
                violation.addr,
            )),
            Detail::Simd { mxcsr } => Some((0, mxcsr)),
        };
        if let Some((first, second)) = pair {
            record.params = 2;
            record.info = [first, second, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        }
        record
    }

    /// 実行の終わり方に残す例外 (アクセス違反なら、引数の触れ方とアドレス)。
    ///
    /// # 契約
    /// - 後: 番号とアドレス。アクセス違反で引数が二つ以上なら、その触れ方 (1 は書き、8 は実行、他は読み) とアドレス。SSE の例外で引数が二つ以上なら、二つ目の MXCSR
    const fn exception(&self) -> Exception {
        let [first, second, ..] = self.info;
        let detail = if self.params < 2 {
            Detail::Plain
        } else if self.code == STATUS_ACCESS_VIOLATION {
            Detail::Access(Violation {
                addr: second,
                access: match first {
                    1 => Touch::Write,
                    8 => Touch::Execute,
                    _ => Touch::Read,
                },
            })
        } else if self.code == STATUS_FLOAT_MULTIPLE_TRAPS || self.code == STATUS_FLOAT_MULTIPLE_FAULTS {
            Detail::Simd { mxcsr: second }
        } else {
            Detail::Plain
        };
        Exception { code: self.code, eip: self.address, detail }
    }

    /// ゲストのメモリの形。
    ///
    /// # 契約
    /// - 後: 番号、フラグ、前の記録、アドレス、引数の数、15 の引数の順の 80 バイト @test(a_record_and_a_block_round_trip_through_their_bytes)
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(&Self) -> [u8; 80])]
    fn bytes(&self) -> [u8; 80] {
        let head = [self.code, self.flags, self.record, self.address, self.params];
        words_bytes(head.iter().chain(self.info.iter()))
    }

    /// ゲストのメモリの形から読む。
    ///
    /// # 契約
    /// - 後: [`ExceptionRecord::bytes`] の逆 @test(a_record_and_a_block_round_trip_through_their_bytes)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&[u8; 80]) -> ExceptionRecord)]
    fn from_bytes(bytes: &[u8; 80]) -> ExceptionRecord {
        // 残りの切れ端の型紙 (`[.., info @ ..]`) は Flux が扱えないので、引数は 5 語目から読む。
        let [code, flags, record, address, params]: [u32; 5] = bytes_words(bytes);
        let mut info = [0u32; 15];
        for (word, chunk) in info.iter_mut().zip(bytes.as_chunks::<4>().0.iter().skip(5)) {
            *word = u32::from_le_bytes(*chunk);
        }
        ExceptionRecord { code, flags, record, address, params, info }
    }
}

/// 配送の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 例外の配送 (RtlDispatchException)。
    Exception,
    /// 巻き戻し (RtlUnwind)。
    Unwind,
    /// 底のハンドラの巻き戻し: 行き先 (底の登録) に着いたら、元の例外の番号でプロセスを終える。
    Final,
    /// ゲストが底のハンドラを直接呼んだ: 行き先 (`target`) は呼び出し元へ戻る所、`origin` は戻った ESP。
    Called,
    /// 文字列の例外 DBG_PRINTEXCEPTION_WIDE_C ([`print`])。`origin` は捕まえる枠。
    WideText,
    /// 文字列の例外 DBG_PRINTEXCEPTION_C ([`print`])。`origin` は捕まえる枠。
    AnsiText,
    /// 続けられない失敗の知らせ (RtlReportFatalFailure): ベクタ化された例外のハンドラだけに見せて、プロセスを例外の番号で終える。
    Fatal,
}

/// 配送の今の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// 登録のハンドラ。
    Handler,
    /// 未処理の例外の関数。
    Filter,
    /// ベクタ化された例外のハンドラ ([`Block::current`] は登録の番号)。
    Vectored,
    /// 続ける時のハンドラ ([`Block::current`] は登録の番号)。
    Continuing,
}

/// 配送の状態 (ゲストのスタックに置く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Block {
    kind: Kind,
    stage: Stage,
    /// 例外の記録のアドレス。
    record: u32,
    /// CONTEXT のアドレス。
    context: u32,
    /// 呼んでいる登録 (ベクタ化されたハンドラの間は、その登録の番号)。
    current: u32,
    /// 入れ子の例外が届いた一番外の登録 (RtlDispatchException の NestedFrame、無ければ 0)。
    nested: u32,
    /// ハンドラに渡す配送の文脈 (入れ子の登録のハンドラが登録を書く)。
    dispatcher: u32,
    /// 巻き戻しの行き先の登録 (0 は連なりの全て)。
    target: u32,
    /// 未処理の例外の関数に渡す EXCEPTION_POINTERS (記録と CONTEXT)。
    pointers: [u32; 2],
    /// ハンドラを呼ぶ間に連なりへ積む入れ子の登録 (次、ハンドラ、呼んでいる登録)。
    frame: [u32; 3],
    /// 底のハンドラの巻き戻しの元の例外の記録のアドレス、底のハンドラを呼んだ呼び出し元の ESP、例外の配送を置き始めた ESP (文字列の例外では捕まえる枠。他は 0)。
    origin: u32,
    /// ハンドラを呼ぶ ntdll の関数の枠 (保った EBP、戻り先、ハンドラの四つの引数、ハンドラ)。ハンドラが呼ばれたときの EBP が
    /// ここを指し、枠を作らないハンドラは EBP から引数を読む (guest/sehframe.golden)。ハンドラを呼ぶ前は全て 0。
    call: [u32; 7],
}

/// 配送の状態の欄の位置。
const BLOCK_FRAME: u32 = 0;
const BLOCK_CALL: u32 = 12;
const BLOCK_DISPATCHER: u32 = 68;
const BLOCK_POINTERS: u32 = 76;

impl Block {
    /// 種類 `kind` の、記録 `record` と CONTEXT `context` の配送の始め。
    ///
    /// # 契約
    /// - 後: ハンドラを呼ぶ段で、呼んでいる登録も入れ子も無く、巻き戻しの行き先が `target` の状態
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(Kind, u32, u32, u32) -> Block)]
    const fn new(kind: Kind, record: u32, context: u32, target: u32) -> Block {
        Block { kind, stage: Stage::Handler, record, context, current: NO_HANDLER, nested: 0, dispatcher: 0, target, pointers: [record, context], frame: [0; 3], origin: 0, call: [0; 7] }
    }

    /// ハンドラを呼ぶ枠が保つ、配送の関数の EBP。Windows では配送は CONTEXT の下の RtlDispatchException、巻き戻しは CONTEXT を
    /// 局所に持つ RtlUnwind の枠 (guest/sehframe.golden の saved.inside)。
    ///
    /// # 契約
    /// - 後: 巻き戻しなら CONTEXT のすぐ上、他は記録の番地 (CONTEXT の下) @test(sake::guests sehframe::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self) -> u32)]
    const fn saved_ebp(&self) -> u32 {
        match self.kind {
            Kind::Unwind | Kind::Final => self.context.wrapping_add(context::CONTEXT_BYTES),
            Kind::Exception | Kind::Called | Kind::WideText | Kind::AnsiText | Kind::Fatal => self.record,
        }
    }

    /// `at` に置くときのゲストのメモリの形。
    ///
    /// # 契約
    /// - 後: 印 (BLOCK_MAGIC と `at` の排他的論理和)、種類、段、各欄の順の 88 バイト (先頭は入れ子の登録と [`Block::call`]) @kani(seh_block_round_trip) @test(a_record_and_a_block_round_trip_through_their_bytes)
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> [u8; 88])]
    fn bytes(&self, at: u32) -> [u8; 88] {
        let kind = match self.kind {
            Kind::Exception => 1,
            Kind::Unwind => 2,
            Kind::Final => 3,
            Kind::Called => 4,
            Kind::WideText => 5,
            Kind::AnsiText => 6,
            Kind::Fatal => 7,
        };
        let stage = match self.stage {
            Stage::Handler => 1,
            Stage::Filter => 2,
            Stage::Vectored => 3,
            Stage::Continuing => 4,
        };
        let [first, second] = self.pointers;
        let [next, handler, establisher] = self.frame;
        let [saved, back, first_arg, second_arg, third_arg, fourth_arg, called] = self.call;
        let state = [BLOCK_MAGIC ^ at, kind, stage, self.record, self.context, self.current, self.nested, self.dispatcher, self.target, first, second, self.origin];
        let frame = [next, handler, establisher, saved, back, first_arg, second_arg, third_arg, fourth_arg, called];
        words_bytes(frame.iter().chain(&state))
    }

    /// `at` に置いた形から読む。印が合わないか種類・段が無い値なら `None`。
    ///
    /// # 契約
    /// - 拒む: 印が `at` の印でない、または種類か段の値が無いものなら `None`
    /// - 後: [`Block::bytes`] の逆 @test(a_record_and_a_block_round_trip_through_their_bytes)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&[u8; 88], u32) -> Option<Block>)]
    fn from_bytes(bytes: &[u8; 88], at: u32) -> Option<Block> {
        let words: [u32; 22] = bytes_words(bytes);
        let [next, handler, establisher, saved, back, first_arg, second_arg, third_arg, fourth_arg, called, magic, kind, stage, record, context, current, nested, dispatcher, target, first, second, origin] = words;
        if magic != BLOCK_MAGIC ^ at {
            return None;
        }
        let kind = match kind {
            1 => Kind::Exception,
            2 => Kind::Unwind,
            3 => Kind::Final,
            4 => Kind::Called,
            5 => Kind::WideText,
            6 => Kind::AnsiText,
            7 => Kind::Fatal,
            _ => return None,
        };
        let stage = match stage {
            1 => Stage::Handler,
            2 => Stage::Filter,
            3 => Stage::Vectored,
            4 => Stage::Continuing,
            _ => return None,
        };
        Some(Block { kind, stage, record, context, current, nested, dispatcher, target, pointers: [first, second], frame: [next, handler, establisher], origin, call: [saved, back, first_arg, second_arg, third_arg, fourth_arg, called] })
    }
}

/// 32 ビットの語を順に並べたバイト列。
///
/// # 契約
/// - 前: 語の数は `N / 4` @caller
/// - 後: 語を小さい方から 4 バイトずつ並べた `N` バイト (語が足りなければ残りは 0)
///
/// 篩型で絞らない: 整数を受け取らず返さない (バイトへ並べるだけ)
#[flux_rs::spec(fn<I>(I) -> [u8; _])]
fn words_bytes<'a, const N: usize, I: Iterator<Item = &'a u32>>(words: I) -> [u8; N] {
    let mut out = [0u8; N];
    for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *chunk = word.to_le_bytes();
    }
    out
}

/// バイト列を 32 ビットの語に読む。
///
/// # 契約
/// - 後: 4 バイトずつ小さい方から読んだ `M` 個の語 (バイトが足りなければ残りは 0)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(&[u8; N]) -> [u32; M])]
fn bytes_words<const N: usize, const M: usize>(bytes: &[u8; N]) -> [u32; M] {
    let mut out = [0u32; M];
    for (word, chunk) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    out
}

/// 入れ子の登録のハンドラ (Windows の RtlpExceptionHandler と RtlpUnwindHandler)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Nested {
    /// 例外のハンドラを呼ぶ間に積む登録: 例外の配送には入れ子の答え、巻き戻しには探し続ける。
    Exception,
    /// 巻き戻しのハンドラを呼ぶ間に積む登録: 巻き戻しには衝突の答え、例外の配送には探し続ける。
    Unwind,
}

impl Nested {
    /// フラグ `flags` の記録への答えと、配送の文脈に書く登録 (呼んでいた登録 `establisher`)。
    ///
    /// # 契約
    /// - 後: 例外の登録は、巻き戻しなら探し続け、他は入れ子で `establisher`。巻き戻しの登録は、巻き戻しなら衝突で `establisher`、他は探し続ける @test(sake::guests seh::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> (Disposition, Option<u32>))]
    const fn answer(self, flags: u32, establisher: u32) -> (Disposition, Option<u32>) {
        let unwinding = flags & EXCEPTION_UNWIND != 0;
        match (self, unwinding) {
            (Nested::Exception, false) => (Disposition::Nested, Some(establisher)),
            (Nested::Unwind, true) => (Disposition::Collided, Some(establisher)),
            (Nested::Exception, true) | (Nested::Unwind, false) => (Disposition::ContinueSearch, None),
        }
    }
}
