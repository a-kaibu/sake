//! アプリが足した駆動部とのやり取りの手順。
//!
//! 手順 ([`Script`]) はゲストのメモリにも手続きにも触れず、要ることを [`Want`] として頼む。頼んだことの答えを順に覚えて
//! ([`Answer`])、同じ手順を初めから進め直すと、答えのある所は通り過ぎて次に要ることを頼む (winmm の mmio と同じ作り)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_mem::guest::le_bytes;
use sake_winapi::word::Word;
use crate::cases::Msacm32Case;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// DRV_LOAD・DRV_ENABLE・DRV_OPEN・DRV_CLOSE・DRV_DISABLE・DRV_FREE。
pub const LOAD: u32 = 1;
/// DRV_ENABLE。
pub const ENABLE: u32 = 2;
/// DRV_OPEN。
pub const OPEN: u32 = 3;
/// DRV_CLOSE。
pub const CLOSE: u32 = 4;
/// DRV_DISABLE。
pub const DISABLE: u32 = 5;
/// DRV_FREE。
pub const FREE: u32 = 6;
/// 足した駆動部へ、説明を聞いた後に送る DRV_ の知らせ。
pub const ADDED: u32 = 8;
/// ACMDM_DRIVER_NOTIFY・ACMDM_DRIVER_DETAILS・ACMDM_DRIVER_ABOUT。
pub const NOTIFY: u32 = 0x6001;
/// ACMDM_DRIVER_DETAILS。
pub const DETAILS: u32 = 0x600A;
/// ACMDM_DRIVER_ABOUT。
pub const ABOUT: u32 = 0x600B;
/// ACMDM_FORMATTAG_DETAILS と ACMDM_FORMAT_SUGGEST。
pub const TAG_DETAILS: u32 = 0x6019;
/// ACMDM_SUGGEST。
pub const SUGGEST: u32 = 0x601B;
/// ACMDM_STREAM_OPEN・CLOSE・SIZE・CONVERT・PREPARE・UNPREPARE。
pub const STREAM_OPEN: u32 = 0x604C;
/// ACMDM_STREAM_CLOSE。
pub const STREAM_CLOSE: u32 = 0x604D;
/// ACMDM_STREAM_SIZE。
pub const STREAM_SIZE: u32 = 0x604E;
/// ACMDM_STREAM_CONVERT。
pub const STREAM_CONVERT: u32 = 0x604F;
/// ACMDM_STREAM_PREPARE。
pub const STREAM_PREPARE: u32 = 0x6051;
/// ACMDM_STREAM_UNPREPARE。
pub const STREAM_UNPREPARE: u32 = 0x6052;

/// 知らせの受け手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Whom {
    /// 手続き (DRIVERPROC) の番地。
    pub procedure: u32,
    /// HDRVR。
    pub module: u32,
    /// acmDriverAdd に渡した HINSTANCE。
    pub owner: u32,
    /// DRV_OPEN の答えた dwDriverId。
    pub instance: u32,
    /// 足したプログラムの番地の幅。渡す構造体の形が決まる。
    pub width: Word,
}

/// 値を渡す知らせの二つの引数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Values {
    /// 一つ目の引数。
    pub first: u32,
    /// 二つ目の引数。
    pub second: u32,
}

/// 中身を渡す知らせの二つの引数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// 一つ目の引数に番地を渡す中身。
    pub block: Vec<u8>,
    /// 二つ目の引数。
    pub second: u32,
}

/// 知らせの引数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Param {
    /// 値。
    Value(u32),
    /// 番地の幅の符号つきの値。x64 の手続きへは符号を広げて渡す。
    Signed(u32),
    /// 手続きが読み書きする中身の番地。
    Block(Vec<u8>),
}

/// 手順の頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    /// 手続きへの知らせ。答えは手続きの値と、中身を渡したなら読み戻したもの。
    Send {
        /// 受け手。
        whom: Whom,
        /// 知らせ。
        message: u32,
        /// 一つ目の引数。
        first: Param,
        /// 二つ目の引数。
        second: Param,
    },
    /// 手順が終わるまで動かない `size` バイトの入れ物。答えは番地。
    Place(u32),
    /// 番地へ書く。
    Store {
        /// 番地。
        at: u32,
        /// 中身。
        bytes: Vec<u8>,
    },
    /// 基底がこの番地のモジュールの、小文字の道筋。答えは終わりの 0 までの UTF-16 の中身。
    Alias(u32),
    /// 最後のエラーを 0 にする。
    Quiet,
}

/// 頼んだことの答え。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Answer {
    /// 値。
    pub value: u32,
    /// 渡した中身を読み戻したもの。
    pub block: Vec<u8>,
}

/// 手順が止まる訳。
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// 答えが要る。
    Want(Want),
    /// 扱わない使い方。
    Refuse(Msacm32Case),
}

/// 手順の一段の結果。
pub type Step<T> = Result<T, Stop>;

/// 手順の進み具合。
#[derive(Debug)]
pub struct Script<'a> {
    /// 覚えた答え。
    past: &'a [Answer],
    /// 次に使う答えの番号。
    at: usize,
}

impl<'a> Script<'a> {
    /// 覚えた答え `past` で初めから進める手順。
    ///
    /// # 契約
    /// - 後: 答えを一つも使っていない @kani(acm_script_replay)
    #[must_use]
    pub const fn new(past: &'a [Answer]) -> Script<'a> {
        Script { past, at: 0 }
    }
}

impl Script<'_> {
    /// 頼む。答えを覚えていればそれを使う。
    ///
    /// # 契約
    /// - 拒む: 覚えていなければ頼むことの [`Stop::Want`]
    /// - 後: 次の答え @kani(acm_script_replay)
    #[flux_rs::spec(fn(&mut Self, Want) -> Result<Answer, Stop>)]
    pub fn ask(&mut self, want: Want) -> Step<Answer> {
        let answer = self.past.get(self.at).cloned().ok_or(Stop::Want(want))?;
        self.at = self.at.saturating_add(1);
        Ok(answer)
    }

    /// 二つの値を引数にした知らせ。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 手続きの値 @test(prop_replayed_answers_come_in_order) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Whom, u32, Values) -> Result<u32, Stop>)]
    pub fn tell(&mut self, whom: Whom, message: u32, Values { first, second }: Values) -> Step<u32> {
        Ok(self.ask(Want::Send { whom, message, first: Param::Value(first), second: Param::Value(second) })?.value)
    }

    /// 中身の番地を一つ目の引数にした知らせ。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 手続きの値と、読み戻した中身 @test(prop_replayed_answers_come_in_order) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Whom, u32, Shown) -> Result<Answer, Stop>)]
    pub fn show(&mut self, whom: Whom, message: u32, Shown { block, second }: Shown) -> Step<Answer> {
        self.ask(Want::Send { whom, message, first: Param::Block(block), second: Param::Value(second) })
    }

    /// 番地 `at` へ語の並び `words` を書く。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 小さい端の順の語 @test(prop_replayed_answers_come_in_order) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Result<(), Stop>)]
    pub fn store(&mut self, at: u32, words: &[u32]) -> Step<()> {
        self.ask(Want::Store { at, bytes: le_bytes(words) })?;
        Ok(())
    }
}

/// 中身 `block` の `at` 番目の語。
///
/// # 契約
/// - 後: 小さい端の順の語。中身の外は 0 @kani(acm_script_words)
#[must_use]
pub fn word(block: &[u8], at: usize) -> u32 {
    block.as_chunks::<4>().0.get(at).map(|bytes| u32::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0)
}

/// 中身 `block` の `at` 番目の語を `value` にしたもの。
///
/// # 契約
/// - 後: 他の語はそのまま。中身の外なら何も変えない @kani(acm_script_words)
#[must_use]
pub fn with_word(mut block: Vec<u8>, at: usize, value: u32) -> Vec<u8> {
    if let Some(bytes) = block.as_chunks_mut::<4>().0.get_mut(at) {
        *bytes = value.to_le_bytes();
    }
    block
}

/// 語の並び `words` の後ろを 0 で埋めた `size` バイトの中身。
///
/// # 契約
/// - 後: 初めは語の並びで、長さは `size` 以上 @test(prop_replayed_answers_come_in_order) @test(sake::guests acmuser::the_default_host_matches_windows)
#[must_use]
pub fn block(words: &[u32], size: usize) -> Vec<u8> {
    let mut bytes = le_bytes(words);
    bytes.resize(bytes.len().max(size), 0);
    bytes
}
