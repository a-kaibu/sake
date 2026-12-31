//! ゲームの流れの GIF のデコーダーが、絵を数え、絵を選び、画素を写すたびにすること。
//!
//! 読み手は窓を一つ持ち、流れを前へ読み進める。使い終えた所より後で窓の中にあるバイトは読み直さず、ほかはそこへ移って読む。
//! 絵の数と後ろの絵は、知っている最後の絵の画素から塊をたどって調べる。規則は Windows 実機で測った
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの GIF」)。

use sake_save::Save;

use super::super::Ask;
use super::pixels::Blocks;
use super::bytes::wide;
use super::loading::Listed;
use super::{Found, Held, Loaded, Walk};

mod copying;
mod walking;
#[cfg(test)]
mod tests;

/// 写す行の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Rows {
    /// 上の端の行。
    pub top: u32,
    /// 下の端の次の行。
    pub bottom: u32,
}

/// 写す絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// 絵の番号。
    pub index: u32,
    /// 絵の高さ。
    pub height: u32,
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
    /// 尋ねた絵の手前で、塊が流れの終わりで切れていた。
    Short,
    /// 画素まで揃った、写す絵だけのファイル。
    Ready(Vec<u8>),
    /// 画素の読みが失敗した絵の写し。写す行は全部 0。
    Blank,
    /// 呼び順を測っていない。
    Unmeasured,
}

/// 塊をたどって調べていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Goal {
    /// 絵の数。
    Count,
    /// この番号の絵。
    Frame(u32),
}

/// 塊をたどる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Walking {
    /// たどる読み手。
    walk: Walk,
    /// 調べていること。
    goal: Goal,
    /// この呼び出しで絵を通った。
    passed: bool,
}

/// ゲームの流れの GIF の読み具合。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Animation {
    /// 作成で読んだ最初の絵。
    found: Found,
    /// 読み終えた画素の小塊。まだ読んでいないか、読み直している間は `None`。
    gathered: Option<Vec<u8>>,
    /// 画素を読み足している途中。
    fetching: Option<Blocks>,
    /// `gathered` の絵の画素が窓に収まっていた。
    small: bool,
    /// 読み直さずに写せる次の行。
    next: u32,
    /// 一度でも写した。
    used: bool,
    /// 写している行。
    rows: Rows,
    /// 二枚目からの絵。窓と画面の見出しは持たない。
    later: Vec<Found>,
    /// 終わりの印まで調べた。
    counted: bool,
    /// OnLoad で読んだ塊の中身の並び。
    listed: Option<Vec<Listed>>,
    /// 読み手の窓。まだ読み進めていなければ、作成の窓。
    held: Option<Held>,
    /// `gathered` か `fetching` の絵の番号。
    target: u32,
    /// 塊をたどる途中。
    walking: Option<Walking>,
    /// `target` の絵の画素の読みが失敗した。
    failed: bool,
    /// OnLoad で作った。数え直しも塊の中身を読む。
    loading: bool,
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
        Self { found, gathered: None, fetching: None, small: false, next: 0, used: false, rows: Rows { top: 0, bottom: 0 }, later: Vec::new(), counted: false, listed: None, held: None, target: 0, walking: None, failed: false, loading: false }
    }

    /// OnLoad の作成を終えたばかりの状態。
    ///
    /// # 契約
    /// - 後: 作成で調べた絵を知っている @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    #[must_use]
    pub fn loaded(loaded: Loaded) -> Self {
        let mut animation = Self::new(loaded.first);
        animation.later = loaded.later;
        animation.counted = loaded.counted;
        animation.listed = loaded.listed;
        animation.held = Some(loaded.held);
        animation.loading = true;
        animation
    }

    /// OnLoad で読んだ塊の中身の並び。OnDemand か、終わりまで調べていなければ無い。
    ///
    /// # 契約
    /// - 後: 並び @test(sake::guests wicgifmeta::the_default_host_matches_windows)
    #[must_use]
    pub fn listed(&self) -> Option<&[Listed]> {
        self.listed.as_deref()
    }

    /// 塊の読み手の元になる区画の並び。OnLoad は作成で読んだもの、OnDemand は通り過ぎたもの。OnLoad で終わりまで調べていなければ無い。
    ///
    /// # 契約
    /// - 後: 並び @test(sake::guests wicgifdemand::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn parts(&self) -> Option<Vec<&Listed>> {
        if self.loading {
            return self.listed().map(|listed| listed.iter().collect());
        }
        Some(core::iter::once(&self.found).chain(&self.later).flat_map(|found| &found.blocks).collect())
    }

    /// 番目 `index` の区画。
    ///
    /// # 契約
    /// - 後: [`Animation::parts`] の番目 @test(sake_windowscodecs_core::metadata::fetching::tests::a_fetched_block_is_remembered)
    #[must_use]
    pub(crate) fn part(&self, index: u32) -> Option<&Listed> {
        let index = usize::try_from(index).ok()?;
        self.parts()?.get(index).copied()
    }

    /// 番目 `index` の、通り過ぎた区画。
    ///
    /// # 契約
    /// - 後: OnDemand の番目 @test(sake_windowscodecs_core::metadata::fetching::tests::a_fetched_block_is_remembered)
    pub(crate) fn part_mut(&mut self, index: u32) -> Option<&mut Listed> {
        let index = usize::try_from(index).ok()?;
        core::iter::once(&mut self.found).chain(&mut self.later).flat_map(|found| &mut found.blocks).nth(index)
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
}
