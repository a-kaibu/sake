//! ToolbarWindow32 の様式・ボタンの大きさ・並び・帯の高さ (Windows 実機 guest/toolbar.golden・toolbar6.golden)。

use sake_geom::{Rect, Size};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

/// TB_GETPADDING の答え: 画像と文字の左右と上下に足す画素。
pub const PADDING: Size<i32> = Size { width: 7, height: 6 };
/// 画像の並びの無い帯の画像の大きさ。
pub const DEFAULT_IMAGE: Size<i32> = Size { width: 16, height: 16 };
/// 区切りの幅。
const SEPARATOR: i32 = 8;
/// ボタンと帯の縁の間の高さの和。
const BAR_EXTRA: i32 = 4;
/// 仕切り線の高さ。
pub const DIVIDER: i32 = 2;
/// TBBUTTON の大きさ (32 ビット)。
pub const BUTTON_BYTES: u32 = 20;
/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// CreateToolbarEx の hBMInst が Windows の画像を指す値。
const HINST_COMMCTRL: u32 = u32::MAX;
/// BTNS_SEP。
const BTNS_SEP: u8 = 1;
/// TBSTYLE_FLAT。
const TBSTYLE_FLAT: u32 = 0x0800;
/// TBSTYLE_TRANSPARENT。
const TBSTYLE_TRANSPARENT: u32 = 0x8000;
/// CCS_TOP。
const CCS_TOP: u32 = 0x0001;
/// CCS_NORESIZE。
/// CCS_BOTTOM (CCS_TOP を含む)。
const CCS_BOTTOM: u32 = 3;
const CCS_NORESIZE: u32 = 0x0004;
/// CCS_NODIVIDER。
const CCS_NODIVIDER: u32 = 0x0040;
/// 記録した作成の様式 (7-Zip File Manager の帯、rebar の子の帯、様式の無い帯、切り抜きの様式を足した rebar の子の帯)。
const MEASURED: [u32; 7] = [0x5000_0B00, 0x5000_0944, 0x5000_0000, 0x5000_0B40, 0x5000_0B03, 0x5600_0944, 0x4600_0944];

/// 作成の様式 `style` の帯が持つ様式。
///
/// # 契約
/// - 拒む: 記録していない様式は `None`
/// - 後: CCS_TOP を足し、TBSTYLE_FLAT なら TBSTYLE_TRANSPARENT を足した様式 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub fn style(style: u32) -> Option<u32> {
    if !MEASURED.contains(&style) {
        return None;
    }
    let flat = if style & TBSTYLE_FLAT == 0 { 0 } else { TBSTYLE_TRANSPARENT };
    Some(style | CCS_TOP | flat)
}

/// 帯の文字 (測った大きさと共に)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Label {
    /// 文字 (既定の ANSI コードページのバイト)。
    pub text: Vec<u8>,
    /// 画面の書体で測った幅と高さ。
    pub size: Size<i32>,
}

/// ボタン一つ (TBBUTTON)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Button {
    /// iBitmap。
    pub bitmap: i32,
    /// idCommand。
    pub command: u32,
    /// fsState。
    pub state: u8,
    /// fsStyle。
    pub style: u8,
    /// dwData (32 ビットのプログラムは下の 32 ビット)。
    pub data: u64,
    /// iString の指す文字。
    pub label: Option<Label>,
}

/// 帯が高さを決めるときに数えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Counted {
    /// 画像だけ (作成と TB_ADDBUTTONSW の後。文字の高さは数えない)。
    Images,
    /// 画像と文字 (TB_AUTOSIZE の後)。
    Labels,
}

/// TB_ENABLEBUTTON の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enabling {
    /// ボタンの番号。
    pub command: u32,
    /// 有効にするか。
    pub on: bool,
}

/// TBSTATE_ENABLED。
pub const ENABLED: u8 = 4;

/// 帯の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Toolbar {
    /// ボタン (並びの順)。
    pub buttons: Vec<Button>,
    /// TB_SETIMAGELIST の並び (0 は無し)。
    pub images: u32,
    /// その並びの画像の大きさ。
    pub image: Option<Size<i32>>,
    /// TB_BUTTONSTRUCTSIZE を受けたか。
    pub sized: bool,
    /// Common-Controls 6 の manifest のあるプロセスの帯か。
    pub version6: bool,
    /// CreateToolbarEx で渡された Windows の画像の番号 (IDB_STD_SMALL_COLOR か IDB_VIEW_SMALL_COLOR)。大きさは 16x16。
    pub system: Option<u32>,
}

impl Toolbar {
    /// 全てのボタンの大きさ (TB_GETBUTTONSIZE)。
    ///
    /// # 契約
    /// - 後: 幅は画像と一番広い文字の大きい方に左右の余白を足したもの、高さは画像に上下の余白と、文字があれば一番高い文字と 1 を足したもの @test(sake::guests toolbar::the_default_host_matches_windows)
    #[must_use]
    pub fn button_size(&self) -> Size<i32> {
        let image = self.image_size();
        let labels = || self.buttons.iter().filter_map(|button| button.label.as_ref());
        let widest = labels().map(|label| label.size.width).max().absent(Absent::Empty, 0);
        let text = labels().map(|label| label.size.height.saturating_add(1)).max().absent(Absent::Empty, 0);
        Size { width: widest.max(image.width).saturating_add(PADDING.width), height: image.height.saturating_add(PADDING.height).saturating_add(text) }
    }

    /// TB_ENABLEBUTTON: 番号 `command` のボタンの TBSTATE_ENABLED を替える。ボタンがあれば真。
    ///
    /// # 契約
    /// - 後: 最初の同じ番号のボタンの有効の旗が `on`、無ければ何も変えず偽 @test(enabling_only_touches_the_asked_button)
    pub fn enable(&mut self, Enabling { command, on }: Enabling) -> bool {
        let Some(button) = self.buttons.iter_mut().find(|button| button.command == command) else {
            return false;
        };
        button.state = if on { button.state | ENABLED } else { button.state & !ENABLED };
        true
    }

    /// 番号 `command` のボタンの fsState (TB_GETSTATE)。無ければ `None`。
    ///
    /// # 契約
    /// - 後: 最初の同じ番号のボタンの状態 @test(enabling_only_touches_the_asked_button)
    #[must_use]
    pub fn state_of(&self, command: u32) -> Option<u8> {
        self.buttons.iter().find(|button| button.command == command).map(|button| button.state)
    }

    /// 画像の並びの画像の大きさ (無ければ [`DEFAULT_IMAGE`])。
    fn image_size(&self) -> Size<i32> {
        self.image.absent(Absent::Omitted, DEFAULT_IMAGE)
    }

    /// ボタンの長方形 (並びの順。クライアント座標)。`flat` は TBSTYLE_FLAT の帯か。
    ///
    /// # 契約
    /// - 後: 左から順に隙間なく並び、区切りは幅 8、他は [`Toolbar::button_size`]。版 5.82 の平らでない帯は上を 2 あける @test(sake::guests toolbar::the_default_host_matches_windows)
    #[must_use]
    pub fn items(&self, flat: bool) -> Vec<Rect<i32>> {
        let size = self.button_size();
        let top = if flat || self.version6 { 0 } else { 2 };
        let mut left = 0i32;
        let mut out = Vec::with_capacity(self.buttons.len());
        for button in &self.buttons {
            let width = if button.style & BTNS_SEP == 0 { size.width } else { SEPARATOR };
            let right = left.saturating_add(width);
            out.push(Rect { left, top, right, bottom: top.saturating_add(size.height) });
            left = right;
        }
        out
    }

    /// TB_GETMAXSIZE の答え。
    ///
    /// # 契約
    /// - 後: 幅は並びの右の端、高さはボタンの高さ @test(sake::guests toolbar::the_default_host_matches_windows)
    #[must_use]
    pub fn max_size(&self) -> Size<i32> {
        let width = self.items(true).last().map(|rect| rect.right).absent(Absent::Empty, 0);
        Size { width, height: self.button_size().height }
    }

    /// 帯が自分で大きさを決めるときの窓の高さ。`style` は帯の様式。
    ///
    /// # 契約
    /// - 拒む: CCS_NORESIZE の帯は `None`
    /// - 後: `counted` のボタンの高さに 4 と、CCS_NODIVIDER が無ければ仕切り線の 2 を足した高さ @test(sake::guests toolbar::the_default_host_matches_windows)
    #[must_use]
    pub fn height(&self, style: u32, counted: Counted) -> Option<i32> {
        if style & CCS_NORESIZE != 0 {
            return None;
        }
        let divider = if style & CCS_NODIVIDER == 0 { DIVIDER } else { 0 };
        let image = self.image_size();
        let button = match counted {
            Counted::Images => image.height.saturating_add(PADDING.height),
            Counted::Labels => self.button_size().height,
        };
        Some(button.saturating_add(BAR_EXTRA).saturating_add(divider))
    }
}

/// 自分で置くときの高さ `tall` の帯の、親のクライアントの中の上の端。
///
/// # 契約
/// - 後: CCS_BOTTOM は親の下の端、他は 0 @test(a_bottom_bar_ends_at_the_parent)
#[must_use]
pub const fn top(style: u32, rows: Rows) -> i32 {
    if style & CCS_BOTTOM == CCS_BOTTOM { rows.parent.saturating_sub(rows.tall) } else { 0 }
}

/// 親のクライアントの高さと帯の高さ。
#[derive(Clone, Copy, Debug)]
pub struct Rows {
    /// 親のクライアントの高さ。
    pub parent: i32,
    /// 帯の高さ。
    pub tall: i32,
}

/// 帯の様式 `style` の帯が上に仕切り線を持つか。
///
/// # 契約
/// - 後: CCS_NODIVIDER が無ければ真 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn divided(style: u32) -> bool {
    style & CCS_NODIVIDER == 0
}

/// 帯の様式 `style` の帯が TBSTYLE_FLAT か。
///
/// # 契約
/// - 後: TBSTYLE_FLAT があれば真 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn flat(style: u32) -> bool {
    style & TBSTYLE_FLAT != 0
}

/// 大きさを MAKELONG (幅が下の語) にした答え。
///
/// # 契約
/// - 後: 下の語に幅、上の語に高さの下の 16 ビット @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn packed(size: Size<i32>) -> u32 {
    let [low_a, low_b, ..] = size.width.to_le_bytes();
    let [high_a, high_b, ..] = size.height.to_le_bytes();
    u32::from_le_bytes([low_a, low_b, high_a, high_b])
}

pub mod calls;
mod words;
mod art;
pub mod notify;
pub mod paint;
pub use words::{Read, Request, Slot, Styles, added, told, button_at, button_bytes, framed, read, read_wide, system_images, words};

#[cfg(test)]
mod tests;
