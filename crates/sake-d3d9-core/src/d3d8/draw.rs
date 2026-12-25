//! 描画の組み立て: 種類と数から描き方を決め、読む頂点の範囲を求め、読んだ頂点を描く先に描く。
//!
//! 画素の規則は状態の組ごとに Windows 実機 (guest/d3d8scene.golden・d3d8draw.golden) で測ったものだけを持ち、他の組は [`Refusal`] で拒む。

use super::pipeline::{pipeline, stages_on};
use super::state::{Key, SOFTWARE_VERTICES, State};
use sake_raster::shading::indices::Width;
use sake_num::host_len;
use sake_raster::fixed3d::{Format, Layout, Level, Shape, Target};

/// 描かない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 頂点シェーダーか画素シェーダーの描画。
    Shader,
    /// 画素を測っていない状態。
    State,
    /// 画素を測っていないテクスチャ。
    Texture,
    /// 頂点の足りない描画か、測っていない頂点の形。
    Vertex,
}

/// 段に据えたテクスチャ。
#[derive(Clone, Debug)]
pub struct Held<'a> {
    /// 平らなテクスチャか。
    pub flat: bool,
    /// 初めの段の形式 (D3DFORMAT)。
    pub format: u32,
    /// 使う最も細かい段。
    pub lod: u32,
    /// 段ごとの画素。写しが無いか、大きさが 16 ビットに収まらなければ `None`。
    pub levels: Vec<Option<Level<'a>>>,
}

/// 描くときの装置。
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    /// 装置の状態。
    pub state: &'a State,
    /// 使う段ごとの、据えたテクスチャ。
    pub textures: &'a [Option<Held<'a>>],
    /// 据えたパレットの 256 の色。
    pub palette: Option<&'a [[u8; 4]]>,
    /// 深度の面の形式 (D3DFORMAT)。
    pub depth: Option<u32>,
}

/// 一回の描画の描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 形。
    kind: Shape,
    /// 頂点の形。
    layout: Layout,
    /// 使う頂点の数。
    vertices: u32,
}

/// 一回の描画の読む頂点。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    /// 並びの先頭から、読み始めるバイトまで。
    pub skip: u32,
    /// 読むバイト数。
    pub len: u32,
    /// 頂点の間のバイト数。
    stride: u32,
    /// 読んだ頂点の中の番号の並び。
    order: Vec<usize>,
}

/// 頂点を CPU で処理する装置で、頂点の数 `used` が 0 の番号付きの描画か。実機は何も描かない。
///
/// # 契約
/// - 後: D3DRS_SOFTWAREVERTEXPROCESSING が立ち、数が 0 なら真 @test(sake::guests d3d8draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (0 と比べるだけ)
#[must_use]
pub fn is_skipped(state: &State, used: u32) -> bool {
    used == 0 && state.word(Key::Render(SOFTWARE_VERTICES), 0) != 0
}

/// 番号のバッファの `start` 番からの `count` 個の番号の、(始まりのバイト, バイト数)。バッファは `length` バイト。
///
/// # 契約
/// - 拒む: バッファの外へ出れば [`Refusal::Vertex`]
/// - 後: 番号の全ての範囲 @test(sake::guests d3d8draw::the_default_host_matches_windows) @test(tests::index_ranges_stay_inside_the_buffer)
///
/// 篩型で絞らない: 引数はどの値でも (外なら拒む)
///
/// # Errors
/// 上の拒む場合。
pub fn index_range(width: Width, (start, count): (u32, u32), length: u32) -> Result<(u32, u32), Refusal> {
    let range = || {
        let (skip, len) = (start.checked_mul(width.bytes())?, count.checked_mul(width.bytes())?);
        (skip.checked_add(len)? <= length).then_some((skip, len))
    };
    range().ok_or(Refusal::Vertex)
}

impl Plan {
    /// 状態 `state` の装置で、番号 `kind` (D3DPRIMITIVETYPE) の形を `count` 個描く描き方。
    ///
    /// # 契約
    /// - 拒む: 頂点シェーダーか、D3DPRIMITIVETYPE の外の種類、頂点の形を据えていないか測っていないなら、その訳
    /// - 後: 描き方。種類が 0 か数が 0 なら、描くものは無い @test(sake::guests d3d8draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
    ///
    /// # Errors
    /// 上の拒む場合。
    pub fn new(state: &State, kind: u32, count: u32) -> Result<Option<Self>, Refusal> {
        let (shader, shape) = (state.word(Key::VertexShader, 0), Shape::of(kind));
        if kind == 0 || (count == 0 && shape.is_some()) {
            return Ok(None);
        }
        if shader & 1 != 0 {
            return Err(Refusal::Shader);
        }
        let (Some(kind), Some(layout)) = (shape, Layout::of(shader)) else { return Err(Refusal::Vertex) };
        Ok(Some(Plan { kind, layout, vertices: kind.vertices(count) }))
    }

    /// 使う頂点の数。
    ///
    /// # 契約
    /// - 後: 形の数の決める頂点の数 @test(sake::guests d3d8draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (覚えた数を返すだけ)
    #[must_use]
    pub const fn vertices(self) -> u32 {
        self.vertices
    }

    /// `start` 番から続く頂点の番号。
    ///
    /// # 契約
    /// - 拒む: 番号が 32 ビットに収まらなければ [`Refusal::Vertex`]
    /// - 後: 使う数だけの続く番号 @test(sake::guests d3d8draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (収まらなければ拒む)
    ///
    /// # Errors
    /// 上の拒む場合。
    pub fn run(self, start: u32) -> Result<Vec<u32>, Refusal> {
        let end = start.checked_add(self.vertices).ok_or(Refusal::Vertex)?;
        Ok((start..end).collect())
    }

    /// `stride` バイトおきの頂点の並びの番号 `order` を描くために読む頂点。`length` は並びのバイト数 (分からなければ `None`)。
    ///
    /// # 契約
    /// - 拒む: 頂点が並びの外か、32 ビットに収まらなければ [`Refusal::Vertex`]
    /// - 後: 番号の頂点を全て含む範囲と、その中の番号。番号が無ければ `None`。間が 0 なら、どの番号も初めの頂点 @test(sake::guests d3d8draw::the_default_host_matches_windows) @test(tests::the_reach_holds_every_indexed_vertex)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外なら拒む)
    ///
    /// # Errors
    /// 上の拒む場合。
    pub fn reach(self, order: &[u32], stride: u32, length: Option<u32>) -> Result<Option<Reach>, Refusal> {
        let (Some(least), Some(most)) = (order.iter().min(), order.iter().max()) else { return Ok(None) };
        let skip = least.checked_mul(stride).ok_or(Refusal::Vertex)?;
        let len = most.checked_sub(*least).and_then(|count| count.checked_mul(stride)).and_then(|len| len.checked_add(self.layout.bytes())).ok_or(Refusal::Vertex)?;
        if length.is_some_and(|length| skip.checked_add(len).is_none_or(|end| end > length)) {
            return Err(Refusal::Vertex);
        }
        let order = order.iter().map(|index| if stride == 0 { 0 } else { host_len(index.wrapping_sub(*least)) }).collect();
        Ok(Some(Reach { skip, len, stride, order }))
    }

    /// 場面 `scene` の描く先 `target` に、読んだ頂点 `vertices` を描く。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない状態・頂点・テクスチャなら、その訳
    /// - 後: 覆った画素だけ変わって真。据えていないパレットのテクスチャか、混ぜる重みの足りない頂点なら何も描かず偽 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: バイトはどの値でも (足りなければ拒む)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(Self, &Scene, &mut Target, &[u8], &Reach) -> Result<bool, Refusal>)]
    pub fn paint(self, scene: &Scene<'_>, target: &mut Target<'_>, vertices: &[u8], reach: &Reach) -> Result<bool, Refusal> {
        let indexed = scene.textures.iter().flatten().any(|held| Format::of(held.format).is_some_and(Format::is_indexed));
        if indexed && scene.palette.is_none() {
            return Ok(false);
        }
        let made = pipeline(scene, self.layout, scene.palette.unwrap_or_default())?;
        // 頂点の間が頂点より狭ければ、隣の頂点と重なるバイトを読む。
        let starts = (0..vertices.len()).step_by(host_len(reach.stride.max(1)));
        let vertices: Vec<&[u8]> = starts.map_while(|start| vertices.get(start..)?.get(..host_len(self.layout.bytes()))).collect();
        made.draw(target, self.layout, self.kind, (&vertices, &reach.order)).ok_or(Refusal::Vertex)
    }
}

/// 状態 `state` の使う段ごとの、据えたテクスチャのオブジェクト (0 は無い)。
///
/// # 契約
/// - 後: 段の順のオブジェクト @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[must_use]
pub fn bound(state: &State) -> Vec<u32> {
    (0..stages_on(state)).map(|stage| state.word(Key::Texture(stage), 0)).collect()
}

#[cfg(test)]
mod tests;
