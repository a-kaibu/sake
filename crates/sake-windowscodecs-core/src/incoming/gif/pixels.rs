//! ゲームの流れの GIF の、最初の絵の画素の小塊を読む呼び順。
//!
//! 読み手は 4096 バイトの窓を通して終わりの 0 まで小塊を読む。窓の切れ目にかかる小塊は、持っている分を前に詰めて残りの大きさ
//! だけ読み足す。規則は Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの GIF」)。

use sake_save::Save;

use super::super::{Answer, Ask};
use super::{Held, WINDOW};

#[cfg(test)]
mod tests;

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 次に要る位置へ移った。
    #[save(1)]
    Sought,
    /// 窓を読んだ。
    #[save(2)]
    Read,
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 終わりの 0 まで読んだ。小塊の並びは、長さと終わりの 0 を含む。
    Done(Vec<u8>),
    /// 呼び出しが失敗したか、流れが途中で終わった。この形の答えは測っていない。
    Unmeasured,
}

/// 小塊を読む途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Blocks {
    /// 直前の呼び出し。
    #[save(1)]
    stage: Stage,
    /// 次の小塊の長さの位置。
    #[save(2)]
    next: u64,
    /// 流れの位置。
    #[save(3)]
    position: u64,
    /// 窓の先頭の位置。
    #[save(4)]
    from: u64,
    /// 窓。
    #[save(5)]
    window: Vec<u8>,
    /// 読んだ小塊の並び。
    #[save(6)]
    gathered: Vec<u8>,
    /// 長さを読んで、中身を `next` から読み足している小塊の長さ。
    #[save(7)]
    pending: Option<u8>,
}

/// `len` を位置の長さにする。
///
/// # 契約
/// - 後: 同じ値 @test(sake_windowscodecs_core::incoming::gif::pixels::tests::the_order_matches_windows)
fn wide(len: usize) -> u64 {
    match u64::try_from(len) {
        Ok(len) => len,
        Err(core::num::TryFromIntError { .. }) => u64::MAX,
    }
}

/// 読み始める所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// 小塊の並びの位置。
    pub data: u64,
    /// 窓の先頭の位置。
    pub from: u64,
    /// 読み手が持つ窓。流れはその終わりに居る。窓を持たない読み直しは空。
    pub window: Vec<u8>,
    /// 流れの位置。
    pub position: u64,
}

impl Blocks {
    /// 小塊の並びを読み始める。
    ///
    /// # 契約
    /// - 後: 窓にある分を読んで、要れば最初の呼び出し @test(sake_windowscodecs_core::incoming::gif::pixels::tests::the_order_matches_windows)
    #[must_use]
    pub fn new(start: Start) -> (Self, Step) {
        let Start { data, from, window, position } = start;
        let mut blocks = Self { stage: Stage::Read, next: data, position, from, window, gathered: Vec::new(), pending: None };
        let step = blocks.pursue();
        (blocks, step)
    }

    /// 呼び出しの答え `answer` の後。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、結果 @test(sake_windowscodecs_core::incoming::gif::pixels::tests::the_order_matches_windows) @test(sake_windowscodecs_core::incoming::gif::pixels::tests::failures_and_cut_files_stop)
    pub fn step(&mut self, answer: &Answer) -> Step {
        if answer.result & 0x8000_0000 != 0 {
            return Step::Unmeasured;
        }
        match self.stage {
            Stage::Sought => {
                self.position = self.next;
                self.from = self.next;
                self.window.clear();
                self.stage = Stage::Read;
                Step::Ask(Ask::Read { len: WINDOW })
            }
            Stage::Read => {
                if answer.bytes.is_empty() {
                    return Step::Unmeasured;
                }
                self.position = self.position.saturating_add(wide(answer.bytes.len()));
                self.window.extend_from_slice(&answer.bytes);
                self.pursue()
            }
        }
    }

    /// 読み終えた後の読み手の窓。使い終えた所 `used` は呼ぶ側が決める。
    ///
    /// # 契約
    /// - 後: 持っている窓と流れの位置 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    #[must_use]
    pub fn held_window(&self, used: u64) -> Held {
        Held { from: self.from, window: self.window.clone(), position: self.position, used }
    }

    /// 窓にある小塊を取り出して、足りなくなれば読み足す。
    ///
    /// # 契約
    /// - 後: 移動か読みの呼び出し、または読み終え @test(sake_windowscodecs_core::incoming::gif::pixels::tests::the_order_matches_windows)
    fn pursue(&mut self) -> Step {
        loop {
            let end = self.from.saturating_add(wide(self.window.len()));
            if let Some(length) = self.pending {
                let len = u64::from(length);
                let Some(block) = self.held(self.next, len).map(<[u8]>::to_vec) else { return Step::Unmeasured };
                self.gathered.push(length);
                self.gathered.extend(block);
                self.next = self.next.saturating_add(len);
                self.pending = None;
                continue;
            }
            let Some(length) = self.held(self.next, 1).and_then(<[u8]>::first).copied() else {
                if self.next != self.position || self.next != end {
                    self.stage = Stage::Sought;
                    return Step::Ask(Ask::Go { at: self.next });
                }
                self.from = self.next;
                self.window.clear();
                return self.read(WINDOW);
            };
            let whole = u64::from(length).saturating_add(1);
            if length == 0 {
                self.gathered.push(0);
                return Step::Done(core::mem::take(&mut self.gathered));
            }
            if let Some(block) = self.held(self.next, whole) {
                let block = block.to_vec();
                self.gathered.extend(block);
                self.next = self.next.saturating_add(whole);
                continue;
            }
            // 中身が窓の切れ目にかかる: 長さの後の、持っている分を前に詰めて残りを読む。
            let start = self.next.saturating_add(1);
            let Some(rest) = self.held(start, end.saturating_sub(start)).map(<[u8]>::to_vec) else { return Step::Unmeasured };
            let Ok(kept) = u32::try_from(rest.len()) else { return Step::Unmeasured };
            if self.position != end {
                return Step::Unmeasured;
            }
            self.pending = Some(length);
            self.next = start;
            self.from = start;
            self.window = rest;
            return self.read(WINDOW.saturating_sub(kept));
        }
    }

    /// 窓の `at` から `len` バイト。
    ///
    /// # 契約
    /// - 拒む: 窓に足りなければ `None` @test(sake_windowscodecs_core::incoming::gif::pixels::tests::the_order_matches_windows)
    fn held(&self, at: u64, len: u64) -> Option<&[u8]> {
        super::span(&self.window, self.from, at..at.checked_add(len)?)
    }

    /// `len` バイトの読み。
    ///
    /// # 契約
    /// - 後: 読みの呼び出し @test(sake_windowscodecs_core::incoming::gif::pixels::tests::the_order_matches_windows)
    const fn read(&mut self, len: u32) -> Step {
        self.stage = Stage::Read;
        Step::Ask(Ask::Read { len })
    }
}
