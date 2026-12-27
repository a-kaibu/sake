//! テキストの形式 (IDWriteTextFormat から IDWriteTextFormat3) の値と、受ける範囲。

use sake_save::Save;
use sake_winapi::step::Answer;

use crate::real;

mod calls;
mod getters;
mod memory;
mod references;
mod values;

pub use calls::*;
pub use getters::*;
pub use memory::*;
pub use references::*;
pub use values::{Design, Spacing, Trimming};

/// 一つの番号を据えて読むだけの性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// 行の中の揃え (DWRITE_TEXT_ALIGNMENT)。
    Text,
    /// 段落の揃え (DWRITE_PARAGRAPH_ALIGNMENT)。
    Paragraph,
    /// 折り返し (DWRITE_WORD_WRAPPING)。
    Wrapping,
    /// 読む向き (DWRITE_READING_DIRECTION)。
    Reading,
    /// 行の進む向き (DWRITE_FLOW_DIRECTION)。
    Flow,
    /// 縦書きの字の向き (DWRITE_VERTICAL_GLYPH_ORIENTATION)。
    Vertical,
    /// 最後の行を折り返すか (BOOL)。
    LastLine,
    /// 光学的な揃え (DWRITE_OPTICAL_ALIGNMENT)。
    Optical,
    /// 自動で決めるフォントの軸 (DWRITE_AUTOMATIC_FONT_AXES)。
    Axes,
}

/// [`Choice`] ごとの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Choices {
    text: u32,
    paragraph: u32,
    wrapping: u32,
    reading: u32,
    flow: u32,
    vertical: u32,
    last_line: u32,
    optical: u32,
    axes: u32,
}

impl Choices {
    /// 作ったばかりの形式の値: 最後の行は折り返し、他は 0。
    pub const NEW: Choices = Choices { text: 0, paragraph: 0, wrapping: 0, reading: 0, flow: 0, vertical: 0, last_line: 1, optical: 0, axes: 0 };

    /// 今の値。
    ///
    /// # 契約
    /// - 後: 最後に据えた値 @kani(dwrite_choice_steps) @test(sake::guests dwformat::the_default_host_matches_windows)
    #[must_use]
    pub const fn get(&self, choice: Choice) -> u32 {
        match choice {
            Choice::Text => self.text,
            Choice::Paragraph => self.paragraph,
            Choice::Wrapping => self.wrapping,
            Choice::Reading => self.reading,
            Choice::Flow => self.flow,
            Choice::Vertical => self.vertical,
            Choice::LastLine => self.last_line,
            Choice::Optical => self.optical,
            Choice::Axes => self.axes,
        }
    }

    /// `given` を据える。
    ///
    /// # 契約
    /// - 拒む: 受けない値 ([`stored`] が `None`) なら偽で何も変えない
    /// - 後: その性質だけが [`stored`] の値になって真 @kani(dwrite_choice_steps) @test(sake::guests dwformat::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Choice, u32) -> bool)]
    pub const fn set(&mut self, choice: Choice, given: u32) -> bool {
        let Some(value) = stored(choice, given) else { return false };
        let place = match choice {
            Choice::Text => &mut self.text,
            Choice::Paragraph => &mut self.paragraph,
            Choice::Wrapping => &mut self.wrapping,
            Choice::Reading => &mut self.reading,
            Choice::Flow => &mut self.flow,
            Choice::Vertical => &mut self.vertical,
            Choice::LastLine => &mut self.last_line,
            Choice::Optical => &mut self.optical,
            Choice::Axes => &mut self.axes,
        };
        *place = value;
        true
    }
}

/// `given` を据えたときに覚える値。
///
/// # 契約
/// - 拒む: 番号が列挙の最後 (揃え 3、段落 2、折り返し 4、読む向きと行の向き 3、縦書きと光学 1) を超えれば `None`
/// - 後: 番号はそのまま、最後の行の折り返しは 0 か 1、軸はどの値でもそのまま @kani(dwrite_choice_steps) @test(sake::guests dwformat::the_default_host_matches_windows)
const fn stored(choice: Choice, given: u32) -> Option<u32> {
    let last = match choice {
        Choice::Text | Choice::Reading | Choice::Flow => 3,
        Choice::Paragraph => 2,
        Choice::Wrapping => 4,
        Choice::Vertical | Choice::Optical => 1,
        Choice::LastLine => return Some(if given == 0 { 0 } else { 1 }),
        Choice::Axes => return Some(given),
    };
    if given <= last { Some(given) } else { None }
}

/// 読む方法が返す、作るときの値とタブの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// 太さ。
    Weight,
    /// 傾き。
    Style,
    /// 幅。
    Stretch,
    /// 大きさ (小数)。
    Size,
    /// タブの幅 (小数)。
    Tab,
}

/// 一つのテキストの形式。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Format {
    /// 書体の集まりのポインタ。
    pub collection: u32,
    /// フォントのファミリーの名前 (渡されたまま)。
    pub family: Vec<u16>,
    /// 地域の名前 (ASCII の英字は小文字)。
    pub locale: Vec<u16>,
    /// フォントの選び方と大きさ。
    pub design: Design,
    /// 番号の性質。
    pub choices: Choices,
    /// タブの幅。
    pub tab: u32,
    /// 行の間隔。
    pub spacing: Spacing,
    /// 切り方。
    pub trimming: Trimming,
    /// 切り詰めの印のゲストのオブジェクト (無ければ 0)。
    pub sign: u32,
}

impl Format {
    /// 作ったばかりの形式。
    ///
    /// # 契約
    /// - 前: `design` は [`Design::accepted`] @caller
    /// - 後: タブの幅は大きさの 4 倍、他の性質は既定の値 @test(sake::guests dwformat::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(collection: u32, family: Vec<u16>, locale: Vec<u16>, design: Design) -> Format {
        Format {
            collection,
            family,
            locale,
            design,
            choices: Choices::NEW,
            tab: real::four_times(design.size),
            spacing: Spacing { method: 0, height: 0, baseline: 0, leading: 0, gap: 0 },
            trimming: Trimming { granularity: 0, delimiter: 0, count: 0 },
            sign: 0,
        }
    }

    /// 読む方法の答え。
    ///
    /// # 契約
    /// - 後: 大きさとタブの幅は今の語を ST(0) で、他は作ったときの番号を EAX で返す @kani(dwrite_format_answers) @test(sake::guests dwformat::the_default_host_matches_windows)
    #[must_use]
    pub const fn shown(&self, shown: Shown) -> Answer {
        match shown {
            Shown::Weight => Answer::new(self.design.weight),
            Shown::Style => Answer::new(self.design.style),
            Shown::Stretch => Answer::new(self.design.stretch),
            Shown::Size => Answer::single(self.design.size),
            Shown::Tab => Answer::single(self.tab),
        }
    }
}

/// 名前の写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copy {
    /// 入れ物が 0 単位: 何も書かずに足りない失敗。
    Nothing,
    /// 入れ物が 0x7FFFFFFF 単位を超える: 終わりの 0 だけを書いて引数の失敗。
    TooLarge,
    /// 足りない: 名前の頭のこの数の単位と終わりの 0 を書いて足りない失敗。
    Part(u32),
    /// 名前の全てと終わりの 0 を書いて成功。
    Whole,
}

/// 入れ物の大きさ (単位の数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room(pub u32);

/// `length` 単位の名前を `size` 単位の入れ物へ写す写し方。
///
/// # 契約
/// - 後: 書く単位は終わりの 0 を含めて `size` を超えず、入るならちょうど `length` + 1 @kani(dwrite_name_copy) @test(sake::guests dwformat::the_default_host_matches_windows)
#[must_use]
pub const fn copy(length: u32, Room(size): Room) -> Copy {
    match size {
        0 => Copy::Nothing,
        0x8000_0000..=u32::MAX => Copy::TooLarge,
        _ if size > length => Copy::Whole,
        _ => Copy::Part(size.wrapping_sub(1)),
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
