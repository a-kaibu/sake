//! 文字の並べ方の値と、受け取る番号の範囲。guest/gdipfmt.golden の全ての行と一致する。

use crate::win::real::Real;
use crate::win::gdiplus::status::Status;

/// 共有の並べ方の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::win) enum Generic {
    /// 既定 (GenericDefault)。
    Default,
    /// 活字 (GenericTypographic)。
    Typographic,
}

/// 数字の置き換え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Digits {
    /// 言語 (LANGID)。
    pub(in crate::win::gdiplus) language: u16,
    /// 置き換え方 (`StringDigitSubstitute`)。知らない番号も残る。
    pub(in crate::win::gdiplus) substitute: u32,
}

/// 文字の並べ方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Format {
    /// 旗 (`StringFormatFlags`)。知らないビットも残る。
    pub(in crate::win::gdiplus) flags: u32,
    /// 行の向きの位置 (`StringAlignment`)。
    pub(in crate::win::gdiplus) align: u32,
    /// 行の並ぶ向きの位置 (`StringAlignment`)。
    pub(in crate::win::gdiplus) line_align: u32,
    /// & の扱い (`HotkeyPrefix`)。
    pub(in crate::win::gdiplus) hotkey: u32,
    /// 入りきらない文字の削り方 (`StringTrimming`)。
    pub(in crate::win::gdiplus) trimming: u32,
    /// 数字の置き換え。
    pub(in crate::win::gdiplus) digits: Digits,
    /// 始めのタブの幅。
    pub(in crate::win::gdiplus) first_stop: Real,
    /// タブの位置。
    pub(in crate::win::gdiplus) stops: Vec<Real>,
    /// 測る文字の範囲 (始まりと長さ)。
    pub(super) ranges: Vec<[i32; 2]>,
    /// 活字の並べ方の写しか。余白と字の間の広げ方が違い、値を替えても残る。
    pub(in crate::win::gdiplus) typographic: bool,
}

/// 位置の番号の最大 (StringAlignmentFar)。
pub(super) const LAST_ALIGN: u32 = 2;
/// & の扱いの番号の最大 (HotkeyPrefixHide)。
pub(super) const LAST_HOTKEY: u32 = 2;
/// 削り方の番号の最大 (StringTrimmingEllipsisPath)。
pub(super) const LAST_TRIMMING: u32 = 5;
/// 測る範囲の数の最大。
pub(super) const MOST_RANGES: i32 = 32;
/// 文字ごとに削る (StringTrimmingCharacter)。
const TRIM_CHARACTER: u32 = 1;
/// 活字の並べ方の旗 (NoFitBlackBox・LineLimit・NoClip)。
const TYPOGRAPHIC_FLAGS: u32 = 0x6004;

/// 番号 `value` を受け取るか。
///
/// # 契約
/// - 拒む: `last` より大きければ InvalidParameter @kani(gdiplus_format_numbers)
/// - 後: 同じ番号
#[flux_rs::spec(fn(value: u32, last: u32) -> Result<u32{v: v == value && v <= last}, Status>)]
pub(super) const fn numbered(value: u32, last: u32) -> Result<u32, Status> {
    if value <= last { Ok(value) } else { Err(Status::InvalidParameter) }
}

impl Format {
    /// 旗が `flags` の新しい並べ方。
    ///
    /// # 契約
    /// - 後: 削り方は文字ごと、他の番号は 0、並びは空 @test(sake::guests gdipfmt::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はゲストの値でどの値でも
    #[flux_rs::spec(fn(u32) -> Format)]
    pub(super) const fn new(flags: u32) -> Format {
        Format { flags, align: 0, line_align: 0, hotkey: 0, trimming: TRIM_CHARACTER, digits: Digits { language: 0, substitute: 0 }, first_stop: Real::ZERO, stops: Vec::new(), ranges: Vec::new(), typographic: false }
    }

    /// 作ったときの共有の並べ方。
    ///
    /// # 契約
    /// - 後: 既定は旗の無い [`Format::new`]、活字は旗が 0x6004 で削らない並べ方 @test(sake::guests gdipfmt::the_default_host_matches_windows)
    pub(in crate::win::gdiplus) fn shared(which: Generic) -> Format {
        match which {
            Generic::Default => Format::new(0),
            Generic::Typographic => Format { trimming: 0, typographic: true, ..Format::new(TYPOGRAPHIC_FLAGS) },
        }
    }

    /// タブの位置を替える。
    ///
    /// # 契約
    /// - 拒む: 位置があって、始めの幅か位置のどれかが 0 より小さければ NotImplemented (-0 と NaN は通る) @kani(gdiplus_format_stops)
    /// - 後: 位置が無ければ始めの幅も変えない。他は両方を替える
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, Real, Vec<Real>) -> Result<(), Status>)]
    pub(super) fn set_stops(&mut self, first: Real, stops: Vec<Real>) -> Result<(), Status> {
        if stops.is_empty() {
            return Ok(());
        }
        if first.below(Real::ZERO) || stops.iter().any(|stop| stop.below(Real::ZERO)) {
            return Err(Status::NotImplemented);
        }
        self.first_stop = first;
        self.stops = stops;
        Ok(())
    }
}
