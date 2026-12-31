//! Common-Controls 6 の、自分で描く SysTabControl32 (TCS_OWNERDRAWFIXED) の見出しの寸法 (Windows 実機 guest/tabown.golden)。
//!
//! - 見出しの高さは tmHeight - 1 と像の高さ - 3 の大きい方に、上下の余白の 2 倍を足した高さ。
//! - 見出しの幅の下限は tmAveCharWidth の 6 倍に左右の余白の 2 倍を足した幅。
//! - この二つは WM_SETFONT、TCM_SETIMAGELIST、TCM_SETITEMSIZE のたびに決め直し、TCM_SETPADDING だけでは決め直さない。
//! - 幅は文字の幅に左右の余白を足し、像があれば像の幅と左右の余白一つを足して、下限より狭ければ下限にする。
//! - 見出しは左の 2 画素目から隙間なく並ぶ。TCS_BUTTONS のタブは上の端から 3 画素ずつ空けて並び、TCM_SETITEMSIZE で高さを決めていなければ
//!   高さが 3 増える。

/// 最初の見出しの左と、見出しの上。
const ORIGIN: i32 = 2;
/// TCS_BUTTONS の見出しの間と、高さの足し分。
const BUTTON_GAP: i32 = 3;
/// 下限の、平均の文字の幅の数。
const NARROWEST_CHARS: i32 = 6;

/// TCM_SETPADDING の余白。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Padding {
    /// 左右の余白。
    pub x: u16,
    /// 上下の余白。
    pub y: u16,
}

impl Default for Padding {
    fn default() -> Self {
        Self { x: 6, y: 3 }
    }
}

/// 決め直した見出しの寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// 幅の下限。
    pub narrowest: i32,
    /// 高さ。
    pub height: i32,
}

/// 書体の tmAveCharWidth と tmHeight。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font {
    /// tmAveCharWidth。
    pub average: i32,
    /// tmHeight。
    pub tall: i32,
}

/// 寸法を決め直す。`icon` は像の一覧の像の高さ (一覧が無ければ `None`)。
///
/// # 契約
/// - 拒む: 座標が 32 ビットを超えれば `None`
/// - 後: 上の決まりの寸法 @test(a_cell_is_the_text_and_the_padding) @test(sake::guests tabown::the_default_host_matches_windows)
#[must_use]
pub fn cell(font: Font, icon: Option<i32>, pad: Padding) -> Option<Cell> {
    let Font { average, tall } = font;
    let text = tall.checked_sub(1)?;
    let inner = match icon {
        Some(height) => height.checked_sub(3)?.max(text),
        None => text,
    };
    let narrowest = average.checked_mul(NARROWEST_CHARS)?.checked_add(i32::from(pad.x).checked_mul(2)?)?;
    let height = i32::from(pad.y).checked_mul(2)?.checked_add(inner)?;
    Some(Cell { narrowest, height })
}

/// 見出しの並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strip {
    /// 見出しの並び。
    Tabs,
    /// TCS_BUTTONS のボタンの並び。
    Buttons {
        /// TCM_SETITEMSIZE で高さを決めた。
        fixed: bool,
    },
}

impl Strip {
    /// 寸法の高さが `height` のときの、見出し一つの高さ。
    ///
    /// # 契約
    /// - 拒む: 32 ビットを超えれば `None`
    /// - 後: 高さを決めていないボタンの並びは 3 を足し、他はそのまま @test(only_unfixed_buttons_grow)
    #[must_use]
    pub const fn row(self, height: i32) -> Option<i32> {
        match self {
            Self::Tabs | Self::Buttons { fixed: true } => Some(height),
            Self::Buttons { fixed: false } => height.checked_add(BUTTON_GAP),
        }
    }
}

/// 見出し一つの、文字の幅と、像を持つか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    /// 文字の幅。
    pub text: i32,
    /// 像を持つか。
    pub image: bool,
}

/// 見出し `labels` の長方形 (左・上・右・下)。`icon` は像の一覧の像の幅 (一覧が無ければ `None`)。
///
/// # 契約
/// - 拒む: 座標が 32 ビットを超えれば `None`
/// - 後: 左の 2 画素目から `strip` の間を空けて並ぶ、下限以上の幅の長方形 @test(owner_items_touch_and_keep_the_narrowest_width) @test(sake::guests tabown::the_default_host_matches_windows)
#[must_use]
pub fn items(labels: &[Label], icon: Option<i32>, pad: Padding, cell: Cell, strip: Strip) -> Option<Vec<[i32; 4]>> {
    let (top, gap) = match strip {
        Strip::Tabs => (ORIGIN, 0),
        Strip::Buttons { .. } => (0, BUTTON_GAP),
    };
    let bottom = top.checked_add(strip.row(cell.height)?)?;
    let mut left = ORIGIN;
    labels.iter().map(|label| {
        let picture = match icon {
            Some(width) if label.image => width.checked_add(i32::from(pad.x))?,
            Some(_) | None => 0,
        };
        let width = label.text.checked_add(i32::from(pad.x).checked_mul(2)?)?.checked_add(picture)?.max(cell.narrowest);
        let right = left.checked_add(width)?;
        let item = [left, top, right, bottom];
        left = right.checked_add(gap)?;
        Some(item)
    }).collect()
}
