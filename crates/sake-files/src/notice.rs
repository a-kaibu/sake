//! 名前と内容に起きたことの知らせ。OS の層の見張り (Linux の inotify) が読む。
//!
//! 見張る者が居る間だけ、起きた順に残す。どの事がどの見張りへ届くかと、見張りの旗は OS の層が持つ。

use crate::store::Store;
use crate::{FileId, Files, Stamp, Touch};

/// ものそのものに起きたこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 内容を読んだ。
    Accessed,
    /// 内容を変えた。
    Modified,
    /// 権限・持ち主・時刻・属性・名前の数を変えた。
    Attributes,
    /// 開いた。
    Opened,
    /// 開いたものが無くなった。
    Closed {
        /// 書く向きに開いていたか。
        wrote: bool,
    },
    /// 名前を付け替えた。
    Moved,
    /// 名前も使うものも無くなって、消えた。
    Destroyed,
}

impl Change {
    /// 時刻を頼まれた値にしたことの知らせ方。読んだ時刻だけなら読んだこと、変えた時刻だけなら変えたこと、両方なら様子の変化。
    ///
    /// # 契約
    /// - 後: どちらも変えなければ知らせない @test(sake_files::notice::tests::setting_times_tells_what_was_asked)
    pub(crate) const fn of_touch(touch: Touch) -> Option<Change> {
        match (touch.accessed, touch.modified) {
            (Stamp::Keep, Stamp::Keep) => None,
            (Stamp::Keep, Stamp::Now | Stamp::At(_)) => Some(Change::Modified),
            (Stamp::Now | Stamp::At(_), Stamp::Keep) => Some(Change::Accessed),
            (Stamp::Now | Stamp::At(_), Stamp::Now | Stamp::At(_)) => Some(Change::Attributes),
        }
    }
}

/// ディレクトリの中の名前に起きたこと。付け替えの二つは、同じ `cookie` を持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// 名前ができた。
    Created,
    /// 名前を消した。
    Removed,
    /// 名前が出ていった。
    MovedFrom {
        /// 付け替えごとに違う番号。
        cookie: u32,
    },
    /// 名前が入ってきた。
    MovedTo {
        /// 付け替えごとに違う番号。
        cookie: u32,
    },
}

/// ものを引いた、ディレクトリと名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Under {
    /// ディレクトリ。
    pub directory: FileId,
    /// その中の名前。
    pub name: Vec<u8>,
    /// その名前は、もう消してある。
    pub unlinked: bool,
}

/// 知らせ一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// もの `file` に起きた。`under` があれば、そのディレクトリの中の出来事でもある。
    Object {
        /// もの。
        file: FileId,
        /// ディレクトリか。
        directory: bool,
        /// 引いた所。
        under: Option<Under>,
        /// 起きたこと。
        change: Change,
    },
    /// ディレクトリの中の名前に起きた。
    Entry {
        /// ディレクトリ。
        directory: FileId,
        /// 名前。
        name: Vec<u8>,
        /// 名前の指すものがディレクトリか。
        of_directory: bool,
        /// 起きたこと。
        entry: Entry,
    },
}

impl<S: Store> Files<S> {
    /// 知らせを残すかを決める。残すのをやめると、残っていた知らせは捨てる。
    ///
    /// # 契約
    /// - 後: `on` の間の出来事を [`Files::take_notices`] が返す @test(sake_files::notice::tests::nothing_is_kept_while_nobody_listens)
    pub fn keep_notices(&mut self, on: bool) {
        self.tree.listen(on);
    }

    /// 前に取り出してからの知らせを、起きた順に取り出す。
    ///
    /// # 契約
    /// - 後: 残っている知らせは無い @test(sake_files::notice::tests::nothing_is_kept_while_nobody_listens)
    pub fn take_notices(&mut self) -> Vec<Notice> {
        self.tree.take_notices()
    }
}

#[cfg(test)]
mod tests;
