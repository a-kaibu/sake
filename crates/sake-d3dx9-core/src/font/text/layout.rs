//! 並びを行に分けて、矩形の中の位置を決める。
//!
//! d3dx9_43 の手順の静的な読み取りを、Windows 実機の Draw の引数と寸法 (guest/d3dxdraw.golden) で確かめた。

use sake_save::Save;

use super::runs::Kind;

/// DT_CENTER。
pub const CENTER: u32 = 0x1;
/// DT_RIGHT。
pub const RIGHT: u32 = 0x2;
/// DT_VCENTER。
pub const VCENTER: u32 = 0x4;
/// DT_BOTTOM。
pub const BOTTOM: u32 = 0x8;
/// DT_WORDBREAK。
pub const WORDBREAK: u32 = 0x10;
/// DT_SINGLELINE。
pub const SINGLELINE: u32 = 0x20;
/// DT_EXPANDTABS。
pub const EXPANDTABS: u32 = 0x40;
/// DT_NOCLIP。
pub const NOCLIP: u32 = 0x100;
/// DT_CALCRECT。
pub const CALCRECT: u32 = 0x400;
/// 右から左へ読む指定。
pub const RTLREADING: u32 = 0x2_0000;
/// DrawText の受け付ける旗の全て。ほかの旗があれば D3DERR_INVALIDCALL。
pub const KNOWN: u32 = CENTER | RIGHT | VCENTER | BOTTOM | WORDBREAK | SINGLELINE | EXPANDTABS | NOCLIP | CALCRECT | RTLREADING;

/// 一つの字の番号。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Letter {
    /// 字の番号。
    pub glyph: u16,
    /// 送り幅。
    pub advance: i32,
}

/// 字の番号の並び。`first` と `end` は字の番号の列の位置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Span {
    /// 扱い。
    pub kind: Kind,
    /// 最初。
    pub first: usize,
    /// 終わりの次。
    pub end: usize,
}

/// 並べる字と寸法。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Shaped {
    /// 文字の順の字の番号。
    pub letters: Vec<Letter>,
    /// 並び。
    pub spans: Vec<Span>,
    /// 空白の字の番号。
    pub space: u16,
}

/// 並べる先。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Frame {
    /// 左、上、右、下。
    pub rect: Option<[i32; 4]>,
    /// 旗。
    pub flags: u32,
    /// tmHeight。
    pub height: i32,
    /// タブの幅 (平均の字幅の 8 倍)。
    pub tab: i32,
}

/// 一行。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Line {
    /// 最初の字。
    pub first: usize,
    /// 終わりの次の字。
    pub end: usize,
    /// 幅。
    pub width: i32,
}

/// 並べた結果。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Laid {
    /// 行。
    pub lines: Vec<Line>,
    /// 字ごとの、行の左端からのペンの位置。
    pub pens: Vec<i32>,
    /// 行をまとめた箱の左、上、幅、高さ。
    pub block: [i32; 4],
    /// DrawText の戻り値。
    pub answer: i32,
}

impl Laid {
    /// 寸法だけを求めるときに書き戻す矩形。
    #[must_use]
    pub const fn measured(&self) -> [i32; 4] {
        let [x, y, width, height] = self.block;
        [x, y, x.saturating_add(width), y.saturating_add(height)]
    }
}

/// 行に分ける途中。
struct Breaking<'a> {
    shaped: &'a mut Shaped,
    lines: Vec<Line>,
    pens: Vec<i32>,
    /// 今の行の幅。
    x: i32,
    /// 行の高さの合計。
    y: i32,
    widest: i32,
    height: i32,
    /// 今の行の最初の字と並び。
    start: usize,
    span: usize,
}

impl Breaking<'_> {
    /// `[今の行の最初, end)` の行を、`until` の手前の並びまでで締める。末尾の改行の並びは一字ずつ除くので、字より多く除く行は
    /// 本物が例外で落ちる (`None`)。
    fn close(&mut self, end: usize, until: usize) -> Option<()> {
        let mut until = until;
        let mut end = end;
        while self.span < until && self.shaped.spans.get(until.saturating_sub(1)).is_some_and(|span| matches!(span.kind, Kind::Return | Kind::Feed)) {
            until = until.saturating_sub(1);
            end = end.checked_sub(1)?;
        }
        let first = self.start;
        let space = self.shaped.space;
        for letter in self.shaped.letters.get_mut(first..end).into_iter().flatten().rev() {
            if letter.glyph != space {
                break;
            }
            letter.advance = 0;
        }
        let mut width = 0_i32;
        for (pen, letter) in self.pens.iter_mut().zip(&self.shaped.letters).take(end).skip(first) {
            *pen = width;
            width = width.saturating_add(letter.advance);
        }
        self.lines.push(Line { first, end, width });
        self.widest = self.widest.max(width);
        self.y = self.y.saturating_add(self.height);
        Some(())
    }

    /// 今の行を締めて、字 `start` と並び `span` から次の行を始める。
    fn next(&mut self, end: usize, until: usize, start: usize, span: usize) -> Option<()> {
        self.close(end, until)?;
        (self.x, self.start, self.span) = (0, start, span);
        Some(())
    }

    /// 字 `at` を空白にして幅を `advance` にする。
    fn blank(&mut self, at: usize, advance: i32) {
        let space = self.shaped.space;
        if let Some(letter) = self.shaped.letters.get_mut(at) {
            *letter = Letter { glyph: space, advance };
        }
    }

    /// 並び `number` を今の行に置く。`limit` は折り返す幅。
    fn place(&mut self, number: usize, frame: &Frame, limit: Option<i32>) -> Option<()> {
        let span = *self.shaped.spans.get(number)?;
        let single = frame.flags & SINGLELINE != 0;
        // 復帰は字を持たず、次の字の送り幅を無くす。字は描くので、次の字と同じ所に重なる。
        if span.kind == Kind::Return
            && !single
            && let Some(letter) = self.shaped.letters.get_mut(span.first)
        {
            letter.advance = 0;
        }
        if span.kind == Kind::Feed && !single {
            self.blank(span.first, 0);
            return self.next(span.end, number.saturating_add(1), span.end, number.saturating_add(1));
        }
        let over = |x: i32, add: i32| limit.is_some_and(|limit| x.saturating_add(add) > limit);
        if span.kind == Kind::Tab && frame.flags & EXPANDTABS != 0 {
            if limit.is_some_and(|limit| self.x >= limit) {
                self.next(span.first, number, span.first, number)?;
            }
            let mut advance = frame.tab.saturating_sub(self.x.checked_rem(frame.tab)?);
            if over(self.x, advance) {
                advance = limit?.saturating_sub(self.x);
            }
            self.blank(span.first, advance);
            self.x = self.x.saturating_add(advance);
            return Some(());
        }
        let letters = self.shaped.letters.get(span.first..span.end)?;
        let width = letters.iter().fold(0_i32, |sum, letter| sum.saturating_add(letter.advance));
        if self.x > 0 && over(self.x, width) {
            self.next(span.first, number, span.first, number)?;
        }
        for at in span.first..span.end {
            let advance = self.shaped.letters.get(at)?.advance;
            if over(self.x, advance) {
                self.next(at, number.saturating_add(1), at, number)?;
            }
            self.x = self.x.saturating_add(advance);
        }
        Some(())
    }
}

/// `shaped` を `frame` に並べる。改行だけの行で字より多くの字を除くなら `None`。
///
/// # 契約
/// - 後: 行は字を順に並べ、幅は行の字の送り幅の和 @test(the_lines_keep_the_order_and_add_their_advances)
#[must_use]
pub fn lay(mut shaped: Shaped, frame: &Frame) -> Option<(Shaped, Laid)> {
    let single = frame.flags & SINGLELINE != 0;
    let limit = frame.rect.filter(|[left, _, right, _]| frame.flags & WORDBREAK != 0 && !single && left < right).map(|[left, _, right, _]| right.saturating_sub(left));
    // 揃えや寸法だけの指定が無ければ、矩形の下からはみ出した行より後は並べない。
    let shown = frame.rect.filter(|_| frame.flags & (VCENTER | BOTTOM | SINGLELINE | NOCLIP | CALCRECT) == 0).map(|[_, top, _, bottom]| bottom.saturating_sub(top));
    let pens = vec![0; shaped.letters.len()];
    let count = shaped.spans.len();
    let mut breaking = Breaking { shaped: &mut shaped, lines: Vec::new(), pens, x: 0, y: 0, widest: 0, height: frame.height, start: 0, span: 0 };
    for number in 0..count {
        breaking.place(number, frame, limit)?;
        if shown.is_some_and(|shown| breaking.y > shown) {
            break;
        }
    }
    if breaking.x > 0 {
        let end = breaking.shaped.letters.len();
        breaking.close(end, count)?;
    }
    let Breaking { lines, pens, y: height, widest: width, .. } = breaking;
    // 矩形が無ければ原点に置き、戻り値は文字の高さ。
    let [x, y, answer] = match frame.rect {
        Some(rect) => placed(rect, frame.flags, [width, height]),
        None => [0, 0, height],
    };
    Some((shaped, Laid { lines, pens, block: [x, y, width, height], answer }))
}

/// 箱の左と上と、DrawText の戻り値。
const fn placed([left, top, right, bottom]: [i32; 4], flags: u32, [width, height]: [i32; 2]) -> [i32; 3] {
    let x = if flags & CENTER != 0 {
        right.saturating_sub(width).saturating_add(left) / 2
    } else if flags & RIGHT != 0 {
        right.saturating_sub(width)
    } else {
        left
    };
    let y = if flags & VCENTER != 0 {
        bottom.saturating_add(top).saturating_sub(height) / 2
    } else if flags & BOTTOM != 0 {
        bottom.saturating_sub(height)
    } else {
        top
    };
    [x, y, y.saturating_sub(top).saturating_add(height)]
}
