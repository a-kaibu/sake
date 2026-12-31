//! inotify の一つの記述子: 見張りの表と、まだ読まれていない知らせの列 (`fs/notify/inotify`)。
//!
//! 何が起きたかは呼ぶ側が渡し、どの見張りへどの旗で届けるかと、列の並びをここで決める。`F` はファイルを区別するもの。

use std::collections::VecDeque;

use sake_num::len64;
use sake_ordered::BTreeMap;

use crate::errno::Errno;

mod record;
pub use self::record::{Flags, Mask, Setup};

/// 一つの列に積める知らせの数 (`/proc/sys/fs/inotify/max_queued_events`)。
pub const MOST_EVENTS: usize = 16_384;
/// 一つの記述子の見張りの数 (`max_user_watches` の下限)。
pub const MOST_WATCHES: usize = 8_192;
/// 持てる記述子の数 (`max_user_instances`)。
pub const MOST_INSTANCES: usize = 128;

/// 知らせの旗。
pub const ACCESS: u32 = 0x1;
/// 内容を変えた。
pub const MODIFY: u32 = 0x2;
/// 様子を変えた。
pub const ATTRIB: u32 = 0x4;
/// 書く向きで開いたものが無くなった。
pub const CLOSE_WRITE: u32 = 0x8;
/// 読むだけで開いたものが無くなった。
pub const CLOSE_NOWRITE: u32 = 0x10;
/// 開いた。
pub const OPEN: u32 = 0x20;
/// 名前が出ていった。
pub const MOVED_FROM: u32 = 0x40;
/// 名前が入ってきた。
pub const MOVED_TO: u32 = 0x80;
/// 名前ができた。
pub const CREATE: u32 = 0x100;
/// 名前を消した。
pub const DELETE: u32 = 0x200;
/// 見張っているものが消えた。
pub const DELETE_SELF: u32 = 0x400;
/// 見張っているものの名前を付け替えた。
pub const MOVE_SELF: u32 = 0x800;
/// 列があふれた。
pub const Q_OVERFLOW: u32 = 0x4000;
/// 見張りが無くなった。
pub const IGNORED: u32 = 0x8000;
/// ディレクトリの出来事。
pub const ISDIR: u32 = 0x4000_0000;

/// ディレクトリと、その中の名前。
#[derive(Clone, Copy, Debug)]
pub struct Under<'a, F> {
    /// ディレクトリ。
    pub directory: F,
    /// 名前。
    pub name: &'a [u8],
    /// その名前は、もう消してある。
    pub unlinked: bool,
}

/// 起きたこと一つ。
#[derive(Clone, Copy, Debug)]
pub struct Happening<'a, F> {
    /// 起きたもの。名前だけの出来事なら `None`。
    pub file: Option<F>,
    /// 引いた所。そのディレクトリの出来事でもある。
    pub under: Option<Under<'a, F>>,
    /// ディレクトリか。
    pub directory: bool,
    /// 旗一つ。
    pub bits: u32,
    /// 付け替えの二つの知らせを結ぶ番号。他は 0。
    pub cookie: u32,
}

/// 列の中の知らせ。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Event {
    watch: i32,
    mask: u32,
    cookie: u32,
    name: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Watch<F> {
    file: F,
    mask: Mask,
}

/// inotify の記述子一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance<F> {
    watches: BTreeMap<i32, Watch<F>>,
    numbers: BTreeMap<F, i32>,
    queue: VecDeque<Event>,
    /// 前に配った見張りの番号。番号はすぐには使い回さない。
    last: i32,
}

impl<F: Copy + Ord> Default for Instance<F> {
    fn default() -> Instance<F> {
        Instance { watches: BTreeMap::new(), numbers: BTreeMap::new(), queue: VecDeque::new(), last: 0 }
    }
}

impl<F: Copy + Ord> Instance<F> {
    /// `file` を `mask` で見張る。見張っていれば、旗を替える (`IN_MASK_ADD` なら足す)。
    ///
    /// # 契約
    /// - 拒む: `IN_MASK_CREATE` で見張っていれば `Errno::Exists`、見張りが多すぎれば `Errno::NoSpace`
    /// - 後: 見張りの番号。同じファイルは同じ番号 @test(sake_linux_core::inotify::tests::watching_again_keeps_the_number)
    pub fn watch(&mut self, file: F, mask: Mask) -> Result<i32, Errno> {
        if let Some(&number) = self.numbers.get(&file) {
            if mask.has(record::MASK_CREATE) {
                return Err(Errno::Exists);
            }
            if let Some(watch) = self.watches.get_mut(&number) {
                watch.mask = watch.mask.replaced_by(mask);
            }
            return Ok(number);
        }
        if self.watches.len() >= MOST_WATCHES {
            return Err(Errno::NoSpace);
        }
        let mut number = self.last;
        loop {
            number = if number == i32::MAX { 1 } else { number.saturating_add(1) };
            if !self.watches.contains_key(&number) {
                break;
            }
        }
        self.last = number;
        self.watches.insert(number, Watch { file, mask });
        self.numbers.insert(file, number);
        Ok(number)
    }

    /// 見張り `number` を解き、`IN_IGNORED` を積む。
    ///
    /// # 契約
    /// - 拒む: 無い番号は `Errno::Invalid`
    /// - 後: その見張りへの知らせはもう積まれない @test(sake_linux_core::inotify::tests::an_ignored_watch_says_so_once)
    pub fn unwatch(&mut self, number: i32) -> Result<(), Errno> {
        if !self.watches.contains_key(&number) {
            return Err(Errno::Invalid);
        }
        self.forget(number);
        Ok(())
    }

    /// 在る見張り `number` を解く。
    fn forget(&mut self, number: i32) {
        if let Some(watch) = self.watches.remove(&number) {
            self.numbers.remove(&watch.file);
            self.queued(Event { watch: number, mask: IGNORED, cookie: 0, name: Vec::new() });
        }
    }

    /// 起きたことを、見張っている所へ積む。ディレクトリの見張りが先。
    ///
    /// # 契約
    /// - 後: 旗を頼んだ見張りにだけ積む。一度だけの見張りは、積んだら解く @test(sake_linux_core::inotify::tests::the_directory_hears_before_the_file) @test(sake_linux_core::inotify::tests::a_oneshot_watch_hears_once)
    pub fn happened(&mut self, happening: Happening<'_, F>) {
        let directory = if happening.directory { ISDIR } else { 0 };
        if let Some(under) = happening.under {
            self.deliver(under.directory, Delivered { mask: happening.bits | directory, cookie: happening.cookie, name: under.name, unlinked: under.unlinked });
        }
        if let Some(file) = happening.file {
            self.deliver(file, Delivered { mask: happening.bits | directory, cookie: happening.cookie, name: &[], unlinked: false });
        }
    }

    /// 見張りが一つでもあるか。
    ///
    /// # 契約
    /// - 後: あれば、ファイルの出来事を残す必要がある @test(sake_linux_core::inotify::tests::an_ignored_watch_says_so_once)
    #[must_use]
    pub const fn watching(&self) -> bool {
        !self.watches.is_empty()
    }

    /// `file` が消えた。`IN_DELETE_SELF` を頼んでいれば積み、見張りを解く。
    ///
    /// # 契約
    /// - 後: `file` は見張られていない @test(sake_linux_core::inotify::tests::an_ignored_watch_says_so_once)
    pub fn destroyed(&mut self, file: F) {
        self.deliver(file, Delivered { mask: DELETE_SELF, cookie: 0, name: &[], unlinked: false });
        if let Some(&number) = self.numbers.get(&file) {
            self.forget(number);
        }
    }

    fn deliver(&mut self, file: F, delivered: Delivered<'_>) {
        let Some(&number) = self.numbers.get(&file) else { return };
        let Some(watch) = self.watches.get(&number).copied() else { return };
        if delivered.unlinked && watch.mask.has(record::EXCL_UNLINK) || !watch.mask.asks(delivered.mask) {
            return;
        }
        self.queued(Event { watch: number, mask: delivered.mask, cookie: delivered.cookie, name: delivered.name.to_vec() });
        if watch.mask.has(record::ONESHOT) {
            self.forget(number);
        }
    }
}

/// 一つの見張りへ届けるもの。
#[derive(Clone, Copy)]
struct Delivered<'a> {
    mask: u32,
    cookie: u32,
    name: &'a [u8],
    unlinked: bool,
}

mod queue;

#[cfg(test)]
mod tests;
