//! 文章の折り返しを決める字の種類。表は Windows 実機の guest/gdipbrk.golden から build/breaks.rs が作る。

/// 折り返しの同じ字の種類。名前は代わりの字による。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Kind {
    /// 英字など。
    Letter,
    /// 数字。
    Digit,
    /// 漢字と仮名。
    Ideograph,
    /// 小さい仮名と長音など、行の頭に置かない字。
    Small,
    /// 閉じる括弧と読点。
    Closing,
    /// 開く括弧。
    Opening,
    /// `!` と `?`。
    Exclamation,
    /// `%` など、数字の後ろに付く字。
    Percent,
    /// ハイフン。
    Hyphen,
    /// 開くとも閉じるとも決まらない引用符。
    Quote,
    /// 通貨の記号など、数字の前に付く字。
    Currency,
    /// 空白 (全角の空白も)。
    Space,
    /// 三点リーダーなど。
    Leader,
    /// `,` と `.` と `:`。
    Comma,
    /// `/`。
    Slash,
    /// 改行しない空白。
    Glue,
    /// ダッシュ。
    Dash,
}

/// 同じ種類の字の範囲。
struct Range {
    /// 初めの字。
    first: u16,
    /// 終わりの字。
    last: u16,
    /// 種類。測り方が一つだけの字は `None`。
    kind: Option<Kind>,
    /// 短い文章の測り方 (字の幅だけを足す) で測れるか。
    simple: bool,
}

include!(concat!(env!("OUT_DIR"), "/breaks_table.rs"));

/// 一つの字の、測った性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Traits {
    /// 種類。
    pub(super) kind: Option<Kind>,
    /// 短い文章の測り方で測れるか。
    pub(super) simple: bool,
}

/// 字 `unit` の性質。
///
/// # 契約
/// - 拒む: 測っていない字 (制御の字・組み合わせる字・右から左の字・サロゲートなど) なら `None`
/// - 後: 字を含む範囲の性質 @test(sake::guests gdipbrk::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はゲストの値でどの値でも
#[flux_rs::spec(fn(u16) -> Option<Traits>)]
pub(super) fn traits_of(unit: u16) -> Option<Traits> {
    let at = RANGES.partition_point(|range| range.last < unit);
    match RANGES.get(at) {
        Some(range) if range.first <= unit => Some(Traits { kind: range.kind, simple: range.simple }),
        Some(_) | None => None,
    }
}

impl Kind {
    /// この種類の字の後ろの、種類 `next` の字との間で折り返せるか。`spaced` なら間に空白がある。
    ///
    /// # 契約
    /// - 後: 測った表の答え。開く括弧と改行しない空白の後ろでは、空白があっても折り返さない @kani(gdiplus_text_breaks) @test(sake::guests gdipbrk::the_default_host_matches_windows)
    pub(super) const fn splits(self, next: Kind, spaced: bool) -> bool {
        let followers = if spaced { self.spaced() } else { self.adjacent() };
        followers & next.bit() != 0
    }

    /// 行の頭の空白の後ろの、この種類の字の前で折り返せるか。
    ///
    /// # 契約
    /// - 後: 行の頭に置かない字と改行しない空白の他は真 @test(sake::guests gdiplay::the_default_host_matches_windows)
    pub(super) const fn follows_blank(self) -> bool {
        match self {
            Kind::Small | Kind::Closing | Kind::Exclamation | Kind::Glue => false,
            Kind::Letter | Kind::Digit | Kind::Ideograph | Kind::Opening | Kind::Percent | Kind::Hyphen | Kind::Quote | Kind::Currency | Kind::Space | Kind::Leader | Kind::Comma | Kind::Slash | Kind::Dash => true,
        }
    }
}
