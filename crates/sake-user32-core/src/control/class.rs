//! 手続きがホストのシステムのクラス。

/// 手続きがホストのシステムのクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemClass {
    /// #32770。
    Dialog,
    /// Button。
    Button,
    /// Edit。
    Edit,
    /// Static。
    Static,
    /// ComboBox。
    ComboBox,
    /// ListBox (ダイアログの普通の一覧、sake-user32 の control::listbox)。
    ListBox,
    /// msctls_progress32 (comctl32)。
    Progress,
    /// SysTabControl32 (comctl32 5.82。手続きは引き継ぐときと同じ sake-user32 の inherited::tab)。
    Tab,
    /// SysListView32 (comctl32 5.82。手続きは sake-user32 の inherited::listview)。
    ListView,
    /// SysHeader32 (一覧の見出し。手続きは sake-user32 の inherited::listview)。
    Header,
    /// RICHEDIT (riched32 の RichEdit 1.0、sake-user32 の richedit)。
    RichEdit,
    /// RichEdit20A (riched32 が一緒に読み込む riched20、sake-user32 の richedit)。
    RichEdit20A,
    /// RichEdit20W (riched20 の W 版のクラス)。
    RichEdit20W,
    /// VideoRenderer (動画を映す quartz のウィンドウ、sake-user32 の screen)。
    Screen,
    /// #32768 (開いたポップアップメニュー、sake-user32 の menu::tracking)。
    PopupMenu,
    /// ToolbarWindow32 (comctl32。手続きは sakecomctl32 の ToolbarProc)。
    Toolbar,
    /// ReBarWindow32 (comctl32。手続きは sakecomctl32 の RebarProc)。
    Rebar,
    /// ScrollBar (sake-user32 の control::scrollbar)。
    ScrollBar,
    /// msctls_statusbar32 (comctl32。手続きは sakecomctl32 の StatusProc)。
    StatusBar,
    /// ComboBoxEx32 (comctl32。手続きは sakecomctl32 の ComboExProc)。
    ComboBoxEx,
    /// tooltips_class32 (comctl32。手続きは sakecomctl32 の ToolTipProc)。
    ToolTip,
    /// SysTreeView32 (comctl32。手続きは sakecomctl32 の TreeProc)。
    TreeView,
}

impl SystemClass {
    /// クラスの名前 (Windows の GetClassNameA の綴り)。
    ///
    /// # 契約
    /// - 後: Windows 実機 (guest/dialog.golden の class) の綴り @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Dialog => b"#32770",
            Self::Button => b"Button",
            Self::Edit => b"Edit",
            Self::Static => b"Static",
            Self::ComboBox => b"ComboBox",
            Self::ListBox => b"ListBox",
            Self::Progress => b"msctls_progress32",
            Self::Tab => b"SysTabControl32",
            Self::ListView => b"SysListView32",
            Self::Header => b"SysHeader32",
            Self::RichEdit => b"RICHEDIT",
            Self::RichEdit20A => b"RichEdit20A",
            Self::RichEdit20W => b"RichEdit20W",
            Self::Screen => b"VideoRenderer",
            Self::PopupMenu => b"#32768",
            Self::Toolbar => b"ToolbarWindow32",
            Self::Rebar => b"ReBarWindow32",
            Self::ScrollBar => b"ScrollBar",
            Self::StatusBar => b"msctls_statusbar32",
            Self::ComboBoxEx => b"ComboBoxEx32",
            Self::ToolTip => b"tooltips_class32",
            Self::TreeView => b"SysTreeView32",
        }
    }

    /// クラスのアトム (ゲストのクラスの 0xC000 からの番号と重ならない。#32770 は名前の通り 32770)。DLL が登録する大域の
    /// クラス (RICHEDIT・RichEdit20A) はゲストのクラスと同じアトムの表から登録したときに取るので `None`。
    ///
    /// # 契約
    /// - 拒む: DLL のクラスは `None`
    /// - 後: user32 のクラスは 0xC000 より小さい、クラスごとに違う番号 @kani(user_system_class_atoms_differ)
    #[must_use]
    pub const fn atom(self) -> Option<u16> {
        match self {
            Self::Dialog => Some(0x8002),
            Self::Button => Some(0x8080),
            Self::Edit => Some(0x8081),
            Self::Static => Some(0x8082),
            Self::ComboBox => Some(0x8085),
            Self::ListBox => Some(0x8083),
            Self::ScrollBar => Some(0x8084),
            Self::Progress => Some(0x80A0),
            Self::Tab => Some(0x80A1),
            Self::PopupMenu => Some(0x8000),
            Self::Toolbar | Self::Rebar | Self::StatusBar | Self::ComboBoxEx | Self::ListView | Self::Header | Self::RichEdit | Self::RichEdit20A | Self::RichEdit20W | Self::Screen | Self::ToolTip | Self::TreeView => None,
        }
    }

    /// ウィンドウごとの追加のバイト数 (ダイアログは DLGWINDOWEXTRA。user32 のコントロールは読ませない)。
    ///
    /// # 契約
    /// - 後: ダイアログは 30 (DWLP_MSGRESULT・DWLP_DLGPROC・DWLP_USER の 3 語と Windows の内部の欄)、RICHEDIT・RichEdit20A は 4 (guest/richedit.golden の window_extra)、他は 0 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    #[must_use]
    pub const fn window_extra(self) -> u32 {
        match self {
            Self::Dialog => 30,
            Self::Toolbar | Self::Tab | Self::RichEdit | Self::RichEdit20A | Self::RichEdit20W => 4,
            Self::Button | Self::Edit | Self::Static | Self::ComboBox | Self::ListBox | Self::Progress | Self::ListView | Self::Header | Self::Screen | Self::PopupMenu | Self::Rebar | Self::ScrollBar | Self::StatusBar | Self::ComboBoxEx | Self::ToolTip | Self::TreeView => 0,
        }
    }
}
