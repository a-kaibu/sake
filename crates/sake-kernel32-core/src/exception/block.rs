//! 配送の状態: ゲストのスタックに置く、一つの配送の種類・段と、呼んでいる登録。

use super::context::CONTEXT_BYTES;
use super::record::{bytes_words, words_bytes};
use super::thread::NO_HANDLER;
use crate::counts::Stamp;

/// 配送の状態のバイト数。
pub(super) const BLOCK_BYTES: u32 = 88;
/// 配送の状態の印 (置いたアドレスと排他的論理和を取って書く)。
const BLOCK_MAGIC: u32 = 0x4845_5344;

/// 配送の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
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
    /// 呼び返しを呼ぶ関数の登録 ([`guard`]) への巻き戻し: 行き先 (`target`) に着いたら、その関数を失敗で戻す。
    Guard,
}

/// 配送の今の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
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
pub(super) struct Block {
    pub(super) kind: Kind,
    pub(super) stage: Stage,
    /// 例外の記録のアドレス。
    pub(super) record: u32,
    /// CONTEXT のアドレス。
    pub(super) context: u32,
    /// 呼んでいる登録 (ベクタ化されたハンドラの間は、その登録の番号)。
    pub(super) current: u32,
    /// 入れ子の例外が届いた一番外の登録 (RtlDispatchException の NestedFrame、無ければ 0)。
    pub(super) nested: u32,
    /// ハンドラに渡す配送の文脈 (入れ子の登録のハンドラが登録を書く)。
    pub(super) dispatcher: u32,
    /// 巻き戻しの行き先の登録 (0 は連なりの全て)。
    pub(super) target: u32,
    /// 未処理の例外の関数に渡す EXCEPTION_POINTERS (記録と CONTEXT)。
    pub(super) pointers: [u32; 2],
    /// ハンドラを呼ぶ間に連なりへ積む入れ子の登録 (次、ハンドラ、呼んでいる登録)。
    pub(super) frame: [u32; 3],
    /// 底のハンドラの巻き戻しの元の例外の記録のアドレス、底のハンドラを呼んだ呼び出し元の ESP、例外の配送を置き始めた ESP (文字列の例外では捕まえる枠。他は 0)。
    pub(super) origin: u32,
    /// ハンドラを呼ぶ ntdll の関数の枠 (保った EBP、戻り先、ハンドラの四つの引数、ハンドラ)。ハンドラが呼ばれたときの EBP が
    /// ここを指し、枠を作らないハンドラは EBP から引数を読む (guest/sehframe.golden)。ハンドラを呼ぶ前は全て 0。
    pub(super) call: [u32; 7],
}

/// 配送の状態の欄の位置。
pub(super) const BLOCK_FRAME: u32 = 0;
pub(super) const BLOCK_CALL: u32 = 12;
pub(super) const BLOCK_DISPATCHER: u32 = 68;
pub(super) const BLOCK_POINTERS: u32 = 76;

impl Block {
    /// 種類 `kind` の、記録 `record` と CONTEXT `context` の配送の始め。
    pub(super) const fn new(kind: Kind, record: u32, context: u32, target: u32) -> Block {
        Block { kind, stage: Stage::Handler, record, context, current: NO_HANDLER, nested: 0, dispatcher: 0, target, pointers: [record, context], frame: [0; 3], origin: 0, call: [0; 7] }
    }

    /// ハンドラを呼ぶ枠が保つ、配送の関数の EBP。Windows では配送は CONTEXT の下の RtlDispatchException、巻き戻しは CONTEXT を
    /// 局所に持つ RtlUnwind の枠 (guest/sehframe.golden の saved.inside)。
    ///
    /// # 契約
    /// - 後: 巻き戻しなら CONTEXT のすぐ上、他は記録の番地 (CONTEXT の下) @test(sake::guests sehframe::the_default_host_matches_windows)
    pub(super) const fn saved_ebp(&self) -> u32 {
        match self.kind {
            Kind::Unwind | Kind::Final | Kind::Guard => self.context.wrapping_add(CONTEXT_BYTES),
            Kind::Exception | Kind::Called | Kind::WideText | Kind::AnsiText | Kind::Fatal => self.record,
        }
    }

    /// `at` に置くときのゲストのメモリの形。
    ///
    /// # 契約
    /// - 後: 印 (BLOCK_MAGIC と `at` の排他的論理和)、種類、段、各欄の順の 88 バイト (先頭は入れ子の登録と [`Block::call`]) @kani(seh_block_round_trip) @test(a_record_and_a_block_round_trip_through_their_bytes)
    pub(super) fn bytes(&self, at: u32) -> [u8; 88] {
        let kind = match self.kind {
            Kind::Exception => 1,
            Kind::Unwind => 2,
            Kind::Final => 3,
            Kind::Called => 4,
            Kind::WideText => 5,
            Kind::AnsiText => 6,
            Kind::Fatal => 7,
            Kind::Guard => 8,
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
        let state = [Stamp { magic: BLOCK_MAGIC, at }.value(), kind, stage, self.record, self.context, self.current, self.nested, self.dispatcher, self.target, first, second, self.origin];
        let frame = [next, handler, establisher, saved, back, first_arg, second_arg, third_arg, fourth_arg, called];
        words_bytes(frame.iter().chain(&state))
    }

    /// `at` に置いた形から読む。印が合わないか種類・段が無い値なら `None`。
    ///
    /// # 契約
    /// - 拒む: 印が `at` の印でない、または種類か段の値が無いものなら `None`
    /// - 後: [`Block::bytes`] の逆 @test(a_record_and_a_block_round_trip_through_their_bytes)
    pub(super) fn from_bytes(bytes: &[u8; 88], at: u32) -> Option<Block> {
        let words: [u32; 22] = bytes_words(bytes);
        let [next, handler, establisher, saved, back, first_arg, second_arg, third_arg, fourth_arg, called, magic, kind, stage, record, context, current, nested, dispatcher, target, first, second, origin] = words;
        if magic != (Stamp { magic: BLOCK_MAGIC, at }).value() {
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
            8 => Kind::Guard,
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
