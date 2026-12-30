//! 面の画素の並びの、ゲストのメモリでの大きさ。

use super::*;

/// 面の画素の並びの、ゲストのメモリでの大きさと 32 ビットの色への直し。
pub(in crate::d3d9) trait Extent: Sized {
    /// 幅 `width` 画素の一行の塊のバイト数 (詰め物の無い長さ)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 塊の数と塊のバイト数の積 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn line(self, width: u32) -> Result<u32, End>;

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

    /// [`Shape::converted`] の形式の画素 `raw` の矩形 `part` を、幅が面と同じ 32 ビットの画素 `into` の同じ所に書く。
    ///
    /// # 契約
    /// - 拒む: 行の幅が収まらなければ `End`
    /// - 後: [`Shape::unpack_part`] の画素 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn unpack(self, format: Format, raw: &[u8], part: Rect<u32>, into: &mut [u8]) -> Result<(), End>;

    /// 画素 `raw` の全てを 32 ビットの色にしたもの。32 ビットの色の形式はそのまま。
    ///
    /// # 契約
    /// - 拒む: 大きさが収まらなければ `End`
    /// - 後: [`Shape::expanded`] の画素 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn unpacked(self, raw: Rc<Vec<u8>>) -> Result<Rc<Vec<u8>>, End>;
}

impl Extent for Shape {
    fn line(self, width: u32) -> Result<u32, End> {
        self.line_bytes(width).ok_or(state("面の行の幅"))
    }

    fn pitch(self) -> Result<u32, End> {
        self.row_bytes().ok_or(state("面の行の幅"))
    }

    fn bytes(self) -> Result<u32, End> {
        self.total_bytes().ok_or(state("面のバイト数"))
    }

    fn unpack(self, format: Format, raw: &[u8], part: Rect<u32>, into: &mut [u8]) -> Result<(), End> {
        self.unpack_part(format, raw, part, into).ok_or(state("面の行の幅"))
    }

    fn unpacked(self, raw: Rc<Vec<u8>>) -> Result<Rc<Vec<u8>>, End> {
        self.expanded(raw).ok_or(state("面のバイト数"))
    }
}
