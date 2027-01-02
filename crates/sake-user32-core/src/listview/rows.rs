//! 一覧の列と項目と、その文字。文字は UTF-16 で持ち、A のメッセージは呼ぶ側で既定の ANSI コードページに替える
//! (Windows 実機 guest/listwide.golden)。

use sake_save::Save;

/// 列一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Column {
    /// 見出しの文字。
    pub text: Vec<u16>,
    /// 幅。
    pub width: u32,
    /// LVCFMT_*。
    pub format: u32,
    /// 足したときの iSubItem (LVCF_SUBITEM が無ければ 0)。
    pub subitem: u32,
}

/// I_IMAGECALLBACK。
pub const ASKED_IMAGE: u32 = u32::MAX;

/// 項目一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Row {
    /// 項目と副項目の文字 (無いものは親に問う)。
    pub cells: Vec<Option<Vec<u16>>>,
    /// LVIS_*。
    pub state: u32,
    /// 利用者の値。
    pub param: u32,
    /// 像の番号 ([`ASKED_IMAGE`] は親に問う)。
    pub image: u32,
}

/// 番号 `item` の項目。
#[must_use]
pub(crate) fn row_at(rows: &[Row], item: u32) -> Option<&Row> {
    usize::try_from(item).ok().and_then(|at| rows.get(at))
}

impl Row {
    /// 文字も値も状態も無い項目 `count` 個。
    #[cfg(test)]
    pub(crate) fn blank(count: usize) -> Vec<Row> {
        (0..count).map(|_| Row { cells: Vec::new(), state: 0, param: 0, image: 0 }).collect()
    }

    /// 副項目 `subitem` の文字。持たなければ `None`。
    #[must_use]
    pub fn cell(&self, subitem: u32) -> Option<&Vec<u16>> {
        self.cells.get(usize::try_from(subitem).ok()?).and_then(Option::as_ref)
    }

    /// 副項目 `subitem` の文字を除き、後の副項目を詰める。
    pub fn remove_cell(&mut self, subitem: u32) {
        let Ok(at) = usize::try_from(subitem) else { return };
        if at < self.cells.len() {
            self.cells.remove(at);
        }
    }

    /// 副項目 `subitem` の文字を置き換える。間の副項目は持たないまま。番号が番地の幅を超えれば何もしない。
    pub fn set_cell(&mut self, subitem: u32, text: Option<Vec<u16>>) {
        let Ok(at) = usize::try_from(subitem) else { return };
        if self.cells.len() <= at {
            self.cells.resize(at.saturating_add(1), None);
        }
        if let Some(cell) = self.cells.get_mut(at) {
            *cell = text;
        }
    }
}

/// `text` を NUL を含めて `room` 単位の入れ物に入る形にする。入れ物の大きさが 0 なら `None`。
#[must_use]
pub fn fitted<T: Copy + Default>(text: &[T], room: usize) -> Option<Vec<T>> {
    let kept = room.checked_sub(1)?.min(text.len());
    let mut out = text.get(..kept)?.to_vec();
    out.push(T::default());
    Some(out)
}

/// 形を替えた文字 `text` の、`room` 単位の入れ物に書く分。入り切れば NUL を足し、入り切らなければ `room` 単位だけで NUL は無い。
#[must_use]
pub fn converted<T: Copy + Default>(text: &[T], room: usize) -> Option<Vec<T>> {
    let mut out = text.get(..text.len().min(room))?.to_vec();
    if out.len() < room {
        out.push(T::default());
    }
    Some(out)
}

/// UTF-16 の `units` 語の入れ物のバイト数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 語の数の 2 倍 @test(a_wide_buffer_has_two_bytes_a_unit)
#[must_use]
pub const fn wide_bytes(units: u32) -> Option<u32> {
    units.checked_mul(2)
}
