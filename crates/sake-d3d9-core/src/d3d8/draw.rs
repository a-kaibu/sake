//! 描画の組み立て: 種類と数から描き方を決め、読む頂点の範囲を求め、読んだ頂点を描く先に描く。
//!
//! 画素の規則は状態の組ごとに Windows 実機 (guest/d3d8scene.golden・d3d8draw.golden) で測ったものだけを持ち、他の組は [`Refusal`] で拒む。

use smallvec::SmallVec;
use super::pipeline::{pipeline, stages_on};
use super::update::Layout as Kind;
use super::state::{Key, SOFTWARE_VERTICES, State, STAGE_COUNT};
use sake_raster::shading::indices::Width;
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_raster::fixed3d::{Format, Layout, Level, Shaded, Shape, Target};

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
    /// 番号で行列を選ぶ頂点の混ぜ。
    IndexedBlend,
    /// 番号の語を重みとして読む混ぜ。
    PackedWeight,
    /// 切り取りの面を掛ける頂点シェーダーの描画。
    ShaderPlane,
}

/// 段に据えたテクスチャ。
#[derive(Clone, Debug)]
pub struct Held<'a> {
    /// テクスチャの種類。
    pub layout: Kind,
    /// 初めの段の形式 (D3DFORMAT)。
    pub format: u32,
    /// 使う最も細かい段。
    pub lod: u32,
    /// 段ごとの画素の、手前からの面 (平らなテクスチャと立方体は一つ)。立方体は面ごとに続けて並ぶ。写しが無いか、大きさが 16 ビットに収まらなければ `None`。
    pub levels: Vec<Option<Vec<Level<'a>>>>,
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
    /// 据えた画素シェーダーのコードの語。
    pub shader: Option<&'a [u32]>,
}

/// 描画の呼び出しの形の引数。
#[derive(Clone, Copy, Debug)]
pub struct Call {
    /// D3DPRIMITIVETYPE の番号。
    pub kind: u32,
    /// 形の数。
    pub count: u32,
    /// 固定の計算の頂点の形。頂点シェーダーの命令を実行するなら `None`。
    pub fvf: Option<u32>,
}

/// 一回の描画の描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 形。
    kind: Shape,
    /// 頂点の形。頂点シェーダーの命令を実行する描画なら `None`。
    layout: Option<Layout>,
    /// 使う頂点の数。
    vertices: u32,
}

/// 隙間なく並んだ頂点の並び。
#[derive(Clone, Copy, Debug)]
pub struct Array {
    /// 頂点のバイト数。
    pub stride: u32,
    /// 並びのバイト数。
    pub len: u32,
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

/// 読む頂点の範囲と、その中の番号の並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// 初めの番号。
    pub least: u32,
    /// 頂点の数。
    pub count: u32,
    /// `least` を 0 とした番号の並び。
    pub order: Vec<usize>,
}

impl Reach {
    /// 隙間なく並んだ頂点の並び `array` を、番号の並び `order` で読む範囲。
    ///
    /// # 契約
    /// - 後: 先頭から読む範囲 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
    #[must_use]
    pub const fn packed(Array { stride, len }: Array, order: Vec<usize>) -> Self {
        Reach { skip: 0, len, stride, order }
    }
}

/// 頂点を CPU で処理する装置で、頂点の数 `used` が 0 の番号付きの描画か。実機は何も描かない。
///
/// # 契約
/// - 後: D3DRS_SOFTWAREVERTEXPROCESSING が立ち、数が 0 なら真 @test(sake::guests d3d8draw::the_default_host_matches_windows)
#[must_use]
pub fn is_skipped(state: &State, used: u32) -> bool {
    used == 0 && state.word(Key::Render(SOFTWARE_VERTICES), 0) != 0
}

/// 番号のバッファの中の読む番号。
#[derive(Clone, Copy, Debug)]
pub struct Indices {
    /// 最初の番号。
    pub start: u32,
    /// 番号の数。
    pub count: u32,
    /// バッファのバイト数。
    pub length: u32,
}

/// 番号のバッファの読む番号 `indices` の、(始まりのバイト, バイト数)。
///
/// # 契約
/// - 拒む: バッファの外へ出れば [`Refusal::Vertex`]
/// - 後: 番号の全ての範囲 @test(sake::guests d3d8draw::the_default_host_matches_windows) @test(tests::index_ranges_stay_inside_the_buffer)
///
/// # Errors
/// 上の拒む場合。
pub fn index_range(width: Width, Indices { start, count, length }: Indices) -> Result<(u32, u32), Refusal> {
    let range = || {
        let (skip, len) = (start.checked_mul(width.bytes())?, count.checked_mul(width.bytes())?);
        (skip.checked_add(len)? <= length).then_some((skip, len))
    };
    range().ok_or(Refusal::Vertex)
}

impl Plan {
    /// 呼び出し `call` の描き方。
    ///
    /// # 契約
    /// - 拒む: D3DPRIMITIVETYPE の外の種類か、測っていない頂点の形なら、その訳
    /// - 後: 描き方。種類が 0 か数が 0 なら、描くものは無い @test(sake::guests d3d8draw::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 上の拒む場合。
    pub fn new(Call { kind, count, fvf }: Call) -> Result<Option<Self>, Refusal> {
        let shape = Shape::of(kind);
        if kind == 0 || (count == 0 && shape.is_some()) {
            return Ok(None);
        }
        let layout = match fvf {
            Some(fvf) => Some(Layout::of(fvf).ok_or(Refusal::Vertex)?),
            None => None,
        };
        let kind = shape.ok_or(Refusal::Vertex)?;
        Ok(Some(Plan { kind, layout, vertices: kind.vertices(count) }))
    }

    /// 番号 `order` の読む頂点の (初めの番号, 数) と、その中の番号の並び。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ [`Refusal::Vertex`]
    /// - 後: 番号の頂点を全て含む範囲。番号が無ければ `None` @test(tests::the_span_holds_every_indexed_vertex)
    ///
    /// # Errors
    /// 上の拒む場合。
    pub fn span(order: &[u32]) -> Result<Option<Span>, Refusal> {
        let (Some(&least), Some(&most)) = (order.iter().min(), order.iter().max()) else { return Ok(None) };
        let count = most.checked_sub(least).and_then(|more| more.checked_add(1)).ok_or(Refusal::Vertex)?;
        let order = order.iter().map(|index| host_len(index.wrapping_sub(least))).collect();
        Ok(Some(Span { least, count, order }))
    }

    /// 使う頂点の数。
    ///
    /// # 契約
    /// - 後: 形の数の決める頂点の数 @test(sake::guests d3d8draw::the_default_host_matches_windows)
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
    /// # Errors
    /// 上の拒む場合。
    pub fn reach(self, order: &[u32], stride: u32, length: Option<u32>) -> Result<Option<Reach>, Refusal> {
        let (Some(least), Some(most)) = (order.iter().min(), order.iter().max()) else { return Ok(None) };
        let skip = least.checked_mul(stride).ok_or(Refusal::Vertex)?;
        let layout = self.layout.ok_or(Refusal::Vertex)?;
        let len = most.checked_sub(*least).and_then(|count| count.checked_mul(stride)).and_then(|len| len.checked_add(layout.bytes())).ok_or(Refusal::Vertex)?;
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
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(Self, &Scene, &mut Target, &[u8], &Reach) -> Result<bool, Refusal>)]
    pub fn paint(self, scene: &Scene<'_>, target: &mut Target<'_>, vertices: &[u8], reach: &Reach) -> Result<bool, Refusal> {
        if lacks_palette(scene) {
            return Ok(false);
        }
        let layout = self.layout.ok_or(Refusal::Vertex)?;
        let made = pipeline(scene, Some(layout), scene.palette.absent(Absent::Unset, Default::default()))?;
        // 頂点の間が頂点より狭ければ、隣の頂点と重なるバイトを読む。
        let starts = (0..vertices.len()).step_by(host_len(reach.stride.max(1)));
        let vertices: SmallVec<[&[u8]; 8]> = starts.map_while(|start| vertices.get(start..)?.get(..host_len(layout.bytes()))).collect();
        made.draw(target, layout, self.kind, (&vertices, &reach.order)).ok_or(Refusal::Vertex)
    }

    /// 場面 `scene` の描く先 `target` に、頂点シェーダーの出力 `made` を番号の並び `order` の順に描く。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない状態かテクスチャ、無い番号の頂点なら、その訳
    /// - 後: 覆った画素だけ変わって真。据えていないパレットのテクスチャなら何も描かず偽 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(Self, &Scene, &mut Target, &[Shaded], &[usize]) -> Result<bool, Refusal>)]
    pub fn paint_shaded(self, scene: &Scene<'_>, target: &mut Target<'_>, made: &[Shaded], order: &[usize]) -> Result<bool, Refusal> {
        if lacks_palette(scene) {
            return Ok(false);
        }
        let pipeline = pipeline(scene, None, scene.palette.absent(Absent::Unset, Default::default()))?;
        pipeline.draw_shaded(target, self.kind, (made, order)).ok_or(Refusal::Vertex)
    }
}

/// パレットの形式のテクスチャがあるのに、パレットを据えていないか。
///
/// # 契約
/// - 後: その形なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn lacks_palette(scene: &Scene<'_>) -> bool {
    scene.palette.is_none() && scene.textures.iter().flatten().any(|held| Format::of(held.format).is_some_and(Format::is_indexed))
}

/// 段ごとに一つずつの並び。段の数 ([`STAGE_COUNT`] の 8) までしか無いので、ヒープに置かない。
pub(super) type Bound<T> = SmallVec<[T; 8]>;

/// 状態 `state` の使う段ごとの、据えたテクスチャのオブジェクト (0 は無い)。
///
/// # 契約
/// - 後: 段の順のオブジェクト @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[must_use]
pub fn bound(state: &State) -> Bound<u32> {
    // 画素シェーダーは段の演算を読まず、どの段のテクスチャも標本できる。
    let used = if state.word(Key::PixelShader, 0) == 0 { stages_on(state) } else { STAGE_COUNT };
    (0..used).map(|stage| state.word(Key::Texture(stage), 0)).collect()
}

#[cfg(test)]
mod tests;
