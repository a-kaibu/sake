//! テキストの形式 (IDWriteTextFormat から IDWriteTextFormat3) の値と、受ける範囲。

use sake_dwrite_core::place::Pitch;
use sake_save::Save;
use super::real;
use sake::win::Reply;

/// 一つの番号を据えて読むだけの性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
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
pub(super) struct Choices {
    #[save(1)]
    text: u32,
    #[save(2)]
    paragraph: u32,
    #[save(3)]
    wrapping: u32,
    #[save(4)]
    reading: u32,
    #[save(5)]
    flow: u32,
    #[save(6)]
    vertical: u32,
    #[save(7)]
    last_line: u32,
    #[save(8)]
    optical: u32,
    #[save(9)]
    axes: u32,
}

impl Choices {
    /// 作ったばかりの形式の値: 最後の行は折り返し、他は 0。
    pub(super) const NEW: Choices = Choices { text: 0, paragraph: 0, wrapping: 0, reading: 0, flow: 0, vertical: 0, last_line: 1, optical: 0, axes: 0 };

    /// 今の値。
    ///
    /// # 契約
    /// - 後: 最後に据えた値 @kani(dwrite_choice_steps) @test(sake::guests dwformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値の範囲は [`stored`] が据えるときに確かめる
    pub(super) const fn get(&self, choice: Choice) -> u32 {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの値はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, Choice, u32) -> bool)]
    pub(super) const fn set(&mut self, choice: Choice, given: u32) -> bool {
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
///
/// 篩型で絞らない: ゲストの値はどの値でも (範囲を確かめる)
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

/// 行の間隔 (DWRITE_LINE_SPACING の並び)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Spacing {
    /// 決め方 (DWRITE_LINE_SPACING_METHOD)。
    #[save(1)]
    pub(super) method: u32,
    /// 行の高さ。
    #[save(2)]
    pub(super) height: u32,
    /// 行の上から基線まで。
    #[save(3)]
    pub(super) baseline: u32,
    /// 余りのうち行の前に置く割合。
    #[save(4)]
    pub(super) leading: u32,
    /// フォントの行の間隔を使うか (DWRITE_FONT_LINE_GAP_USAGE)。
    #[save(5)]
    pub(super) gap: u32,
}

impl Spacing {
    /// ゲストの構造体の並びの五つの語から。
    ///
    /// # 契約
    /// - 後: 決め方・高さ・基線・前に置く割合・フォントの間隔の順 @kani(dwrite_format_words) @test(sake::guests dwformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語の範囲は [`Spacing::accepted`] が確かめる
    pub(super) const fn of([method, height, baseline, leading, gap]: [u32; 5]) -> Spacing {
        Spacing { method, height, baseline, leading, gap }
    }

    /// ゲストの構造体の並びの五つの語。
    ///
    /// # 契約
    /// - 後: [`Spacing::of`] に渡した語 @kani(dwrite_format_words) @test(sake::guests dwformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (並べるだけ)
    pub(super) const fn words(self) -> [u32; 5] {
        [self.method, self.height, self.baseline, self.leading, self.gap]
    }

    /// 行の寸法を決める値 (フォントの間隔の指定は除く)。
    ///
    /// # 契約
    /// - 後: 語を単精度の小数として読んだ値 @test(sake::guests dwspacing::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (読み替えるだけ)
    pub(super) const fn pitch(self) -> Pitch {
        Pitch { method: self.method, height: f32::from_bits(self.height), baseline: f32::from_bits(self.baseline), leading: f32::from_bits(self.leading) }
    }

    /// 受ける値の組か。
    ///
    /// # 契約
    /// - 後: 決め方が 2 以下、高さが 0 以上、基線が数、前に置く割合が 0 以上 1 以下のときだけ真 (フォントの間隔の番号は確かめない) @kani(dwrite_spacing_ranges) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(super) const fn accepted(self) -> bool {
        self.method <= 2 && real::not_negative(self.height) && real::number(self.baseline) && real::portion(self.leading)
    }
}

/// 入りきらない文字の切り方 (DWRITE_TRIMMING)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Trimming {
    /// 切る単位 (DWRITE_TRIMMING_GRANULARITY)。
    #[save(1)]
    pub(super) granularity: u32,
    /// 残す部分の始まりの文字 (UTF-32)。
    #[save(2)]
    pub(super) delimiter: u32,
    /// 末から数える始まりの文字の数。
    #[save(3)]
    pub(super) count: u32,
}

impl Trimming {
    /// ゲストの構造体の並びの三つの語から。
    ///
    /// # 契約
    /// - 後: 単位・始まりの文字・数の順 @kani(dwrite_format_words) @test(sake::guests dwformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語の範囲は [`Trimming::accepted`] が確かめる
    pub(super) const fn of([granularity, delimiter, count]: [u32; 3]) -> Trimming {
        Trimming { granularity, delimiter, count }
    }

    /// ゲストの構造体の並びの三つの語。
    ///
    /// # 契約
    /// - 後: [`Trimming::of`] に渡した語 @kani(dwrite_format_words) @test(sake::guests dwformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (並べるだけ)
    pub(super) const fn words(self) -> [u32; 3] {
        [self.granularity, self.delimiter, self.count]
    }

    /// 受ける値の組か。
    ///
    /// # 契約
    /// - 後: 単位が 2 以下で、文字が 0x10FFFF 以下のときだけ真 (数は確かめない) @kani(dwrite_trimming_ranges) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(super) const fn accepted(self) -> bool {
        self.granularity <= 2 && self.delimiter <= 0x10_FFFF
    }
}

/// フォントの選び方と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Design {
    /// 太さ (DWRITE_FONT_WEIGHT)。
    #[save(1)]
    pub(super) weight: u32,
    /// 傾き (DWRITE_FONT_STYLE)。
    #[save(2)]
    pub(super) style: u32,
    /// 幅 (DWRITE_FONT_STRETCH)。
    #[save(3)]
    pub(super) stretch: u32,
    /// 大きさ (DIP)。
    #[save(4)]
    pub(super) size: u32,
}

impl Design {
    /// 受ける値の組か。
    ///
    /// # 契約
    /// - 後: 太さが 1 から 999、傾きが 2 以下、幅が 1 から 9、大きさが 0 より大きいときだけ真 @kani(dwrite_design_ranges) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(super) const fn accepted(self) -> bool {
        self.weight >= 1 && self.weight <= 999 && self.style <= 2 && self.stretch >= 1 && self.stretch <= 9 && real::positive(self.size)
    }
}

/// 読む方法が返す、作るときの値とタブの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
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
pub(super) struct Format {
    /// 書体の集まりのポインタ。
    #[save(1)]
    pub(super) collection: u32,
    /// フォントのファミリーの名前 (渡されたまま)。
    #[save(2)]
    pub(super) family: Vec<u16>,
    /// 地域の名前 (ASCII の英字は小文字)。
    #[save(3)]
    pub(super) locale: Vec<u16>,
    /// フォントの選び方と大きさ。
    #[save(4)]
    pub(super) design: Design,
    /// 番号の性質。
    #[save(5)]
    pub(super) choices: Choices,
    /// タブの幅。
    #[save(6)]
    pub(super) tab: u32,
    /// 行の間隔。
    #[save(7)]
    pub(super) spacing: Spacing,
    /// 切り方。
    #[save(8)]
    pub(super) trimming: Trimming,
    /// 切り詰めの印のゲストのオブジェクト (無ければ 0)。
    #[save(9, absent = 0)]
    pub(super) sign: u32,
}

impl Format {
    /// 作ったばかりの形式。
    ///
    /// # 契約
    /// - 前: `design` は [`Design::accepted`] @caller
    /// - 後: タブの幅は大きさの 4 倍、他の性質は既定の値 @test(sake::guests dwformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 性質はどの値でも (持つだけ)
    pub(super) const fn new(collection: u32, family: Vec<u16>, locale: Vec<u16>, design: Design) -> Format {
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
    ///
    /// 篩型で絞らない: 値の範囲は [`Design::accepted`] が作るときに確かめる
    pub(super) const fn shown(&self, shown: Shown) -> Reply {
        match shown {
            Shown::Weight => Reply::Return(self.design.weight),
            Shown::Style => Reply::Return(self.design.style),
            Shown::Stretch => Reply::Return(self.design.stretch),
            Shown::Size => Reply::ReturnSingle(self.design.size),
            Shown::Tab => Reply::ReturnSingle(self.tab),
        }
    }
}

/// 名前の写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Copy {
    /// 入れ物が 0 単位: 何も書かずに足りない失敗。
    Nothing,
    /// 入れ物が 0x7FFFFFFF 単位を超える: 終わりの 0 だけを書いて引数の失敗。
    TooLarge,
    /// 足りない: 名前の頭のこの数の単位と終わりの 0 を書いて足りない失敗。
    Part(u32),
    /// 名前の全てと終わりの 0 を書いて成功。
    Whole,
}

/// `length` 単位の名前を `size` 単位の入れ物へ写す写し方。
///
/// # 契約
/// - 後: 書く単位は終わりの 0 を含めて `size` を超えず、入るならちょうど `length` + 1 @kani(dwrite_name_copy) @test(sake::guests dwformat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (場合を分けるだけ)
pub(super) const fn copy(length: u32, size: u32) -> Copy {
    match size {
        0 => Copy::Nothing,
        0x8000_0000..=u32::MAX => Copy::TooLarge,
        _ if size > length => Copy::Whole,
        _ => Copy::Part(size.wrapping_sub(1)),
    }
}
