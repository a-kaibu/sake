//! 読んだ行の並び。

use super::*;

/// 読んだ画素。ファイルに画素の無い行は持たず、どれも同じ一行で答える。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Rows {
    /// ファイルに画素のある行。
    #[save(1)]
    pub(super) held: BTreeMap<u32, Vec<u8>>,
    /// ほかの行。
    #[save(2)]
    pub(super) blank: Vec<u8>,
}

impl Rows {
    /// `blank` だけの絵。
    ///
    /// # 契約
    /// - 後: どの行も `blank` @test(rows_without_data_are_blank)
    pub(super) const fn new(blank: Vec<u8>) -> Rows {
        Rows { held: BTreeMap::new(), blank }
    }

    /// `y` 行目を `row` にする。
    ///
    /// # 契約
    /// - 後: `y` 行目は `row`、ほかの行は前のまま @test(rows_without_data_are_blank)
    #[flux_rs::spec(fn(&mut Self, u32, Vec<u8>))]
    pub(super) fn put(&mut self, y: u32, row: Vec<u8>) {
        self.held.insert(y, row);
    }

    /// `y` 行目を取り出す。書き換えて [`Rows::put`] で戻す。
    ///
    /// # 契約
    /// - 後: `y` 行目。無ければ `blank` の写し @test(rows_without_data_are_blank)
    #[flux_rs::spec(fn(&mut Self, u32) -> Vec<u8>)]
    pub(super) fn take(&mut self, y: u32) -> Vec<u8> {
        self.held.remove(&y).absent_with(Absent::NotFound, || self.blank.clone())
    }

    /// `y` 行目の、詰めた画素。
    ///
    /// # 契約
    /// - 後: ファイルに画素があればその行、無ければほかの行と同じ一行 @test(rows_without_data_are_blank)
    #[must_use]
    pub fn row(&self, y: u32) -> &[u8] {
        self.held.get(&y).absent(Absent::NotFound, &self.blank)
    }
}
