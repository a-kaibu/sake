//! ゲームの流れの BMP の画素を、写しの行ごとに読む呼び順。
//!
//! Windows は写しのたびに、矩形の上の行から順に、行の位置へ移って行のバイトだけを読む (docs/measured/windowscodecs.md の
//! 「ゲストの作った流れの BMP」)。

use sake_save::Save;

use super::{Answer, Ask};

#[cfg(test)]
mod tests;

/// 行を読む所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Layout {
    /// 画素の始まり。
    #[save(1)]
    pub first: u64,
    /// 絵の行の数。
    #[save(2)]
    pub height: u32,
    /// 下の行から並ぶか。
    #[save(3)]
    pub upward: bool,
    /// 次の行までのバイト数。
    #[save(4)]
    pub stride: u64,
    /// 行のバイト数。
    #[save(5)]
    pub row: u32,
}

/// 写しの行。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Span {
    /// 一番上の行。
    #[save(1)]
    pub top: u32,
    /// 行の数。
    #[save(2)]
    pub count: u32,
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scanned {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 全ての行を読んだ。
    Done,
    /// この HRESULT で写しを終える。読んだ行はある。
    Failed(u32),
    /// 頼んだより短い読み。Windows の答えは測っていない。
    Unmeasured,
}

/// 行を読む途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Lines {
    /// 行を読む所。
    #[save(1)]
    layout: Layout,
    /// 写しの行。
    #[save(2)]
    span: Span,
    /// 行の位置へ移ったか。
    #[save(3)]
    moved: bool,
    /// 読んだ行。上から順。
    #[save(4)]
    rows: Vec<Vec<u8>>,
}

impl Lines {
    /// `layout` の行のうち `span` を読み始める。
    ///
    /// # 契約
    /// - 前: `span` は一行以上で絵に収まる @caller
    /// - 後: 最初の呼び出しは一番上の行への移動 @test(sake_windowscodecs_core::incoming::lines::tests::rows_are_read_from_the_top_of_the_rectangle)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub fn new(layout: Layout, span: Span) -> (Self, Ask) {
        let lines = Self { layout, span, moved: false, rows: Vec::new() };
        let at = lines.position(span.top);
        (lines, Ask::Go { at })
    }

    /// 読んだ行。
    ///
    /// # 契約
    /// - 後: 上から順の、読み終えた行 @test(sake_windowscodecs_core::incoming::lines::tests::failures_keep_the_rows_read)
    ///
    /// 篩型で絞らない: 状態はどれでも
    #[must_use]
    pub fn rows(&self) -> &[Vec<u8>] {
        &self.rows
    }

    /// 直前の呼び出しの答えを受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 拒む: 頼んだより短い読みは `Unmeasured` @test(sake_windowscodecs_core::incoming::lines::tests::failures_keep_the_rows_read)
    /// - 後: 次の呼び出し、終わり、失敗のどれか @test(sake_windowscodecs_core::incoming::lines::tests::rows_are_read_from_the_top_of_the_rectangle)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
    pub fn step(&mut self, answer: &Answer) -> Scanned {
        if answer.result & 0x8000_0000 != 0 {
            return Scanned::Failed(answer.result);
        }
        if !self.moved {
            self.moved = true;
            return Scanned::Ask(Ask::Read { len: self.layout.row });
        }
        if u32::try_from(answer.bytes.len()) != Ok(self.layout.row) {
            return Scanned::Unmeasured;
        }
        self.rows.push(answer.bytes.clone());
        let Ok(read) = u32::try_from(self.rows.len()) else { return Scanned::Unmeasured };
        if read >= self.span.count {
            return Scanned::Done;
        }
        self.moved = false;
        Scanned::Ask(Ask::Go { at: self.position(self.span.top.saturating_add(read)) })
    }

    /// 上から `y` 番目の行の位置。
    ///
    /// # 契約
    /// - 後: 下の行から並ぶ絵は後ろから数える @test(sake_windowscodecs_core::incoming::lines::tests::rows_are_read_from_the_top_of_the_rectangle)
    ///
    /// 篩型で絞らない: 行はどの値でも
    fn position(&self, y: u32) -> u64 {
        let line = if self.layout.upward { self.layout.height.saturating_sub(1).saturating_sub(y) } else { y };
        self.layout.first.saturating_add(u64::from(line).saturating_mul(self.layout.stride))
    }
}
