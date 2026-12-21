//! スレッドのメッセージの列。

use std::collections::VecDeque;

use kome::{ObjectId, ThreadId};

use super::{Hwnd, Message, input, seq};

/// スレッドのメッセージの列。
#[derive(Debug)]
pub struct Queue {
    /// 投函したメッセージ。
    pub posted: VecDeque<Message>,
    /// PostQuitMessage の終了コード。
    pub quit: Option<u32>,
    /// 列に何か入ったことを、待っている GetMessageA へ知らせる資源。
    pub wake: ObjectId,
    /// 入力のメッセージ (届いた順)。
    pub input: VecDeque<input::Queued>,
    /// 他から送られた、まだ手続きへ渡していない処理 (活性化の変化)。取り出すときに先に処理する。
    pub incoming: VecDeque<seq::Step>,
    /// 別のスレッドから送られたメッセージを手続きで処理している間の送り手 (入れ子の内側が後ろ。`InSendMessage` が見る)。
    pub replying: Replies<ThreadId>,
    /// 同期のキーの状態。
    pub keys: input::keys::Keys,
    /// キーボードのフォーカス。
    pub focus: Option<Hwnd>,
    /// 最後に取り出した VK_PACKET の文字 (TranslateMessageA が WM_CHAR にする)。
    pub packet: u16,
    /// 二度押しの判定に使う、最後に取り出したボタンを押したメッセージ。
    pub click: Option<input::Click>,
}

impl Queue {
    /// 空の列。
    ///
    /// # 契約
    /// - 後: 投函も入力も段もフォーカスも無い、`wake` で起こす列 @test(taking_follows_the_windows_order)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(ObjectId) -> Queue)]
    pub fn new(wake: ObjectId) -> Queue {
        Queue {
            posted: VecDeque::new(),
            quit: None,
            wake,
            input: VecDeque::new(),
            incoming: VecDeque::new(),
            replying: Replies::new(),
            keys: input::keys::Keys::default(),
            focus: None,
            packet: 0,
            click: None,
        }
    }
}

/// 別のスレッドから送られたメッセージを手続きで処理している間の送り手の積み重ね (入れ子の内側が後ろ)。送り手を
/// 積む・降ろすのはこの型だけで、降ろすときに一番内側の送り手と合わなければ断る。
#[derive(Debug)]
pub struct Replies<T> {
    senders: Vec<T>,
}

impl<T: Copy + PartialEq> Replies<T> {
    /// 空の積み重ね。
    ///
    /// # 契約
    /// - 後: 送り手が無い @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn() -> Replies<T>)]
    pub const fn new() -> Replies<T> {
        Replies { senders: Vec::new() }
    }

    /// 送り手 `sender` のメッセージを手続きへ渡し始める。
    ///
    /// # 契約
    /// - 後: `sender` が一番内側になる @kani(user_replies_nest)
    /// - 変える: self.senders
    ///
    /// 篩型で絞らない: 送り手はどれでも
    #[flux_rs::spec(fn(&mut Replies<T>, T))]
    pub fn begin(&mut self, sender: T) {
        self.senders.push(sender);
    }

    /// 送り手 `sender` のメッセージの手続きが返った。
    ///
    /// # 契約
    /// - 拒む: 一番内側の送り手が `sender` でなければ `false` で何も変えない @kani(user_replies_nest)
    /// - 後: 一番内側の `sender` を降ろして `true` @kani(user_replies_nest)
    /// - 変える: self.senders
    ///
    /// 篩型で絞らない: 送り手はどれでも
    #[flux_rs::spec(fn(&mut Replies<T>, T) -> bool)]
    pub fn end(&mut self, sender: T) -> bool {
        if self.senders.last() != Some(&sender) {
            return false;
        }
        self.senders.pop();
        true
    }

    /// 送られたメッセージを処理している最中か (`InSendMessage`)。
    ///
    /// # 契約
    /// - 後: 降ろしていない送り手があれば真 @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&Replies<T>) -> bool)]
    pub const fn active(&self) -> bool {
        !self.senders.is_empty()
    }

    /// 降ろしていない送り手 (外側から)。
    ///
    /// # 契約
    /// - 後: 積んだ順の送り手 @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&Replies<T>) -> &[T])]
    pub fn senders(&self) -> &[T] {
        &self.senders
    }
}
