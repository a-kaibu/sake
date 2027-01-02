//! システムのコントロール (Static・Button・Edit・ComboBox・ScrollBar と comctl32 の msctls_progress32) の状態と、作るときの規則。
//!
//! 手続き (メッセージの扱いと描き方) は sake-user32 の control にある。

pub mod button;
pub mod calc;
pub mod class;
pub mod combofit;
pub mod messages;
pub mod route;
pub mod kind;
pub mod list;
pub mod paint;
pub mod plan;
#[cfg(kani)]
mod proofs;
pub mod style;
#[cfg(test)]
mod tests;

use sake_save::Save;

pub use self::class::SystemClass;
pub use self::kind::Kind;

/// ボタンがマウスを捕まえているわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Hold {
    /// 左のボタンを押している。
    Mouse,
    /// スペースのキーを押している。
    Key,
}

/// ダイアログの子を作ると済む準備。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prepares {
    /// 済ませない。
    Nothing,
    /// 最初の SM_CXSIZE の準備。
    Size,
    /// 最初の SM_CXSIZE の準備と、最初のダイアログの準備。
    SizeAndDialog,
}

/// コントロールの状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Control {
    /// 種類。
    pub kind: Kind,
    /// WM_SETFONT で覚えたフォント (0 は無い)。
    pub font: u32,
    /// 押しているか (ボタン)。
    pub pressed: bool,
    /// ボタンの、マウスの捕まえ方 (捕まえていなければ `None`)。
    pub hold: Option<Hold>,
    /// ComboBoxEx32 の中のコンボボックスと Edit か (UTF-16 で、Edit の変化を親へ CBN_EDITCHANGE で知らせる)。
    pub extended: bool,
    /// CreateWindowExW で作ったコントロールか (文字種が Unicode になる)。
    pub made_wide: bool,
    /// 中の Edit の、背景を描いてから文字を描くまで持っておく DC。
    pub lent_dc: Option<u32>,
    /// Edit の EM_SETMARGINS で置いた余白 (下位の語が左、上位の語が右)。置いていなければ (WM_SETFONT の後も) `None`。
    pub margins: Option<u32>,
}

impl Control {
    /// 作ったばかりのコントロール (押していない)。
    ///
    /// # 契約
    /// - 後: 種類 `kind`・フォント `font` の、押していないコントロール @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(kind: Kind, font: u32) -> Self {
        Control { kind, font, pressed: false, hold: None, extended: false, made_wide: false, lent_dc: None, margins: None }
    }
}

/// マウスのメッセージの受け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    /// 自分が受ける (WM_NCHITTEST に HTCLIENT)。
    Takes,
    /// 下のウィンドウへ通す (WM_NCHITTEST に HTTRANSPARENT)。
    Through,
    /// 止めてある: 当たりを尋ねられずに飛ばされ、下のウィンドウが受ける。
    Stopped,
    /// 測っていない。
    Unmeasured,
}

/// テンプレートの項目から作るコントロールの形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// クラス。
    pub class: SystemClass,
    /// 作った後の様式。
    pub style: u32,
    /// 作った後の拡張の様式 (ダイアログの足す WS_EX_NOPARENTNOTIFY は含まない)。
    pub ex_style: u32,
    /// 種類。
    pub kind: Kind,
}

/// 項目のまわりの事情。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surroundings {
    /// 文字が空か。
    pub blank: bool,
    /// comctl32 を読み込んだか。
    pub comctl32: bool,
    /// Common-Controls 6 の manifest のプロセスか (進み具合の棒は視覚スタイルの棒になり、comctl32 はその時に読み込まれる)。
    pub version6: bool,
}
