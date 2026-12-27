//! ゲームの流れの PNG の、画素の読み具合。

use std::rc::Rc;

use sake_image::{Picture, Tally};
use sake_save::Save;

use crate::incoming::pixels::Fetching;

/// 画素の塊の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// 塊の位置。
    pub at: u64,
    /// 中身の長さ。
    pub len: u32,
}

/// ゲームの流れのデコーダーの、画素の読み具合。
#[derive(Clone, Debug, Save)]
pub struct Idat {
    /// 初めの画素の塊の位置。
    pub at: u64,
    /// その中身の長さ。
    pub len: u32,
    /// 読み足している途中。まだ読んでいないか、初めから読み直すなら `None`。
    pub fetching: Option<Fetching>,
    /// 次に読み直さずに写せる行。
    pub next: u32,
    /// 読んだ中身から出せるバイト数。
    #[save(skip = Tally::default())]
    pub tally: Tally,
    /// 読んだ中身の絵と、作ったときの中身の長さ。
    #[save(skip = None)]
    pub picture: Option<(usize, Rc<Picture>)>,
    /// 流れの大きさ。塊の中身はここまで。
    pub size: u64,
}

impl Idat {
    /// 画素の塊 `first` から読むデコーダーの、まだ何も読んでいない状態。
    ///
    /// # 契約
    /// - 後: 何も読んでいない @test(sake::guests wicpixels::the_default_host_matches_windows)
    #[must_use]
    pub fn new(first: Chunk, size: u64) -> Idat {
        Idat { at: first.at, len: first.len, fetching: None, next: 0, tally: Tally::default(), picture: None, size }
    }

    /// 読んだ中身を捨てて、次は初めから読む。
    ///
    /// # 契約
    /// - 後: [`Idat::new`] と同じ @test(sake::guests wicpixels::the_default_host_matches_windows)
    pub fn restart(&mut self) {
        *self = Idat::new(Chunk { at: self.at, len: self.len }, self.size);
    }
}
