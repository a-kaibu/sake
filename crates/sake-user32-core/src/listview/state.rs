//! 一覧の状態。

use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::act::Todo;
use super::ex::{Extended, SPACE};
use super::images::Images;
use super::keys::Swallow;
use super::rows::{Column, Row, row_at};
use super::scroll::{Header, Height, RowHeight, View};
use super::search::Search;

#[cfg(test)]
mod tests;

/// ボタンが離れるのを待つ一覧。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pressing {
    /// 押した所の画面の座標。
    pub x: i32,
    /// 押した所の画面の座標。
    pub y: i32,
    /// 離れた後の段。
    pub rest: Vec<Todo>,
    /// 右のボタンか。
    pub right: bool,
    /// ドラッグになったときの段。ドラッグを測っていない押し方は `None`。
    pub drag: Option<Vec<Todo>>,
}

/// 一覧の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct ListView {
    /// WM_SETREDRAW の状態。
    pub redraw: super::repaint::Redraw,
    /// 列 (並びの順)。
    pub columns: Vec<Column>,
    /// 比べる関数を呼んでいる途中の LVM_SORTITEMS。
    pub sorting: Option<Box<super::sort::Pending>>,
    /// 列の表示の並び順。
    pub order: super::order::Order,
    /// 項目 (並びの順)。
    pub rows: Vec<Row>,
    /// 一つしか選べないか (LVS_SINGLESEL)。
    pub single: bool,
    /// id (知らせの idFrom と wParam)。
    pub id: u32,
    /// 知らせを受ける親。
    pub parent: u32,
    /// WM_SETFONT で覚えたフォント (0 は一覧の既定のフォント)。
    pub font: u32,
    /// 選びの起点。
    pub mark: Option<u32>,
    /// 先頭の行。`None` は、行の高さを測っていないフォントの一覧を動かして分からない。
    pub top: Option<u32>,
    /// この後で受け流す文字の数。
    pub swallow: Swallow,
    /// 初めて要るときに作る、一覧の既定のフォント (0 はまだ無い)。
    pub own_font: u32,
    /// 行の高さ (画素)。
    pub line: u32,
    /// ボタンが離れるのを待っている押し方。
    pub pressing: Option<Pressing>,
    /// 親に送る知らせの文字種 (W は WM_NOTIFYFORMAT の答えが NFR_UNICODE)。
    pub encoding: Encoding,
    /// ラベルを編集できるか (LVS_EDITLABELS)。
    pub edit_labels: bool,
    /// 作った関数 (CreateWindowEx) の文字種。
    pub made: Encoding,
    /// 打った字で項目を探す入力。
    pub search: Search,
    /// 像のリスト。
    pub images: Images,
    /// 拡張の様式。
    pub extended: Extended,
    /// 見出しを置かないか (LVS_NOCOLUMNHEADER)。
    pub headless: bool,
    /// 項目の無い一覧の文字を親に問うたか (初めの描画で一度だけ)。
    pub asked_empty: bool,
    /// 行の上の見出しの高さ (画素、置いていなければ 0)。
    pub header: u32,
    /// 拡張の様式を一度でも受けたか (見出しと行の間を空ける)。
    pub spaced: bool,
    /// 見出しのウィンドウ。
    pub head: u32,
}

impl ListView {
    /// 項目の LVIS_* (並びの順)。
    #[must_use]
    pub fn states(&self) -> Vec<u32> {
        let mut states = Vec::new();
        for row in &self.rows {
            states.push(row.state);
        }
        states
    }

    /// 項目の数。32 ビットを超えれば `None`。
    #[must_use]
    pub fn count(&self) -> Option<u32> {
        u32::try_from(self.rows.len()).ok()
    }

    /// 番号 `item` の項目。
    #[must_use]
    pub fn row(&self, item: u32) -> Option<&Row> {
        row_at(&self.rows, item)
    }

    /// 初めの行の上の端 (クライアント座標の画素)。
    ///
    /// # 契約
    /// - 後: 見出しの高さに、拡張の様式を受けた一覧は [`SPACE`] を足す @test(rows_start_below_the_header_and_the_space) @test(sake::guests listshow::the_default_host_matches_windows)
    #[must_use]
    pub const fn rows_top(&self) -> u32 {
        if self.spaced { self.header.saturating_add(SPACE) } else { self.header }
    }

    /// 見えている行。`height` はクライアントの高さ。
    ///
    /// # 契約
    /// - 後: 先頭の行 (分からなければ 0) からの行 @test(a_view_starts_at_the_top_row) @test(sake::guests listpage::the_default_host_matches_windows)
    #[must_use]
    pub fn view(&self, height: u32) -> View {
        View::of(self.top.absent(Absent::Unset, 0), Height(height), RowHeight(self.line), Header(self.rows_top()))
    }
}
