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
const CCS_NORESIZE: u32 = 0x0004;
/// CCS_NODIVIDER。
const CCS_NODIVIDER: u32 = 0x0040;
/// 記録した作成の様式 (7-Zip File Manager の帯、rebar の子の帯、様式の無い帯)。
const MEASURED: [u32; 3] = [0x5000_0B00, 0x5000_0944, 0x5000_0000];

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
    #[save(1)]
    pub text: Vec<u8>,
    /// 画面の書体で測った幅と高さ。
    #[save(2)]
    pub size: Size<i32>,
}

/// ボタン一つ (TBBUTTON)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Button {
    /// iBitmap。
    #[save(1)]
    pub bitmap: i32,
    /// idCommand。
    #[save(2)]
    pub command: u32,
    /// fsState。
    #[save(3)]
    pub state: u8,
    /// fsStyle。
    #[save(4)]
    pub style: u8,
    /// dwData。
    #[save(5)]
    pub data: u32,
    /// iString の指す文字。
    #[save(6)]
    pub label: Option<Label>,
}

/// 帯が高さを決めるときに数えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Counted {
    /// 画像だけ (作成と TB_ADDBUTTONSW の後。文字の高さは数えない)。
    #[save(1)]
    Images,
    /// 画像と文字 (TB_AUTOSIZE の後)。
    #[save(2)]
    Labels,
}

/// 帯の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Toolbar {
    /// ボタン (並びの順)。
    #[save(1)]
    pub buttons: Vec<Button>,
    /// TB_SETIMAGELIST の並び (0 は無し)。
    #[save(2)]
    pub images: u32,
    /// その並びの画像の大きさ。
    #[save(3)]
    pub image: Option<Size<i32>>,
    /// TB_BUTTONSTRUCTSIZE を受けたか。
    #[save(4)]
    pub sized: bool,
    /// Common-Controls 6 の manifest のあるプロセスの帯か。
    #[save(5)]
    pub version6: bool,
    /// CreateToolbarEx で渡された Windows の画像の番号 (IDB_STD_SMALL_COLOR か IDB_VIEW_SMALL_COLOR)。大きさは 16x16。
    #[save(6, absent = None)]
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

/// 作成で帯の様式を足すときの三つの様式。
#[derive(Clone, Copy, Debug)]
pub struct Styles {
    /// 窓の今の様式。
    pub window: u32,
    /// 帯の様式 ([`style`] の答え)。
    pub own: u32,
    /// CREATESTRUCT の様式。
    pub created: u32,
}

/// 窓の様式に、帯の様式の足すビットを足した様式。WS_VISIBLE は足さない。
///
/// # 契約
/// - 後: `window` と、`own` のうち `created` に無いビット (WS_VISIBLE を除く) の和 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn added(styles: Styles) -> u32 {
    styles.window | styles.own & !(styles.created | WS_VISIBLE)
}

/// TB_ADDBUTTONSW の配列の一つの場所。
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// 配列の番地。
    pub list: u32,
    /// 何番目か。
    pub index: u32,
}

/// その TBBUTTON の番地 (32 ビットで回る)。
///
/// # 契約
/// - 後: `list` + `index` × 20 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn button_at(slot: Slot) -> u32 {
    slot.index.wrapping_mul(BUTTON_BYTES).wrapping_add(slot.list)
}

/// TBBUTTON の 5 語を [`Button`] の欄にしたもの (iString は文字の番地のまま)。
#[derive(Clone, Debug)]
pub struct Read {
    /// 文字の無いボタン。
    pub button: Button,
    /// iString。
    pub string: u32,
}

/// TBBUTTON の 5 語を読む。
///
/// # 契約
/// - 後: 欄の順の値 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn read(words: &[u32; 5]) -> Read {
    let [bitmap, command, flags, data, string] = *words;
    let [state, style, ..] = flags.to_le_bytes();
    Read { button: Button { bitmap: bitmap.cast_signed(), command, state, style, data, label: None }, string }
}

/// WM_NCCALCSIZE の長方形の上を仕切り線の分だけ下げた長方形 (32 ビットで回る)。
///
/// # 契約
/// - 後: 上に [`DIVIDER`] を足した長方形 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn framed(mut rect: Rect<u32>) -> Rect<u32> {
    rect.top = rect.top.wrapping_add(DIVIDER.cast_unsigned());
    rect
}

/// CreateToolbarEx の、測った形の引数。
#[derive(Clone, Copy, Debug)]
pub struct Request {
    /// hBMInst。
    pub instance: u32,
    /// wBMID。
    pub bitmap: u32,
    /// uStructSize。
    pub size: u32,
    /// dxButton・dyButton・dxBitmap・dyBitmap がすべて 0 か。
    pub default_sizes: bool,
}

/// 作れる CreateToolbarEx の引数なら、その Windows の画像の番号。
///
/// # 契約
/// - 拒む: HINST_COMMCTRL の IDB_STD_SMALL_COLOR (0) と IDB_VIEW_SMALL_COLOR (4)、大きさ 0、uStructSize 20 の他は `None`
/// - 後: 画像の番号 @test(sake::guests toolbarex::the_default_host_matches_windows)
#[must_use]
pub fn system_images(request: &Request) -> Option<u32> {
    let known = request.instance == HINST_COMMCTRL && matches!(request.bitmap, 0 | 4);
    (known && request.size == BUTTON_BYTES && request.default_sizes).then_some(request.bitmap)
}

/// TB_GETBUTTON が書く TBBUTTON の 5 語 (文字の番地は 0)。
///
/// # 契約
/// - 拒む: 文字のあるボタンは `None` (実機の iString の値を測っていない)
/// - 後: 欄の順の語 @test(sake::guests toolbarex::the_default_host_matches_windows)
#[must_use]
pub fn words(button: &Button) -> Option<[u32; 5]> {
    button.label.is_none().then_some([button.bitmap.cast_unsigned(), button.command, u32::from_le_bytes([button.state, button.style, 0, 0]), button.data, 0])
}

#[cfg(test)]
mod tests;
