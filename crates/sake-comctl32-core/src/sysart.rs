//! システムのイメージ一覧に入れる sake の自前の絵。Windows の絵とは画素が違う (こたの決定、docs/measured/shell32.md)。
//! どの絵も 16 × 16 の升目の四角の重ねで書き、大きさに合わせて引き伸ばす。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::{Point, Size};

/// 一覧の絵。値は一覧の中の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    /// 種類の分からないファイル。
    File,
    /// テキストのファイル。
    Text,
    /// 設定のファイル (ini・inf)。
    Settings,
    /// ライブラリとドライバ (dll・sys)。
    Library,
    /// 実行ファイル (exe・com)。
    Application,
    /// バッチファイル (bat・cmd)。
    Batch,
    /// ヘルプ (chm)。
    Help,
    /// 画像 (bmp・png・jpg・gif)。
    Image,
    /// 書庫 (zip・7z)。
    Archive,
    /// キャビネット (cab)。
    Cabinet,
    /// Web の文書 (xml・htm・html)。
    Web,
    /// インストーラー (msi)。
    Installer,
    /// フォント (ttf)。
    Font,
    /// フォルダー。
    Folder,
    /// コンピューター。
    Computer,
    /// 文書のフォルダー。
    Documents,
    /// ネットワーク。
    Network,
}

/// 一覧の番号の順の全ての絵。
pub const ALL: [Art; 17] = [Art::File, Art::Text, Art::Settings, Art::Folder, Art::Application, Art::Batch, Art::Help, Art::Image, Art::Archive, Art::Cabinet, Art::Web, Art::Installer, Art::Font, Art::Library, Art::Computer, Art::Documents, Art::Network];

/// 升目の一辺。
const GRID: u32 = 16;

const INK: u32 = 0x0040_4040;
const PAPER: u32 = 0x00FF_FFFF;
const LINE: u32 = 0x0060_80A0;
const YELLOW: u32 = 0x00E8_B84A;
const DARK_YELLOW: u32 = 0x00A0_7820;
const BLUE: u32 = 0x0030_70C0;
const GREY: u32 = 0x0090_9090;
const GREEN: u32 = 0x0040_A060;
const RED: u32 = 0x00C0_4040;
const PURPLE: u32 = 0x0080_50A0;
const BROWN: u32 = 0x0090_6040;
const TEAL: u32 = 0x0030_9090;
const PINK: u32 = 0x00D0_6090;
const NAVY: u32 = 0x0030_3080;

/// 升目の上の、左・上・右・下 (右と下は含まない) と色。
type Rect = (u32, u32, u32, u32, u32);

/// 紙の形。
const SHEET: [Rect; 2] = [(3, 1, 13, 15, INK), (4, 2, 12, 14, PAPER)];

/// 紙の下の、種類を色で分ける札。
const fn badge(color: u32) -> [Rect; 1] {
    [(2, 8, 14, 13, color)]
}

impl Art {
    /// 番号の絵。一覧の外は `None`。
    #[must_use]
    pub fn at(index: usize) -> Option<Self> {
        ALL.get(index).copied()
    }

    /// 重ねる四角 (後の物が上)。
    const fn layers(self) -> [&'static [Rect]; 2] {
        match self {
            Self::File => [&SHEET, &[]],
            Self::Text => [&SHEET, &[(5, 4, 11, 5, LINE), (5, 7, 11, 8, LINE), (5, 10, 9, 11, LINE)]],
            Self::Settings => [&SHEET, const { &badge(GREY) }],
            Self::Library => [&SHEET, const { &badge(BLUE) }],
            Self::Application => [&SHEET, const { &badge(GREEN) }],
            Self::Batch => [&SHEET, const { &badge(INK) }],
            Self::Help => [&SHEET, const { &badge(YELLOW) }],
            Self::Image => [&SHEET, const { &badge(RED) }],
            Self::Archive => [&SHEET, const { &badge(PURPLE) }],
            Self::Cabinet => [&SHEET, const { &badge(BROWN) }],
            Self::Web => [&SHEET, const { &badge(TEAL) }],
            Self::Installer => [&SHEET, const { &badge(PINK) }],
            Self::Font => [&SHEET, const { &badge(NAVY) }],
            Self::Folder => [&[(1, 3, 7, 5, DARK_YELLOW), (1, 4, 15, 14, DARK_YELLOW), (2, 6, 14, 13, YELLOW)], &[]],
            Self::Computer => [&[(1, 2, 15, 11, INK), (2, 3, 14, 10, BLUE)], &[(6, 11, 10, 13, GREY), (4, 13, 12, 14, INK)]],
            Self::Documents => [&[(1, 3, 7, 5, DARK_YELLOW), (1, 4, 15, 14, DARK_YELLOW), (2, 6, 14, 13, YELLOW)], &[(8, 1, 13, 9, INK), (9, 2, 12, 8, PAPER)]],
            Self::Network => [&[(5, 1, 11, 6, INK), (6, 2, 10, 5, GREEN), (7, 6, 9, 9, GREY)], &[(2, 9, 14, 10, GREY), (1, 10, 6, 15, INK), (2, 11, 5, 14, GREEN), (10, 10, 15, 15, INK), (11, 11, 14, 14, GREEN)]],
        }
    }

    /// 一覧の中の番号。
    #[must_use]
    pub fn number(self) -> u32 {
        (0..).zip(ALL).find(|(_, art)| *art == self).map(|(number, _)| number).absent(Absent::NotFound, 0)
    }

    /// 帯の左上が `origin` の一辺 `side` の枠に描く絵の、帯の画素 `at` の色。透ける画素と枠の外は `None`。
    #[must_use]
    pub fn pixel_in(self, side: Size<u32>, origin: Point<i32>, at: Point<u32>) -> Option<u32> {
        let within = |at: u32, from: i32| at.checked_sub(u32::try_from(from).ok()?);
        self.pixel(side, Point { x: within(at.x, origin.x)?, y: within(at.y, origin.y)? })
    }

    /// 大きさ `side` の絵の画素 `at` の色。透ける画素と絵の外は `None`。
    #[must_use]
    pub fn pixel(self, side: Size<u32>, at: Point<u32>) -> Option<u32> {
        if at.x >= side.width || at.y >= side.height {
            return None;
        }
        let cell = |at: u32, length: u32| u64::from(at).saturating_mul(u64::from(GRID)).checked_div(u64::from(length)).and_then(|cell| u32::try_from(cell).ok());
        let (x, y) = (cell(at.x, side.width)?, cell(at.y, side.height)?);
        self.layers().into_iter().flatten().rfind(|(left, top, right, bottom, _)| (*left..*right).contains(&x) && (*top..*bottom).contains(&y)).map(|rect| rect.4)
    }
}
