//! ペン (LOGPEN の形) と、作るときの規則 (guest/stock.golden)。

use sake_num::Clamped as _;
use sake_raster::gdi::styled::UserRuns;
use sake_save::Save;

use crate::colorref::ColorRef;
use crate::extpen::{PS_GEOMETRIC, PS_NULL};

/// PS_INSIDEFRAME (作ったときに残る最後の線の種類)。
const PS_INSIDEFRAME: u32 = 6;
/// 測った線の種類の上限 (7 から 9 は PS_SOLID になる)。
const MEASURED_STYLE: u32 = 9;
/// LOGPEN の大きさ。
pub const LOGPEN_LEN: u32 = 16;

/// ペン (LOGPEN の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pen {
    /// 線の種類 (PS_SOLID 0 から PS_INSIDEFRAME 6、ExtCreatePen なら PS_ALTERNATE 8 と幾何の印も)。
    #[save(1)]
    pub style: u32,
    /// 太さ (0 以上)。
    #[save(2)]
    pub width: u32,
    /// 色 (COLORREF。上位のバイトも持つ)。
    #[save(3)]
    pub color: ColorRef,
    /// ExtCreatePen で作った PS_NULL でないペンなら真 (GetObjectA は EXTLOGPEN の形になる)。
    #[save(4)]
    pub ext: bool,
    /// PS_USERSTYLE の長さの並び。
    #[save(5, absent = UserRuns::NONE)]
    pub user: UserRuns,
}

impl Pen {
    /// 測った規則で作るペン。
    ///
    /// # 契約
    /// - 拒む: 測っていない線の種類 (0 から 9 と PS_GEOMETRIC の印の他) なら `None`
    /// - 後: 線の種類 7 から 9 と PS_GEOMETRIC の印は PS_SOLID、太さは絶対値、PS_NULL の色は 0 のペン @test(sake::guests stock::the_default_host_matches_windows)
    #[must_use]
    pub const fn made(style: u32, width: i32, color: ColorRef) -> Option<Self> {
        let kind = style & !PS_GEOMETRIC;
        if kind > MEASURED_STYLE {
            return None;
        }
        let style = if kind > PS_INSIDEFRAME || style & PS_GEOMETRIC != 0 { 0 } else { kind };
        let color = if style == PS_NULL { ColorRef::new(0) } else { color };
        Some(Pen { style, width: width.unsigned_abs(), color, ext: false, user: UserRuns::NONE })
    }

    /// LOGPEN の 16 バイト (線の種類、太さの x と y (0)、色)。
    ///
    /// # 契約
    /// - 後: LOGPEN の 16 バイト @test(sake::guests stock::the_default_host_matches_windows)
    #[must_use]
    pub fn logpen(self) -> [u8; 16] {
        let mut bytes = [0u8; 16];
        for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([self.style, self.width, 0, self.color.word()]) {
            *slot = word.to_le_bytes();
        }
        bytes
    }
}

impl Pen {
    /// EXTLOGPEN (線の種類、太さ、ブラシの種類 0、色、ハッチ 0、利用者の模様の数と長さ)。
    ///
    /// # 契約
    /// - 後: 模様の無いペンは 24 バイト、模様のあるペンは 24 バイトに長さごとの 4 バイト @test(sake::guests stock::the_default_host_matches_windows)
    #[must_use]
    pub fn extlogpen(self) -> Vec<u8> {
        let count = u32::clamped(self.user.given().len());
        [self.style, self.width, 0, self.color.word(), 0, count].iter().chain(self.user.given()).flat_map(|word| word.to_le_bytes()).collect()
    }
}
