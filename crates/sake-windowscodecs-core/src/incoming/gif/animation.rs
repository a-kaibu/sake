//! ゲームの流れの GIF のデコーダーが、最初の絵を写すたびにすること。
//!
//! 初めの写しは作成で読んだ窓から画素の小塊を読み、読み終えた行より上へ戻る写しは画素の始まりから読み直す。窓だけで読み終える
//! 小さい絵は、どの行の写しも呼び順が決まる。それより大きい絵で呼び順を測ったのは、下の端まで写すときだけである。

use sake_save::Save;

use super::super::{Answer, Ask};
use super::Found;
use super::pixels::{Blocks, Start, Step};

#[cfg(test)]
mod tests;

/// 写す行の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Rows {
    /// 上の端の行。
    #[save(1)]
    pub top: u32,
    /// 下の端の次の行。
    #[save(2)]
    pub bottom: u32,
}

/// 写しで次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Copy {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 画素まで揃った、最初の絵だけのファイル。
    Ready(Vec<u8>),
    /// 呼び順を測っていない写し。
    Unmeasured,
}

/// ゲームの流れの GIF の、最初の絵の読み具合。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Animation {
    /// 作成で読んだ最初の絵。
    #[save(1)]
    found: Found,
    /// 読み終えた画素の小塊。まだ読んでいないか、読み直している間は `None`。
    #[save(2)]
    gathered: Option<Vec<u8>>,
    /// 読み足している途中。
    #[save(3)]
    fetching: Option<Blocks>,
    /// 画素が作成の窓に収まっている。
    #[save(4)]
    small: bool,
    /// 次に読み直さずに写せる行。
    #[save(5)]
    next: u32,
    /// 一度でも写した。
    #[save(6)]
    used: bool,
    /// 写している行。
    #[save(7)]
    rows: Rows,
}

impl Animation {
    /// 作成を終えたばかりの状態。
    ///
    /// # 契約
    /// - 後: 画素は読んでいない @test(sake_windowscodecs_core::incoming::gif::animation::tests::copies_follow_windows)
    #[must_use]
    pub const fn new(found: Found) -> Self {
        Self { found, gathered: None, fetching: None, small: false, next: 0, used: false, rows: Rows { top: 0, bottom: 0 } }
    }

    /// 画素の小塊の並び `blocks` を持つ、最初の絵だけのファイル。
    ///
    /// # 契約
    /// - 後: 画面の見出し、図形の制御、記述子、パレット、符号の大きさ、小塊、終わりの印 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_first_picture_makes_a_file)
    #[must_use]
    pub fn file(&self, blocks: &[u8]) -> Vec<u8> {
        let mut file = self.found.screen.clone();
        if let Some(control) = self.found.control {
            file.extend_from_slice(&[0x21, 0xf9, 4]);
            file.extend_from_slice(&control);
            file.push(0);
        }
        file.push(0x2c);
        file.extend_from_slice(&self.found.descriptor);
        file.extend_from_slice(&self.found.local);
        file.push(self.found.code);
        file.extend_from_slice(blocks);
        file.push(b';');
        file
    }

    /// 高さ `height` の絵の行 `rows` の写しを始める。
    ///
    /// # 契約
    /// - 拒む: 窓に収まらない絵の、下の端まででない写しは `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::animation::tests::partial_copies_of_a_large_picture_stop)
    /// - 後: 読み直さない写しは `Ready`、ほかは流れの呼び出し @test(sake_windowscodecs_core::incoming::gif::animation::tests::copies_follow_windows)
    pub fn copy(&mut self, rows: Rows, height: u32) -> Copy {
        self.rows = rows;
        let whole = rows.bottom >= height;
        if let Some(gathered) = &self.gathered
            && rows.top >= self.next
        {
            let file = self.file(gathered);
            self.next = rows.bottom;
            return Copy::Ready(file);
        }
        if self.used && !self.small && !whole {
            return Copy::Unmeasured;
        }
        let data = self.found.data();
        let held = match u64::try_from(self.found.window.len()) {
            Ok(held) => held,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        };
        let (blocks, step) = if self.used {
            // 読み直しは、流れがどこにあっても画素の始まりへ移る。
            Blocks::new(Start { data, from: data, window: Vec::new(), position: u64::MAX })
        } else {
            Blocks::new(Start { data, from: self.found.from, window: self.found.window.clone(), position: self.found.from.saturating_add(held) })
        };
        if !self.used {
            self.small = matches!(step, Step::Done(_));
            if !self.small && !whole {
                return Copy::Unmeasured;
            }
        }
        self.used = true;
        self.gathered = None;
        self.fetching = Some(blocks);
        self.pursue(step)
    }

    /// 流れの呼び出しの答え `answer` の後。
    ///
    /// # 契約
    /// - 拒む: 読み足していないか、失敗した呼び出しは `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::animation::tests::partial_copies_of_a_large_picture_stop)
    /// - 後: 次の呼び出しか、揃ったファイル @test(sake_windowscodecs_core::incoming::gif::animation::tests::copies_follow_windows)
    pub fn answered(&mut self, answer: &Answer) -> Copy {
        let Some(blocks) = self.fetching.as_mut() else { return Copy::Unmeasured };
        let step = blocks.step(answer);
        self.pursue(step)
    }

    /// 読み足しの次の一歩。
    ///
    /// # 契約
    /// - 後: 呼び出し、揃ったファイル、測っていない形のどれか @test(sake_windowscodecs_core::incoming::gif::animation::tests::copies_follow_windows)
    fn pursue(&mut self, step: Step) -> Copy {
        match step {
            Step::Ask(ask) => Copy::Ask(ask),
            Step::Done(gathered) => {
                let file = self.file(&gathered);
                self.gathered = Some(gathered);
                self.fetching = None;
                self.next = self.rows.bottom;
                Copy::Ready(file)
            }
            Step::Unmeasured => Copy::Unmeasured,
        }
    }
}
