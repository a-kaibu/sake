//! パイプの中身: 入っているバイトと、それを分けて持つページ。
//!
//! Linux のパイプは 16 個のページの列で、書いた長さの端数だけが最後のページの続きに入り、残りはいつも新しいページに入る。
//! どこまで入るかと、途中で触れられない番地に当たったときにどこまで進むかは、この分かれ方で決まる。

use std::collections::VecDeque;

use crate::store::{PAGE_LEN, split};
use crate::times::{Time, Times};
use crate::{Answer, Case, Failure};

/// 作ったばかりのパイプの権限 (持ち主だけが読み書きできる)。
const NEW_MODE: u16 = 0o600;

/// パイプに入る量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capacity {
    /// 確かめてあるバイト数。超える使い方は止める。
    Known(usize),
    /// この数のページ。
    Pages(usize),
}

/// パイプのページ一つの、使っている所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Page {
    /// 読み終えた所。
    from: usize,
    /// 残っている長さ (1 以上)。
    len: usize,
    /// 後の書き込みの端数が続きに入るか。
    grows: bool,
}

/// これから書く長さのうち、待たずに入る分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 最後のページの続きに入る長さ。
    merged: usize,
    /// 入る長さの全て。
    pub total: usize,
}

impl Room {
    /// 書く内容の始めの `reached` バイトだけに触れられるときに、パイプへ入る長さ。
    ///
    /// # 契約
    /// - 後: `reached` か `total` までに写し終えるページの長さの合計 @test(pipes_match_linux)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(Self, usize) -> usize)]
    #[must_use]
    pub const fn whole(self, reached: usize) -> usize {
        let Some(past) = reached.checked_sub(self.merged) else { return 0 };
        let pages = self.merged.saturating_add(past.saturating_sub(past % PAGE_LEN));
        if pages < self.total { pages } else { self.total }
    }
}

/// パイプ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pipe {
    waiting: VecDeque<u8>,
    pages: VecDeque<Page>,
    /// 時刻。名前の無いパイプの読み書きは、時刻を変えない (Linux 6.14 から。それまでは変えた)。
    pub(crate) times: Times,
    /// 権限。
    pub(crate) mode: u16,
    /// 読む側の、開いたものがあるか。
    pub(crate) read: bool,
    /// 書く側の、開いたものがあるか。
    pub(crate) write: bool,
}

impl Pipe {
    /// 両側が開いた、空のパイプ。
    ///
    /// # 契約
    /// - 後: 空で、両側が開いている
    pub(crate) const fn new(now: Time) -> Pipe {
        Pipe { waiting: VecDeque::new(), pages: VecDeque::new(), times: Times::new(now), mode: NEW_MODE, read: true, write: true }
    }

    /// 入っているバイト数。
    ///
    /// # 契約
    /// - 後: 書いてまだ読んでいない長さ
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// 空いているページの数。
    ///
    /// # 契約
    /// - 拒む: 入る量を確かめていないパイプが一杯なら、確かめていない使い方として止める
    /// - 後: 新しいページをこの数だけ足せる
    ///
    /// 篩型で絞らない: 上限はどの値でも
    #[flux_rs::spec(fn(&Self, Capacity) -> Result<usize, Failure>)]
    pub(crate) fn free(&self, capacity: Capacity) -> Answer<usize> {
        match capacity {
            Capacity::Known(limit) if self.waiting.len() < limit => Ok(1),
            Capacity::Known(_) => Err(Failure::Unmeasured(Case::FullPipe)),
            Capacity::Pages(count) => Ok(count.saturating_sub(self.pages.len())),
        }
    }

    /// `len` バイトを書くときに、待たずに入る分。
    ///
    /// # 契約
    /// - 拒む: 入る量を確かめていないパイプに入り切らなければ、確かめていない使い方として止める
    /// - 後: 端数 (ページの大きさで割った余り) は最後のページに収まればその続きに、残りは空いているページに入る @test(pipes_match_linux)
    ///
    /// 篩型で絞らない: 長さと上限はどの値でも
    #[flux_rs::spec(fn(&Self, usize, Capacity) -> Result<Room, Failure>)]
    pub(crate) fn vacancy(&self, len: usize, capacity: Capacity) -> Answer<Room> {
        let odd = len % PAGE_LEN;
        let merged = match self.pages.back() {
            Some(last) if last.grows && last.from.saturating_add(last.len).saturating_add(odd) <= PAGE_LEN => odd,
            Some(_) | None => 0,
        };
        let total = match capacity {
            Capacity::Known(limit) if self.waiting.len().saturating_add(len) <= limit => len,
            Capacity::Known(_) => return Err(Failure::Unmeasured(Case::FullPipe)),
            Capacity::Pages(_) => {
                let new = self.free(capacity)?.saturating_mul(PAGE_LEN);
                merged.saturating_add(len.saturating_sub(merged).min(new))
            }
        };
        Ok(Room { merged, total })
    }

    /// `room` の分かれ方で、後ろへ書く。
    ///
    /// # 契約
    /// - 後: `data` の全てが後ろに入る
    /// - 変える: self
    ///
    /// 篩型で絞らない: 内容はどの長さでも
    #[flux_rs::spec(fn(&mut Self, &[u8], Room))]
    pub(crate) fn push(&mut self, data: &[u8], room: Room) {
        self.waiting.extend(data);
        let merged = room.merged.min(data.len());
        if let Some(last) = self.pages.back_mut() {
            last.len = last.len.saturating_add(merged);
        }
        for page in data.get(merged..).unwrap_or(&[]).chunks(PAGE_LEN) {
            self.pages.push_back(Page { from: 0, len: page.len(), grows: true });
        }
    }

    /// ファイルの `at` からのページを、写さずに並べたものとして後ろへ入れる。
    ///
    /// # 契約
    /// - 後: 入った長さ。ファイルのページの境目ごとに一つのページを使い、空きが無くなれば止まる。後の書き込みはその続きに入らない @test(pipes_match_linux)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置と空きはどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8], u64, usize) -> usize)]
    pub(crate) fn lay(&mut self, data: &[u8], at: u64, free: usize) -> usize {
        let (_, mut from) = split(at);
        let mut rest = data;
        for _ in 0..free {
            let (page, after) = rest.split_at(rest.len().min(PAGE_LEN.saturating_sub(from)));
            if page.is_empty() {
                break;
            }
            self.waiting.extend(page);
            self.pages.push_back(Page { from: 0, len: page.len(), grows: false });
            (rest, from) = (after, 0);
        }
        data.len().saturating_sub(rest.len())
    }

    /// 先頭のページに残っている内容を写す。読んだことにはしない。
    ///
    /// # 契約
    /// - 後: 写した長さ。`out` に入るだけの、先頭のページの残り @test(pipes_match_linux)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&Self, &mut [u8]) -> usize)]
    pub(crate) fn look(&self, out: &mut [u8]) -> usize {
        let count = self.pages.front().map_or(0, |page| page.len).min(out.len());
        for (to, from) in out.iter_mut().zip(self.waiting.iter().take(count)) {
            *to = *from;
        }
        count
    }

    /// 前から読む。
    ///
    /// # 契約
    /// - 後: 読んだ長さ。`out` に入るだけの前の部分
    /// - 変える: self, out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut [u8]) -> usize)]
    pub(crate) fn take(&mut self, out: &mut [u8]) -> usize {
        let count = self.waiting.len().min(out.len());
        for (to, from) in out.iter_mut().zip(self.waiting.drain(..count)) {
            *to = from;
        }
        let mut left = count;
        while let Some(page) = self.pages.front_mut() {
            if left < page.len {
                page.from = page.from.saturating_add(left);
                page.len = page.len.saturating_sub(left);
                break;
            }
            left = left.saturating_sub(page.len);
            self.pages.pop_front();
        }
        count
    }

    /// ページの長さの合計が、入っているバイト数と合うか。
    ///
    /// # 契約
    /// - 後: 合い、空のページが無ければ真
    pub(crate) fn is_whole(&self) -> bool {
        self.pages.iter().map(|page| page.len).sum::<usize>() == self.waiting.len() && self.pages.iter().all(|page| page.len > 0)
    }
}
