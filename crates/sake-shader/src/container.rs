//! 確かめたシェーダーの入れ物 (DXBC) と、その区画の読み方。ゲストのメモリから読んで確かめるのは sake の側。

use sake_mem::guest::{Va, host_len};

use crate::body::Body;
use crate::part::Tag;

/// 入れ物の中の区画。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// 印。
    pub tag: Tag,
    /// 中身の始まり (入れ物の先頭から)。
    pub body: u32,
    /// 中身のバイト数。
    pub size: u32,
}

/// 確かめた入れ物。
#[derive(Debug)]
pub struct Container {
    /// ゲストのメモリの中の先頭。
    pub data: Va,
    /// 全体のバイト数。
    pub total: u32,
    /// 位置の表の順の区画。
    pub chunks: Vec<Chunk>,
    /// 全体のバイト列。
    pub bytes: Vec<u8>,
}

impl Container {
    /// 印が `wanted` のどれかの区画。前の印ほど優先し、同じ印は位置の表の順で最初のもの。
    ///
    /// # 契約
    /// - 拒む: どの印の区画も無ければ `None`
    /// - 後: 優先の高い印の、最初の区画 @test(sake::guests d3dparts::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 印はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, &[[u8; _]]) -> Option<Chunk>)]
    #[must_use]
    pub fn find(&self, wanted: &[Tag]) -> Option<Chunk> {
        wanted.iter().find_map(|tag| self.chunks.iter().find(|chunk| chunk.tag == *tag)).copied()
    }

    /// 区画 `chunk` の中身のうち、入れ物に収まる所。
    ///
    /// # 契約
    /// - 後: 入れ物の終わりで切った中身 @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 区画は確かめた入れ物のもの (はみ出す所は切る)
    #[flux_rs::spec(fn(&Self, Chunk) -> Body)]
    #[must_use]
    pub fn body(&self, chunk: Chunk) -> Body<'_> {
        let rest = self.bytes.get(host_len(chunk.body)..).unwrap_or_default();
        Body::new(rest.get(..host_len(chunk.size)).unwrap_or(rest), chunk.body)
    }

    /// 区画 `chunk` の中身の先頭から、入れ物の終わりまで。
    ///
    /// # 契約
    /// - 後: 後ろの区画も含む残り @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 区画は確かめた入れ物のもの (はみ出す所は切る)
    #[flux_rs::spec(fn(&Self, Chunk) -> Body)]
    #[must_use]
    pub fn onward(&self, chunk: Chunk) -> Body<'_> {
        Body::new(self.bytes.get(host_len(chunk.body)..).unwrap_or_default(), chunk.body)
    }
}
