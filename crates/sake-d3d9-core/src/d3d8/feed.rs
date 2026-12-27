//! 流れから頂点を読む計算: 読むバイトの範囲、入力のレジスター、番号の順につないだ頂点。ゲストのメモリも実行の文脈も知らない。

#[cfg(test)]
mod tests;

use super::shading::Element;
use crate::common::shader::Value;
use crate::common::shader::vs::INPUTS;
use sake_num::host_len;
use sake_ordered::BTreeMap;

/// 歩幅 `stride` の並びの、`from` 番から `count` 個の頂点。一つの頂点は `size` バイトを読む。
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// 初めの頂点。
    pub from: u32,
    /// 頂点の数。
    pub count: u32,
    /// 歩幅。
    pub stride: u32,
    /// 一つの頂点の読むバイト数。
    pub size: u32,
}

/// 並びの先頭からのバイトの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bytes {
    /// 始まり。
    pub skip: u32,
    /// 長さ。
    pub len: u32,
}

impl Reach {
    /// 読むバイトの範囲。長さ `length` の並びに収まるものだけ (`None` は長さの決まらない並び)。
    ///
    /// # 契約
    /// - 拒む: 並びの外か 32 ビットの外へ出れば `None`
    /// - 後: 始まりは初めの番号と歩幅の積、終わりは最後の頂点の `size` バイト目。頂点が無ければ長さ 0 @test(sake_d3d9_core::d3d8::feed::tests::a_reach_ends_at_the_last_vertex)
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn within(self, length: Option<u32>) -> Option<Bytes> {
        let skip = self.from.checked_mul(self.stride)?;
        let len = match self.count.checked_sub(1) {
            Some(more) => more.checked_mul(self.stride)?.checked_add(self.size)?,
            None => 0,
        };
        let end = skip.checked_add(len)?;
        length.is_none_or(|length| end <= length).then_some(Bytes { skip, len })
    }
}

/// 流れ `stream` の一つの頂点の中で、宣言が読む終わりの位置。
///
/// # 契約
/// - 後: その流れの要素の終わりの最大。要素がなければ 0 @test(sake_d3d9_core::d3d8::feed::tests::the_vertex_end_is_the_furthest_element) @test(sake::guests d3d8vsout::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの番号でも
#[must_use]
pub fn vertex_end(elements: &[Element], stream: u32) -> u32 {
    let mut end = 0;
    for element in elements {
        if element.stream == stream {
            end = element.offset.saturating_add(element.format.size()).max(end);
        }
    }
    end
}

/// 一つの流れから読んだ頂点のバイトと歩幅。
#[derive(Clone, Debug)]
pub struct Feed {
    /// 歩幅。
    pub stride: u32,
    /// 読んだバイト。
    pub bytes: Vec<u8>,
}

/// 流れ `feed` の `index` 番の頂点の、要素 `element` から後ろのバイト。
fn element_at<'a>(feed: &'a Feed, element: &Element, index: u32) -> Option<&'a [u8]> {
    let at = host_len(index.checked_mul(feed.stride)?.checked_add(element.offset)?);
    feed.bytes.get(at..)
}

/// 流れ `feeds` の `index` 番の頂点の入力のレジスター。
///
/// # 契約
/// - 拒む: 頂点が流れの外なら `None`
/// - 後: 要素ごとの値をそのレジスターに置き、他は 0 @test(sake_d3d9_core::d3d8::feed::tests::inputs_and_joined_bytes_read_the_same_vertex) @test(sake::guests d3d8vs::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn inputs(elements: &[Element], feeds: &BTreeMap<u32, Feed>, index: u32) -> Option<[Value; INPUTS]> {
    let mut inputs = [[0.0; 4]; INPUTS];
    for element in elements {
        let bytes = element_at(feeds.get(&element.stream)?, element, index)?;
        *inputs.get_mut(host_len(element.register))? = element.format.read(bytes)?;
    }
    Some(inputs)
}

/// 流れ `feeds` の `index` 番の頂点の、`elements` の順につないだバイト。
///
/// # 契約
/// - 拒む: 頂点が流れの外なら `None`
/// - 後: つないだバイト @test(sake_d3d9_core::d3d8::feed::tests::inputs_and_joined_bytes_read_the_same_vertex) @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn joined(elements: &[Element], feeds: &BTreeMap<u32, Feed>, index: u32) -> Option<Vec<u8>> {
    let mut joined = Vec::new();
    for element in elements {
        let bytes = element_at(feeds.get(&element.stream)?, element, index)?;
        joined.extend_from_slice(bytes.get(..host_len(element.format.size()))?);
    }
    Some(joined)
}

/// 歩幅 `stride` バイトの頂点の語の数。
///
/// # 契約
/// - 後: バイト数の 4 分の 1 @test(sake_d3d9_core::d3d8::feed::tests::bytes_make_words)
///
/// 篩型で絞らない: 引数はどの値でも
#[must_use]
pub fn vertex_words(stride: u32) -> usize {
    host_len(stride / 4)
}

/// 小さい桁から 4 バイトずつの語。
///
/// # 契約
/// - 後: 4 バイトに満たない端は持たない @test(sake_d3d9_core::d3d8::feed::tests::bytes_make_words)
///
/// 篩型で絞らない: どのバイトでも
#[must_use]
pub fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect()
}

/// 範囲の後ろへ読み足す長さ。
#[derive(Clone, Copy, Debug)]
pub struct Tail {
    /// 並びの長さ。
    pub length: u32,
    /// 読み足す限り。
    pub most: u32,
}

impl Bytes {
    /// 番地 `base` の並びの中の、この範囲の先頭の番地。
    ///
    /// # 契約
    /// - 後: `base` に始まりを足した 32 ビットの番地 (あふれは回り込む) @test(sake_d3d9_core::d3d8::feed::tests::a_reach_ends_at_the_last_vertex)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub const fn address(self, base: u32) -> u32 {
        base.wrapping_add(self.skip)
    }

    /// この範囲と、後ろの `tail.most` バイトまで (並びの中だけ) を合わせた長さ。
    ///
    /// # 契約
    /// - 後: 長さ以上で、足す分は並びの中の残りと限りの小さい方 @test(sake_d3d9_core::d3d8::feed::tests::a_reach_ends_at_the_last_vertex)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[must_use]
    pub fn with_tail(self, Tail { length, most }: Tail) -> u32 {
        let more = length.saturating_sub(self.skip.saturating_add(self.len)).min(most);
        self.len.saturating_add(more)
    }
}

/// 一つの頂点として読む大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    /// 頂点の形のバイト数。
    pub layout: u32,
    /// 後ろに読み足すバイト数。
    pub stray: u32,
}

impl Vertex {
    /// 合わせたバイト数。
    ///
    /// # 契約
    /// - 後: 二つの和 (32 ビットで止まる) @test(sake_d3d9_core::d3d8::feed::tests::strided_vertices_start_a_stride_apart)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[must_use]
    pub const fn size(self) -> u32 {
        self.layout.saturating_add(self.stray)
    }
}

/// 読んだバイトの中の頂点の並び方。
#[derive(Clone, Copy, Debug)]
pub struct Strided {
    /// 頂点の数。
    pub count: u32,
    /// 歩幅。
    pub stride: u32,
    /// 一つの頂点として読むバイト数。後ろの頂点に重なってよい。
    pub size: u32,
}

/// `bytes` の中の頂点ごとの語。
///
/// # 契約
/// - 拒む: 頂点の始まりが `bytes` の外なら `None`
/// - 後: 歩幅ごとの始まりから `size` バイトまで (`bytes` の中だけ) の語 @test(sake_d3d9_core::d3d8::feed::tests::strided_vertices_start_a_stride_apart)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn strided(bytes: &[u8], Strided { count, stride, size }: Strided) -> Option<Vec<Vec<u32>>> {
    let (stride, size) = (host_len(stride), host_len(size));
    (0..host_len(count)).map(|index| bytes.get(index.saturating_mul(stride)..).and_then(|rest| rest.get(..rest.len().min(size))).map(words)).collect()
}
