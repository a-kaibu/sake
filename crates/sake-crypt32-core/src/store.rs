//! 開いた署名のメッセージと証明書の入れ物、渡した CERT_CONTEXT と、それを読む関数。

pub mod certs;
pub mod messages;
pub mod names;
#[cfg(test)]
mod fixture;

use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, refuse_fault};
use sake_winapi::word::Word;

sake_core::cases! {
    /// crypt32 の、扱わない使い方。
    Crypt32Case {
        UnreadObject = "ファイルでない対象か dwFlags を指定した署名の関数",
        UnreadContent = "PE の埋め込みの署名でない中身を読まないと答えられない CryptQueryObject",
        UnopenableFile = "読めないファイルの CryptQueryObject",
        UnwritableOut = "書けない出力",
        UnknownHandle = "渡していないハンドル",
        UnreadablePointer = "読めない番地",
        UnreadCertificate = "並べ方を測っていない証明書",
        HandlesExhausted = "渡すハンドルが尽きた",
        HeapExhausted = "CERT_CONTEXT のヒープが取れない",
        UnreadSearch = "CERT_FIND_SUBJECT_CERT でない探し方",
        UnreadName = "測っていない名前の読み方",
        UnreadProperty = "測っていない証明書の性質",
        UnreadParameter = "読み方を測っていない CryptMsgGetParam の種類か中身",
    }
}

/// 理由 `case` で止まる。
pub(crate) fn refused(case: Crypt32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 渡した CERT_CONTEXT。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Handed {
    /// 証明書の入ったメッセージ。
    pub(crate) message: Vec<u8>,
    /// メッセージの中の番号。
    pub(crate) at: u32,
    /// 入れ物のハンドル。
    pub(crate) store: u32,
}

/// 開いたものと渡したもの。
#[derive(Debug, Default, Save)]
pub struct Store {
    /// 渡したハンドルの数。
    made: u32,
    /// 閉じていない HCRYPTMSG と、そのメッセージ。
    messages: sake_ordered::BTreeMap<u32, Vec<u8>>,
    /// 閉じていない HCERTSTORE と、その証明書の入ったメッセージ。
    stores: sake_ordered::BTreeMap<u32, Vec<u8>>,
    /// 渡して放していない CERT_CONTEXT (番地ごと)。
    pub(crate) contexts: sake_ordered::BTreeMap<u32, Handed>,
}

/// ハンドルを渡して開く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// 証明書の入れ物。
    Store,
    /// 署名のメッセージ。
    Message,
}

impl Store {
    /// `message` を `what` として開き、そのハンドル。ハンドルが尽きていれば `None`。
    pub fn open(&mut self, what: Opening, message: &[u8]) -> Option<u32> {
        let handle = crate::query::handle(self.made)?;
        self.made = self.made.checked_add(1)?;
        let opened = match what {
            Opening::Store => &mut self.stores,
            Opening::Message => &mut self.messages,
        };
        opened.insert(handle, message.to_vec());
        Some(handle)
    }
}

/// crypt32 の関数が借りる状態。
pub struct View<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 開いたものと渡したもの。
    pub state: &'a mut Store,
    /// プログラムの番地の幅。
    pub word: Word,
}

/// `at` の 32 ビットの語を読む。読めなければ扱わない使い方。
pub(crate) fn word_at(guest: &mut Guest<'_>, at: Va) -> Result<u32, Halt> {
    refuse_fault(guest.words::<1>(at).map(|[word]| word), Crypt32Case::UnreadablePointer)
}

/// `at` に `bytes` を書く。書けなければ扱わない使い方。
pub(crate) fn write_out(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    refuse_fault(guest.write(at, bytes), Crypt32Case::UnwritableOut)
}

/// 出力 `at` (NULL でなければ) に `value` を書く。
///
/// # 契約
/// - 拒む: 書けない出力先は `Refused`
/// - 後: NULL は何も書かず、他は 4 バイトを書く @test(a_null_output_is_not_written)
///
/// # Errors
///
/// 上の拒むもの。
pub fn put(guest: &mut Guest<'_>, at: Va, value: u32) -> Result<(), Halt> {
    if at.get() == 0 {
        return Ok(());
    }
    write_out(guest, at, &value.to_le_bytes())
}

#[cfg(test)]
mod tests;
