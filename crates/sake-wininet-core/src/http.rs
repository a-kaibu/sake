//! wininet のハンドルと要求の組み立て (InternetOpen から HttpQueryInfo まで) と、送る要求と返事のバイト。通信はしない。
//!
//! 全て Windows 実機 (guest/wininethandles.golden) で測った。ハンドルは親を持つ木で、親を閉じると子も閉じる。時間切れの値は作るときに
//! 親から写す。文字列は内では UTF-8 (A の引数のバイトはそのまま) で持つ。

pub mod cache;
mod compose;
#[cfg(test)]
mod exchange_tests;
pub mod handles;
pub mod head;
pub mod headers;
pub mod options;
pub mod query;
pub mod redirect;
pub mod response;
pub mod security;
pub mod send;
pub mod status;
#[cfg(test)]
mod status_tests;
pub(crate) mod strings;
pub mod transfer;
#[cfg(test)]
mod transfer_tests;
#[cfg(test)]
mod names_tests;
#[cfg(test)]
mod secure_tests;
#[cfg(test)]
mod redirect_tests;
#[cfg(test)]
mod tests;
pub mod url;

use sake_winapi::args::FromArg;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

pub use strings::Kind;

use crate::auth::{Auth, Login};

use crate::WininetCase;

const FALSE: u32 = 0;
const TRUE: u32 = 1;
/// 最初のハンドルの一つ前の値。
const HANDLE_BASE: u32 = 0x00cc_0000;

/// 時間切れのミリ秒。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Timeouts {
    /// つなぐ (INTERNET_OPTION_CONNECT_TIMEOUT)。
    pub connect: u32,
    /// 送る (INTERNET_OPTION_SEND_TIMEOUT)。
    pub send: u32,
    /// 受ける (INTERNET_OPTION_RECEIVE_TIMEOUT)。
    pub receive: u32,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self { connect: 60_000, send: 30_000, receive: 30_000 }
    }
}

/// 要求のヘッダー一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Header {
    /// 名前 (比べるときは大文字小文字を区別しない)。
    pub name: Vec<u8>,
    /// 値。
    pub value: Vec<u8>,
}

/// ハンドルの中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Node {
    /// InternetOpen。
    Internet {
        /// 利用者の名乗り。
        agent: Vec<u8>,
        /// INTERNET_FLAG_ASYNC。
        asynchronous: bool,
    },
    /// InternetConnect (HTTP)。
    Connect {
        /// 相手の名前。
        host: Vec<u8>,
        /// 相手のポート。
        port: u16,
        /// 利用者の名前と合言葉。
        login: Login,
        /// InternetOpenUrl が作り、要求と一緒に閉じる接続。
        owned: bool,
    },
    /// HttpOpenRequest。
    Request {
        /// 方法。
        verb: Vec<u8>,
        /// 道。
        path: Vec<u8>,
        /// INTERNET_FLAG_SECURE。
        secure: bool,
        /// ヘッダー。
        headers: Vec<Header>,
        /// HttpOpenRequest の旗。
        flags: u32,
        /// INTERNET_OPTION_SECURITY_FLAGS の指定。
        security: security::Mask,
        /// 送った見出し (送る前は `None`)。
        sent: Option<Vec<u8>>,
        /// 受け取った見出し。
        response: Option<Box<head::Head>>,
        /// リダイレクトで移った先の相手 (道は `path`)。
        moved: Option<redirect::Server>,
        /// このハンドルに設定した利用者と合言葉。
        login: Login,
        /// 認証の状態。
        auth: Box<Auth>,
        /// INTERNET_OPTION_REQUEST_FLAGS (送る前は `None`)。
        report: Option<u32>,
        /// 覚えた返事を確かめる条件を付けて送った。
        revalidating: bool,
    },
}

/// ゲストが渡す HINTERNET。番地の幅の値で、私たちの渡すハンドルは 4 GiB より下にある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hinternet(pub u32);

impl FromArg for Hinternet {
    fn from_arg(word: u32) -> Self {
        Self(word)
    }
}

sake_winapi::portable_address!(Hinternet);

/// 開いているハンドル一つ。
#[derive(Clone, Debug, Save)]
pub struct Entry {
    /// 親のハンドル (InternetOpen のハンドルは 0)。
    pub parent: u32,
    /// 時間切れ。
    pub timeouts: Timeouts,
    /// 作るときに渡した呼び出し側の値 (INTERNET_OPTION_CONTEXT_VALUE)。
    pub context: u64,
    /// 中身。
    pub node: Node,
}

/// 開いているハンドル。
#[derive(Debug, Default, Save)]
pub struct Handles {
    entries: BTreeMap<u32, Entry>,
    /// 配った番号の数。
    made: u32,
    /// ハンドルを指定しないで決めた時間切れ (新しい InternetOpen のハンドルが写す)。
    pub(crate) defaults: Timeouts,
    /// ハンドルに置いた状態の知らせの手続き。
    callbacks: BTreeMap<u32, status::Status>,
    /// これから呼ぶ知らせ。
    notices: Vec<status::Notice>,
}

impl Handles {
    /// `handle` を閉じるときに閉じる木の根。InternetOpenUrl の要求は、そのために作った接続から閉じる。
    ///
    /// # 契約
    /// - 後: InternetOpenUrl の要求なら接続、他は `handle` @test(closing_an_opened_url_closes_its_connection)
    #[must_use]
    fn closing(&self, handle: u32) -> u32 {
        let Some(Entry { parent, node: Node::Request { .. }, .. }) = self.entries.get(&handle) else { return handle };
        match self.entries.get(parent) {
            Some(Entry { node: Node::Connect { owned: true, .. }, .. }) => *parent,
            _ => handle,
        }
    }

    /// 中身を足して、その番号を返す。
    ///
    /// # 契約
    /// - 拒む: 番号を使い切ったら `Refused`
    /// - 後: 返す番号はまだ使っていない番号 @test(handles_form_a_tree)
    fn insert(&mut self, entry: Entry) -> Result<u32, Halt> {
        let out = || Halt::Refused(WininetCase::HandlesRunOut.into());
        self.made = self.made.checked_add(1).ok_or_else(out)?;
        let handle = self.made.checked_mul(4).and_then(|step| step.checked_add(HANDLE_BASE)).ok_or_else(out)?;
        if let Some(&callback) = self.callbacks.get(&entry.parent) {
            self.callbacks.insert(handle, callback);
        }
        self.entries.insert(handle, entry);
        Ok(handle)
    }

    /// ハンドル `handle` の中身。
    #[must_use]
    pub fn get(&self, handle: u32) -> Option<&Entry> {
        self.entries.get(&handle)
    }

    /// ハンドル `handle` の中身を変える。
    pub(crate) fn get_mut(&mut self, handle: u32) -> Option<&mut Entry> {
        self.entries.get_mut(&handle)
    }

    /// `parent` から直に作ったハンドル。
    fn children(&self, parent: u32) -> Vec<u32> {
        let mut children = Vec::new();
        for (&child, entry) in &self.entries {
            if entry.parent == parent {
                children.push(child);
            }
        }
        children
    }

    /// `handle` とそこから作ったハンドル。子を作った順で、親より先に並ぶ。
    pub(crate) fn subtree(&self, handle: u32) -> Vec<u32> {
        // 後ろから並べた行きがけ順
        let mut gone = Vec::new();
        let mut waiting = vec![handle];
        while let Some(next) = waiting.pop() {
            gone.push(next);
            waiting.append(&mut self.children(next));
        }
        gone.reverse();
        gone
    }

    /// ハンドルと、そこから作ったハンドルを全て閉じて、閉じた番号を返す。無ければ `None`。閉じる知らせは、子を作った順に、親より先に溜める。
    ///
    /// # 契約
    /// - 後: `handle` の下の木は残らず、他は変わらない @test(handles_form_a_tree)
    fn close(&mut self, handle: u32) -> Option<Vec<u32>> {
        self.entries.get(&handle)?;
        let gone = self.subtree(handle);
        for &closed in &gone {
            // InternetOpenUrl の作った接続は呼んだ側に見せない
            if !matches!(self.entries.get(&closed), Some(Entry { node: Node::Connect { owned: true, .. }, .. })) {
                self.tell(closed, status::Event::HandleClosing(closed));
            }
        }
        for closed in &gone {
            self.entries.remove(closed);
            self.callbacks.remove(closed);
        }
        Some(gone)
    }
}

/// ハンドルを扱う関数が借りる状態。
pub struct Wire<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 開いているハンドル。
    pub handles: &'a mut Handles,
}

/// FALSE か NULL と最後のエラー `error`。
const fn refuse(error: WinError) -> Answer {
    Answer::fail(error, FALSE)
}

/// 真と最後のエラー 0。
const fn done() -> Answer {
    Answer::fail(WinError::SUCCESS, TRUE)
}

/// 扱わない使い方。
fn case(case: WininetCase) -> Halt {
    Halt::Refused(case.into())
}
