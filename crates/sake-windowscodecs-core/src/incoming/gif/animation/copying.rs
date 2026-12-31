//! 写しの側: 画素を読み足して、写す絵だけのファイルを作る。

use super::super::super::Answer;
use super::super::bytes::wide;
use super::super::pixels::{Blocks, Start, Step as Pulled};
use super::super::{Found, Held};
use super::{Animation, Rows, Step, Target, headed};

impl Animation {
    /// `index` 番の絵の画素の小塊の並び `blocks` を持つ、その絵だけのファイル。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `Unmeasured`
    /// - 後: 画面の見出し、絵の見出し、小塊、終わりの印 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_first_picture_makes_a_file)
    fn picture(&self, index: u32, blocks: &[u8]) -> Step {
        let Some(frame) = self.frame(index) else { return Step::Unmeasured };
        let mut file = self.found.screen.clone();
        headed(&mut file, frame);
        file.extend_from_slice(blocks);
        file.push(b';');
        Step::Ready(file)
    }

    /// `target` の絵の行 `rows` の写しを始める。
    ///
    /// # 契約
    /// - 拒む: 知らない番号と、窓に収まらない絵の下の端まででない写しは `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::animation::tests::partial_copies_of_a_large_picture_stop)
    /// - 後: 画素の読みが失敗した絵の、下へ進む写しは読まずに `Blank` @test(sake_windowscodecs_core::incoming::gif::animation::tests::a_failed_pixel_read_leaves_zeros)
    /// - 後: 読み直さない写しは `Ready`、ほかは流れの呼び出し @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    pub fn copy(&mut self, target: Target, rows: Rows) -> Step {
        let Target { index, height } = target;
        self.rows = rows;
        let whole = rows.bottom >= height;
        let cached = self.target == index;
        if cached && self.failed && rows.top >= self.next {
            self.next = rows.bottom;
            return Step::Blank;
        }
        if cached
            && let Some(gathered) = &self.gathered
            && rows.top >= self.next
        {
            let made = self.picture(index, gathered);
            self.next = rows.bottom;
            return made;
        }
        let Some(data) = self.frame(index).map(Found::data) else { return Step::Unmeasured };
        let held = self.window();
        let (blocks, step) = if held.reaches(data) {
            Blocks::new(Start { data, from: held.from, window: held.window, position: held.position })
        } else {
            // 読み直しは、流れがどこにあっても画素の始まりへ移る。
            Blocks::new(Start { data, from: data, window: Vec::new(), position: u64::MAX })
        };
        let immediate = matches!(step, Pulled::Done(_));
        if !(whole || immediate || cached && self.small) {
            return Step::Unmeasured;
        }
        self.small = immediate || (cached && self.small);
        self.used = true;
        self.failed = false;
        self.target = index;
        self.gathered = None;
        self.fetching = Some(blocks);
        self.pulled(step)
    }

    /// 流れの呼び出しの答え `answer` の後。
    ///
    /// # 契約
    /// - 拒む: 読み足していないか、失敗した呼び出しは `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::animation::tests::partial_copies_of_a_large_picture_stop)
    /// - 後: 次の呼び出しか、結果 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    pub fn answered(&mut self, answer: &Answer) -> Step {
        if let Some(walking) = self.walking.as_mut() {
            let step = walking.walk.step(answer);
            return self.walked(step);
        }
        let Some(blocks) = self.fetching.as_mut() else { return Step::Unmeasured };
        let step = blocks.step(answer);
        self.pulled(step)
    }

    /// 画素の読み足しの次の一歩。
    ///
    /// # 契約
    /// - 後: 呼び出し、揃ったファイル、測っていない形のどれか @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    fn pulled(&mut self, step: Pulled) -> Step {
        match step {
            Pulled::Ask(ask) => Step::Ask(ask),
            Pulled::Done(gathered) => {
                let Some(data) = self.frame(self.target).map(Found::data) else { return Step::Unmeasured };
                let Some(blocks) = self.fetching.take() else { return Step::Unmeasured };
                self.held = Some(blocks.held_window(data.saturating_add(wide(gathered.len()))));
                let made = self.picture(self.target, &gathered);
                self.gathered = Some(gathered);
                self.next = self.rows.bottom;
                made
            }
            Pulled::Failed => self.blanked(),
            Pulled::Unmeasured => Step::Unmeasured,
        }
    }

    /// 画素の読みが失敗した後。読み手は窓を失い、流れは画素の始まりに居る。
    ///
    /// # 契約
    /// - 拒む: 1 つの窓に収まらないかもしれない大きさの絵は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::animation::tests::a_failed_pixel_read_leaves_zeros)
    /// - 後: `Blank` @test(sake_windowscodecs_core::incoming::gif::animation::tests::a_failed_pixel_read_leaves_zeros)
    fn blanked(&mut self) -> Step {
        let Some(frame) = self.frame(self.target) else { return Step::Unmeasured };
        if !frame.fits() {
            return Step::Unmeasured;
        }
        let data = frame.data();
        self.held = Some(Held { from: data, window: Vec::new(), position: data, used: data });
        self.fetching = None;
        self.failed = true;
        self.next = self.rows.bottom;
        Step::Blank
    }
}
