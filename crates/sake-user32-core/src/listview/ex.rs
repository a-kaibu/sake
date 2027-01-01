//! レポート表示の SysListView32 の、拡張の様式と行の高さ。
//!
//! Windows 実機 (guest/listimages.golden) で測った決まり:
//! - LVM_SETEXTENDEDLISTVIEWSTYLE の欄の指定が 0 なら値で全て置き換え、他は指定の欄だけを替え、前の様式を答える。
//! - 拡張の様式を一度でも指定すると (値が変わらなくても) 見出しが置かれ、行は見出しの高さだけ下がる。
//! - 小さい像のリストを与えると行の高さは既定の行と像の高さに 1 を足した大きい方になり、像のリストを外しても行と像の幅は変わらない。

use sake_save::Save;

use super::scroll::{Header, RowHeight};

#[cfg(test)]
mod tests;

/// LVS_EX_GRIDLINES (描き方だけを変える)。
const GRIDLINES: u32 = 0x0001;
/// LVS_EX_HEADERDRAGDROP (見出しの操作だけを変える)。
const HEADERDRAGDROP: u32 = 0x0010;
/// LVS_EX_FULLROWSELECT。
const FULLROWSELECT: u32 = 0x0020;

/// 拡張の様式を受けた一覧の、見出し (無い一覧はクライアントの上の端) と行の間の空き (画素、Windows 実機 guest/dlglist.golden・
/// guest/listshow.golden)。
pub const SPACE: u32 = 2;

/// 既定のフォントの一覧の見出し。
pub const HEADER: Header = Header(19);

/// 一覧の拡張の様式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Extended {
    /// LVS_EX_* の旗。
    pub flags: u32,
}

/// LVM_SETEXTENDEDLISTVIEWSTYLE の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExChange {
    /// 替える欄 (0 は全て)。
    pub mask: u32,
    /// 新しい値。
    pub value: u32,
}

impl ExChange {
    /// 様式 `old` に当てた後の様式。
    ///
    /// # 契約
    /// - 後: 欄の指定が 0 なら値、他は指定の欄だけが値 @test(a_change_replaces_the_named_bits) @test(sake::guests listimages::the_default_host_matches_windows)
    #[must_use]
    pub const fn applied(self, old: Extended) -> Extended {
        let flags = if self.mask == 0 { self.value } else { old.flags & !self.mask | self.value & self.mask };
        Extended { flags }
    }
}

impl Extended {
    /// 動きを測った旗だけを持つか。
    ///
    /// # 契約
    /// - 後: 罫線と見出しの引きずりと行全体の選びの他が無ければ真 @test(a_change_replaces_the_named_bits)
    #[must_use]
    pub const fn measured(self) -> bool {
        self.flags & !(GRIDLINES | HEADERDRAGDROP | FULLROWSELECT) == 0
    }

    /// 罫線を引くか。
    ///
    /// # 契約
    /// - 後: LVS_EX_GRIDLINES があれば真 @test(a_change_replaces_the_named_bits)
    #[must_use]
    pub const fn gridlines(self) -> bool {
        self.flags & GRIDLINES != 0
    }

    /// 行全体を選ぶか。
    ///
    /// # 契約
    /// - 後: LVS_EX_FULLROWSELECT があれば真 @test(a_change_replaces_the_named_bits)
    #[must_use]
    pub const fn full_row(self) -> bool {
        self.flags & FULLROWSELECT != 0
    }
}

/// 高さ `icon` の小さい像を持つ、文字の行が `text` の一覧の行の高さ。
///
/// # 契約
/// - 後: 文字の行と、像の高さに 1 を足した大きい方 @test(a_row_holds_the_icon) @test(sake::guests listimages::the_default_host_matches_windows)
#[must_use]
pub fn row_for_icon(icon: u32, text: RowHeight) -> RowHeight {
    RowHeight(text.0.max(icon.saturating_add(1)))
}
