//! 面の画素の並びの、ゲストのメモリでの大きさ。

use super::*;

/// 面の画素の並びの、ゲストのメモリでの大きさと 32 ビットの色への直し。
pub(in crate::d3d9) trait Extent: Sized {

    /// 画素の行の幅 (バイト)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: [`Self::line`] を 4 の倍数に切り上げた値 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn pitch(self) -> Result<u32, End>;

    /// 画素の全てのバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 行の幅と塊の行の数の積 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn bytes(self) -> Result<u32, End>;

    /// 画素 `raw` の全てを 32 ビットの色にしたもの。32 ビットの色の形式はそのまま。
    ///
    /// # 契約
    /// - 拒む: 大きさが収まらなければ `End`
    /// - 後: [`Shape::expanded`] の画素 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn unpacked(self, raw: Rc<Vec<u8>>) -> Result<Rc<Vec<u8>>, End>;
}

impl Extent for Shape {

    fn pitch(self) -> Result<u32, End> {
        self.row_bytes().ok_or(state("面の行の幅"))
    }

    fn bytes(self) -> Result<u32, End> {
        self.total_bytes().ok_or(state("面のバイト数"))
    }

    fn unpacked(self, raw: Rc<Vec<u8>>) -> Result<Rc<Vec<u8>>, End> {
        self.expanded(raw).ok_or(state("面のバイト数"))
    }
}
