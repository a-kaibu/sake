//! 別のスレッドから送られたメッセージの送り手と、その積み重ね。

#[cfg(kani)]
mod proofs;

use kome::ThreadId;
use sake_save::Save;

/// 受け手が手続きで処理している、別のスレッドから送られたメッセージの送り手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Sender {
    /// SendMessageA で送り、答えを待っているスレッド。
    #[save(1)]
    Waiting(#[save(1)] ThreadId),
    /// SendNotifyMessageA で送った (答えを待たない)。
    #[save(2)]
    Notify,
}

/// 送り手の種類 (InSendMessageEx が見る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderKind {
    /// SendMessageA で送り、答えを待っている。
    Waiting,
    /// SendMessageA で送ったスレッドが、もう終わっている。
    Exited,
    /// SendNotifyMessageA で送った。
    Notify,
}

impl Sender {
    /// 送り手の種類。
    ///
    /// # 契約
    /// - 後: [`Sender::Waiting`] は [`SenderKind::Waiting`]、[`Sender::Notify`] は [`SenderKind::Notify`] @test(sake::guests notify::the_default_host_matches_windows)
    #[must_use]
    pub const fn kind(self) -> SenderKind {
        match self {
            Sender::Waiting(_) => SenderKind::Waiting,
            Sender::Notify => SenderKind::Notify,
        }
    }
}

/// 別のスレッドから送られたメッセージを手続きで処理している間の送り手の積み重ね (入れ子の内側が後ろ)。送り手を
/// 積む・降ろす・先に答えるのはこの型だけで、降ろすときに一番内側の送り手と合わなければ断る。
#[derive(Debug, Save)]
pub struct Replies<T> {
    /// 送り手と、手続きが返る前に答えたか (ReplyMessage)。
    #[save(1)]
    senders: Vec<(T, bool)>,
}

impl<T: Copy + PartialEq> Default for Replies<T> {
    fn default() -> Replies<T> {
        Replies::new()
    }
}

impl<T: Copy + PartialEq> Replies<T> {
    /// 空の積み重ね。
    ///
    /// # 契約
    /// - 後: 送り手が無い @kani(user_replies_nest)
    #[must_use]
    pub const fn new() -> Replies<T> {
        Replies { senders: Vec::new() }
    }

    /// 送り手 `sender` のメッセージを手続きへ渡し始める。
    ///
    /// # 契約
    /// - 後: まだ答えていない `sender` が一番内側になる @kani(user_replies_nest)
    #[flux_rs::spec(fn(&mut Replies<T>, T))]
    pub fn begin(&mut self, sender: T) {
        self.senders.push((sender, false));
    }

    /// 一番内側の送り手へ、手続きが返る前に答える (ReplyMessage)。
    ///
    /// # 契約
    /// - 拒む: 送り手が無いか、もう答えていれば `None` で何も変えない @kani(user_replies_nest)
    /// - 後: 一番内側の送り手を答えたとし、その送り手を返す @kani(user_replies_nest)
    #[flux_rs::spec(fn(&mut Replies<T>) -> Option<T>)]
    pub fn reply(&mut self) -> Option<T> {
        match self.senders.last_mut() {
            Some((sender, replied)) if !*replied => {
                *replied = true;
                Some(*sender)
            }
            Some(_) | None => None,
        }
    }

    /// 送り手 `sender` のメッセージの手続きが返った。
    ///
    /// # 契約
    /// - 拒む: 一番内側の送り手が `sender` でなければ `None` で何も変えない @kani(user_replies_nest)
    /// - 後: 一番内側の `sender` を降ろし、先に答えていたかを返す @kani(user_replies_nest)
    #[flux_rs::spec(fn(&mut Replies<T>, T) -> Option<bool>)]
    pub fn end(&mut self, sender: T) -> Option<bool> {
        let (_, replied) = self.senders.last().copied().filter(|(last, _)| *last == sender)?;
        self.senders.pop();
        Some(replied)
    }

    /// 送られたメッセージを処理している最中か (`InSendMessage`)。
    ///
    /// # 契約
    /// - 後: 降ろしていない送り手があれば (先に答えていても) 真 @kani(user_replies_nest)
    #[must_use]
    pub const fn active(&self) -> bool {
        !self.senders.is_empty()
    }

    /// 降ろしていない送り手と、先に答えたか (外側から)。
    ///
    /// # 契約
    /// - 後: 積んだ順の送り手 @kani(user_replies_nest)
    #[must_use]
    pub fn senders(&self) -> &[(T, bool)] {
        &self.senders
    }

    /// 一番内側の送り手と、先に答えたか (`InSendMessageEx`)。
    ///
    /// # 契約
    /// - 後: 降ろしていない送り手があれば一番内側のもの、無ければ `None` @kani(user_replies_nest)
    #[must_use]
    pub fn innermost(&self) -> Option<(T, bool)> {
        self.senders.last().copied()
    }
}
