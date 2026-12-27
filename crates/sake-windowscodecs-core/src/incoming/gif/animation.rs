//! ゲームの流れの GIF のデコーダーが、絵を数え、絵を選び、画素を写すたびにすること。
//!
//! 読み手は窓を一つ持ち、流れを前へ読み進める。使い終えた所より後で窓の中にあるバイトは読み直さず、ほかはそこへ移って読む。
//! 絵の数と後ろの絵は、知っている最後の絵の画素から塊をたどって調べる。規則は Windows 実機で測った
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの GIF」)。

use sake_save::Save;

use super::super::{Answer, Ask};
use super::pixels::{Blocks, Start, Step as Pulled};
use super::{Found, Held, Step as Walked, Walk};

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

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 尋ねた数か絵が分かった。
    Known,
    /// 尋ねた絵は無い。
    Missing,
    /// 画素まで揃った、写す絵だけのファイル。
    Ready(Vec<u8>),
    /// 呼び順を測っていない。
    Unmeasured,
}

/// 塊をたどって調べていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Goal {
    /// 絵の数。
    #[save(1)]
    Count,
    /// この番号の絵。
    #[save(2)]
    Frame(#[save(1)] u32),
}

/// 塊をたどる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Walking {
    /// たどる読み手。
    #[save(1)]
    walk: Walk,
    /// 調べていること。
    #[save(2)]
    goal: Goal,
    /// この呼び出しで絵を通った。
    #[save(3)]
    passed: bool,
}

/// ゲームの流れの GIF の読み具合。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Animation {
    /// 作成で読んだ最初の絵。
    #[save(1)]
    found: Found,
    /// 読み終えた画素の小塊。まだ読んでいないか、読み直している間は `None`。
    #[save(2)]
    gathered: Option<Vec<u8>>,
    /// 画素を読み足している途中。
    #[save(3)]
    fetching: Option<Blocks>,
    /// `gathered` の絵の画素が窓に収まっていた。
    #[save(4)]
    small: bool,
    /// 読み直さずに写せる次の行。
    #[save(5)]
    next: u32,
    /// 一度でも写した。
    #[save(6)]
    used: bool,
    /// 写している行。
    #[save(7)]
    rows: Rows,
    /// 二枚目からの絵。窓と画面の見出しは持たない。
    #[save(8, absent = Vec::new())]
    later: Vec<Found>,
    /// 終わりの印まで調べた。
    #[save(9, absent = false)]
    counted: bool,
    /// 読み手の窓。まだ読み進めていなければ、作成の窓。
    #[save(10, absent = None)]
    held: Option<Held>,
    /// `gathered` か `fetching` の絵の番号。
    #[save(11, absent = 0)]
    target: u32,
    /// 塊をたどる途中。
    #[save(12, absent = None)]
    walking: Option<Walking>,
}

/// 長さを位置の長さにする。
///
/// # 契約
/// - 後: 同じ値 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
fn wide(len: usize) -> u64 {
    match u64::try_from(len) {
        Ok(len) => len,
        Err(core::num::TryFromIntError { .. }) => u64::MAX,
    }
}

/// 絵の番号にする。
///
/// # 契約
/// - 後: 同じ値 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
fn number(len: usize) -> u32 {
    match u32::try_from(len) {
        Ok(len) => len,
        Err(core::num::TryFromIntError { .. }) => u32::MAX,
    }
}

/// 絵の区切りから符号の大きさまでを `file` に足す。
///
/// # 契約
/// - 後: 図形の制御、記述子、パレット、符号の大きさ @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_first_picture_makes_a_file)
fn headed(file: &mut Vec<u8>, frame: &Found) {
    if let Some(control) = frame.control {
        file.extend_from_slice(&[0x21, 0xf9, 4]);
        file.extend_from_slice(&control);
        file.push(0);
    }
    file.push(0x2c);
    file.extend_from_slice(&frame.descriptor);
    file.extend_from_slice(&frame.local);
    file.push(frame.code);
}

impl Animation {
    /// 作成を終えたばかりの状態。
    ///
    /// # 契約
    /// - 後: 画素は読んでいない @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    #[must_use]
    pub const fn new(found: Found) -> Self {
        Self { found, gathered: None, fetching: None, small: false, next: 0, used: false, rows: Rows { top: 0, bottom: 0 }, later: Vec::new(), counted: false, held: None, target: 0, walking: None }
    }

    /// 知っている絵の数。
    ///
    /// # 契約
    /// - 後: 最初の絵と、調べた後ろの絵 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    #[must_use]
    pub fn frames(&self) -> u32 {
        number(self.later.len()).saturating_add(1)
    }

    /// `index` 番の絵。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    fn frame(&self, index: u32) -> Option<&Found> {
        match index.checked_sub(1) {
            None => Some(&self.found),
            Some(at) => self.later.get(usize::try_from(at).ok()?),
        }
    }

    /// 知っている絵を全部持つ、画素の無いファイル。
    ///
    /// # 契約
    /// - 後: 画面の見出し、絵ごとの見出しと空の小塊、終わりの印 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_first_picture_makes_a_file)
    #[must_use]
    pub fn outline(&self) -> Vec<u8> {
        let mut file = self.found.screen.clone();
        for frame in core::iter::once(&self.found).chain(&self.later) {
            headed(&mut file, frame);
            file.push(0);
        }
        file.push(b';');
        file
    }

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

    /// 読み手の窓。
    ///
    /// # 契約
    /// - 後: 読み進めた窓、無ければ作成の窓。保存を写したばかりの古い状態は窓を使わない @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    fn window(&self) -> Held {
        if let Some(held) = &self.held {
            return held.clone();
        }
        let position = self.found.from.saturating_add(wide(self.found.window.len()));
        let used = if self.used { u64::MAX } else { self.found.data() };
        Held { from: self.found.from, window: self.found.window.clone(), position, used }
    }

    /// 絵の数を調べる。
    ///
    /// # 契約
    /// - 後: 調べ終えていれば `Known`、ほかは最後の絵の画素から塊をたどる @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    pub fn count(&mut self) -> Step {
        if self.counted {
            return Step::Known;
        }
        self.onwards(Goal::Count, false)
    }

    /// `index` 番の絵を選ぶ。
    ///
    /// # 契約
    /// - 拒む: 数え終えた後の無い番号は `Missing`
    /// - 後: 知っている絵は `Known`、ほかは塊をたどる @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    pub fn seek(&mut self, index: u32) -> Step {
        if index < self.frames() {
            return Step::Known;
        }
        if self.counted {
            return Step::Missing;
        }
        self.onwards(Goal::Frame(index), false)
    }

    /// 知っている最後の絵の画素を飛ばして、次の絵へ向かう。
    ///
    /// # 契約
    /// - 後: 次にすること @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    fn onwards(&mut self, goal: Goal, passed: bool) -> Step {
        let Some(data) = self.frame(number(self.later.len())).map(Found::data) else { return Step::Unmeasured };
        let held = self.window();
        let (walk, step) = Walk::onwards(self.found.screen.clone(), held, data);
        self.walking = Some(Walking { walk, goal, passed });
        self.walked(step)
    }

    /// 塊をたどる次の一歩。
    ///
    /// # 契約
    /// - 拒む: 無い絵を、ほかの絵を通って尋ねた形と、流れの呼び出しの失敗は `Unmeasured`
    /// - 後: 呼び出し、分かった、無い、のどれか @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    fn walked(&mut self, step: Walked) -> Step {
        let Some(mut walking) = self.walking.take() else { return Step::Unmeasured };
        match step {
            Walked::Ask(ask) => {
                self.walking = Some(walking);
                Step::Ask(ask)
            }
            Walked::Found(mut found) => {
                self.held = Some(Held { from: found.from, window: core::mem::take(&mut found.window), position: walking.walk.position, used: found.data() });
                found.screen = Vec::new();
                self.later.push(found);
                if walking.goal == Goal::Frame(number(self.later.len())) {
                    return Step::Known;
                }
                self.onwards(walking.goal, true)
            }
            Walked::Ended => {
                // 無い絵を尋ねて終わりの印を見ても、Windows は数え終えたことにしない。
                self.counted |= walking.goal == Goal::Count;
                let walk = &mut walking.walk;
                let used = walk.block.saturating_add(1);
                self.held = Some(Held { from: walk.from, window: core::mem::take(&mut walk.window), position: walk.position, used });
                match walking.goal {
                    Goal::Count => Step::Known,
                    // 絵を通って終わりの印を見た後の Windows は、中身の無い絵を返す。
                    Goal::Frame(_) if walking.passed => Step::Unmeasured,
                    Goal::Frame(_) => Step::Missing,
                }
            }
            Walked::Failed(_) | Walked::Unmeasured => Step::Unmeasured,
        }
    }

    /// `index` 番の、高さ `height` の絵の行 `rows` の写しを始める。
    ///
    /// # 契約
    /// - 拒む: 知らない番号と、窓に収まらない絵の下の端まででない写しは `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::animation::tests::partial_copies_of_a_large_picture_stop)
    /// - 後: 読み直さない写しは `Ready`、ほかは流れの呼び出し @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    pub fn copy(&mut self, index: u32, rows: Rows, height: u32) -> Step {
        self.rows = rows;
        let whole = rows.bottom >= height;
        let cached = self.target == index;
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
        if !whole && !immediate && !(cached && self.small) {
            return Step::Unmeasured;
        }
        self.small = immediate || (cached && self.small);
        self.used = true;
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
            Pulled::Unmeasured => Step::Unmeasured,
        }
    }
}
