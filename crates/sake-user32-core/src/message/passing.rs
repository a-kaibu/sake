//! 64 ビットのプログラムが手続きへ送るメッセージの引数を、32 ビットの処理が受ける形にする計算。

use sake_win64::message::{Lparam, Sent, Unshaped, Words, lparam, theme_words};
use sake_win64::types::{Kind, Lost};

#[cfg(test)]
mod tests;

/// 既定の処理が中身に大きさを書くメッセージ。
use crate::wm::WM_UAHMEASUREMENUITEM;

/// LPARAM の指す物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointee {
    /// 値か、どちらの幅でも同じ形の物。下の 32 ビットで指せる。
    Same,
    /// 幅で形の変わる構造体。32 ビットの処理へは写しを渡す。
    Copied(Shape),
    /// 32 ビットの処理へは渡せない (形を確かめていないか、受けた側が中身を書く)。
    Unpassable,
}

/// LPARAM を受けるウィンドウのクラス。WM_USER からの番号の意味はクラスが決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    /// msctls_statusbar32。
    StatusBar,
    /// SysTreeView32。
    TreeView,
    /// ToolbarWindow32。
    Toolbar,
    /// 他のクラス。
    Other,
}

/// msctls_statusbar32 の、番地の指す物 (int の並び・RECT・UTF-16 の文字列) がどちらの幅でも同じ形のメッセージ: SB_SETPARTS・
/// SB_GETPARTS・SB_GETBORDERS・SB_GETRECT・SB_SETTEXTW・SB_GETTEXTLENGTHW・SB_GETTEXTW・SB_ISSIMPLE。
const STATUS_SAME: [u32; 8] = [0x0404, 0x0406, 0x0407, 0x040A, 0x040B, 0x040C, 0x040D, 0x040E];

/// SysTreeView32 の TVM_* の番号 (TV_FIRST から)。番地の指す構造体は、手続きが呼んだ幅で読み書きするので、そのまま渡せる。
const TREE_MESSAGES: core::ops::RangeInclusive<u32> = 0x1100..=0x1140;

/// ToolbarWindow32 の TB_* の番号 (WM_USER から)。番地の指す構造体は、手続きが呼んだ幅で読み書きするので、そのまま渡せる。
const TOOLBAR_MESSAGES: core::ops::RangeInclusive<u32> = 0x0401..=0x0480;

/// 幅で形の変わる構造体の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape(Kind);

impl Shape {
    /// 64 ビットの形の大きさ。型の表に無ければ `None`。
    ///
    /// # 契約
    /// - 後: 型の表の 64 ビットの大きさ @test(a_structure_that_changes_its_shape_is_copied)
    #[must_use]
    pub fn wide_len(self) -> Option<usize> {
        self.0.sizes().map(|(_, wide)| wide)
    }

    /// 32 ビットの形の `narrow` を、64 ビットの形の `wide` へ書き戻す。欄の間は変えない。
    ///
    /// # 契約
    /// - 拒む: 長さが違えば [`Lost`] @test(a_structure_that_changes_its_shape_is_copied)
    /// - 後: 欄は広げた値 @test(a_structure_that_changes_its_shape_is_copied)
    /// - 失敗: 変えうる wide — 広げられない欄の前は書いてある
    pub fn widened(self, narrow: &[u8], wide: &mut [u8]) -> Result<(), Lost> {
        self.0.widened(narrow, wide)
    }

    /// 64 ビットの形の `bytes` を 32 ビットの形にする。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、32 ビットに収まらない欄があれば [`Lost`] @test(a_structure_that_changes_its_shape_is_copied)
    /// - 後: 32 ビットの形の並び @test(a_structure_that_changes_its_shape_is_copied)
    pub fn narrowed(self, bytes: &[u8]) -> Result<Vec<u8>, Lost> {
        self.0.narrowed(bytes)
    }
}

/// 番号と引数の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raw {
    /// 番号。
    pub message: u32,
    /// WPARAM。
    pub wparam: u64,
    /// LPARAM。
    pub lparam: u64,
}

/// メッセージ `raw` を、user32 の中の処理が読む語にする ([`theme_words`])。
///
/// # 契約
/// - 拒む: WM_THEMECHANGED の、戻すと化ける値なら [`Unshaped`] @test(the_theme_message_is_read_as_user32_sends_it)
/// - 後: WM_THEMECHANGED のほかは変えない @test(the_theme_message_is_read_as_user32_sends_it)
pub fn read_by_user32(raw: Raw) -> Result<Raw, Unshaped> {
    let words = theme_words(Words { message: u64::from(raw.message), wparam: raw.wparam, lparam: raw.lparam })?;
    Ok(Raw { wparam: words.wparam, lparam: words.lparam, ..raw })
}

/// メッセージ `raw` の LPARAM が指す、幅で形の変わる構造体の形。0 と、変わらないものと、知らないメッセージは `None`。
///
/// # 契約
/// - 後: 上の通り @test(a_structure_that_changes_its_shape_is_copied)
#[must_use]
pub fn shape(raw: Raw) -> Option<Shape> {
    match known(raw) {
        Some(Lparam::Pointed(kind)) if kind.sizes().is_some_and(|(narrow, wide)| narrow != wide) => Some(Shape(kind)),
        Some(Lparam::Plain | Lparam::Pointed(_) | Lparam::Unknown) | None => None,
    }
}

/// 0 でない LPARAM の形。
fn known(raw: Raw) -> Option<Lparam> {
    if raw.lparam == 0 {
        return None;
    }
    // 形を決める WPARAM は下の 32 ビット。
    let wparam = match raw.wparam.to_le_bytes().first_chunk::<4>() {
        Some(low) => u32::from_le_bytes(*low),
        None => 0,
    };
    Some(lparam(Sent { message: raw.message, wparam }))
}

/// クラス `to` のウィンドウへのメッセージ `raw` の LPARAM が指す物。
///
/// # 契約
/// - 後: 0 は [`Pointee::Same`]。形の変わる構造体は [`Pointee::Copied`] (中身を書く WM_UAHMEASUREMENUITEM は
///   [`Pointee::Unpassable`])、形を知らないメッセージは [`Pointee::Unpassable`] @test(a_structure_that_changes_its_shape_is_copied)。状態の帯の番地は形が同じなら、木の TVM_* は手続きが幅ごとに読むので [`Pointee::Same`]
///   @test(status_bars_read_their_own_numbers) @test(tree_views_take_their_own_numbers) @test(sake::guests statuswide::the_default_host_matches_windows) @test(sake::guests x64treeview::the_default_host_matches_windows)
#[must_use]
pub fn pointee(to: Receiver, raw: Raw) -> Pointee {
    if (to == Receiver::TreeView && TREE_MESSAGES.contains(&raw.message)) || (to == Receiver::Toolbar && TOOLBAR_MESSAGES.contains(&raw.message)) {
        return Pointee::Same;
    }
    if to == Receiver::StatusBar && STATUS_SAME.contains(&raw.message) {
        return Pointee::Same;
    }
    match shape(raw) {
        // 受けた側が中身を書くので、写しを渡せない。
        Some(_) if raw.message == WM_UAHMEASUREMENUITEM => Pointee::Unpassable,
        Some(shape) => Pointee::Copied(shape),
        None if known(raw) == Some(Lparam::Unknown) => Pointee::Unpassable,
        None => Pointee::Same,
    }
}
