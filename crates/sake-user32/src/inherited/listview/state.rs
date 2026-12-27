//! 一覧の状態 ([`super`])。

use crate::User;
use crate::cases::User32Case;
use crate::inherited::Inherited;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake_save::Save;
use sake_user32_core::listview::keys::Swallow;
use super::press::Pressing;
use super::{API};

/// 列一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Column {
    /// 見出しの文字。
    #[save(1)]
    pub(super) text: Vec<u8>,
    /// 幅。
    #[save(2)]
    pub(super) width: u32,
    /// LVCFMT_*。
    #[save(3)]
    pub(super) format: u32,
}

/// 項目一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Row {
    /// 項目と副項目の文字 (無いものは親に問う)。
    #[save(1)]
    pub(super) cells: Vec<Option<Vec<u8>>>,
    /// LVIS_*。
    #[save(2)]
    pub(super) state: u32,
    /// 利用者の値。
    #[save(3)]
    pub(super) param: u32,
}

/// 一覧の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct ListView {
    /// 列 (並びの順)。
    #[save(1)]
    pub(super) columns: Vec<Column>,
    /// 項目 (並びの順)。
    #[save(2)]
    pub(super) rows: Vec<Row>,
    /// 一つしか選べないか (LVS_SINGLESEL)。
    #[save(3)]
    pub(super) single: bool,
    /// id (知らせの idFrom と wParam)。
    #[save(4)]
    pub(super) id: u32,
    /// 知らせを受ける親。
    #[save(5)]
    pub(super) parent: u32,
    /// WM_SETFONT で覚えたフォント (0 は一覧の既定のフォント)。
    #[save(6)]
    pub(super) font: u32,
    /// 選びの起点。
    #[save(7, absent = None)]
    pub(super) mark: Option<u32>,
    /// 先頭の行。`None` は、行の高さを測っていないフォントの一覧を動かして分からない。
    #[save(8, absent = Some(0))]
    pub(super) top: Option<u32>,
    /// この後で受け流す文字の数。
    #[save(9, absent = Swallow::default())]
    pub(super) swallow: Swallow,
    /// 初めて要るときに作る、一覧の既定のフォント (0 はまだ無い)。
    #[save(10, absent = 0)]
    pub(super) own_font: u32,
    /// 行の高さ (画素)。
    #[save(11, absent = 16)]
    pub(super) line: u32,
    /// ボタンが離れるのを待っている押し方。
    #[save(12, absent = None)]
    pub(super) pressing: Option<Pressing>,
}

impl ListView {
    pub(super) fn states(&self) -> Vec<u32> {
        self.rows.iter().map(|row| row.state).collect()
    }

    pub(super) fn count(&self) -> Result<u32, End> {
        u32::try_from(self.rows.len()).map_err(|_| sake::win::state("一覧の項目の数が 32 ビットを超えた"))
    }

    pub(super) fn row(&self, item: u32) -> Option<&Row> {
        self.rows.get(sake::guest::host_len(item))
    }

    pub(super) fn row_mut(&mut self, item: u32) -> Option<&mut Row> {
        self.rows.get_mut(sake::guest::host_len(item))
    }
}

impl Row {
    pub(super) fn cell(&self, subitem: u32) -> Option<&Vec<u8>> {
        self.cells.get(sake::guest::host_len(subitem)).and_then(Option::as_ref)
    }

    pub(super) fn set_cell(&mut self, subitem: u32, text: Option<Vec<u8>>) {
        let at = sake::guest::host_len(subitem);
        if self.cells.len() <= at {
            self.cells.resize(at.saturating_add(1), None);
        }
        if let Some(cell) = self.cells.get_mut(at) {
            *cell = text;
        }
    }
}

/// 一覧 `hwnd` の状態。
pub(super) fn state_of(user: &mut User, hwnd: Hwnd) -> Result<&mut ListView, End> {
    match user.inherited.get_mut(&hwnd) {
        Some(Inherited::List(list)) => Ok(list),
        Some(Inherited::Tab(_) | Inherited::Combo(_)) | None => Err(unsupported(API, User32Case::DerivedControlState)),
    }
}
