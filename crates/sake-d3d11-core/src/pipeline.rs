//! 文脈の口に結び付けた物と、結び付けるときに空にする口。
//!
//! 同じ番を書く口と読む口の両方には結び付けない。書く口に入れると、重なる番を見る読む口が空になり、書く口の見る番は読む口に入らない。
//! 実機は資源ごとに書く口の数を数え、0 の資源の書く口は調べない。断った計算の段の呼び出しは数を戻さないので、その後は重なりが残る
//! ([`Pipeline::lost`])。
//! 物は番号 `I` で持ち、番号の見え方は呼ぶ側の閉包が答える。

use super::resource::Subresource;
use sake_num::{Absent, OrAbsent as _};
use super::dxbc::Stage;
use super::resource::{Resource, Shape};
use super::view::View;
use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};
mod slots;

/// 描く先の口の数 (D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT)。
pub const TARGETS: u32 = 8;

/// シェーダの段ごとの資源の口の数 (D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT)。
pub const RESOURCES: u32 = 128;

/// 順番の無い見え方の口の数 (D3D11_1_UAV_SLOT_COUNT)。
pub const VIEWS: u32 = 64;

/// 1.0。
const ONE: u32 = 0x3F80_0000;
/// 流し出す先の口の数 (D3D11_SO_BUFFER_SLOT_COUNT)。
pub const STREAMS: u32 = 4;
/// シェーダに見せられる定数の数の上限 (D3D11_REQ_CONSTANT_BUFFER_ELEMENT_COUNT)。
pub const WHOLE: u32 = 4096;

/// 最初の定数 `first` から `count` 個を見せられるか。
///
/// # 契約
/// - 後: どちらも 16 の倍数で、数が 4096 以下なら真 @test(sake::guests d3d11slots::the_default_host_matches_windows) @kani(d3d11_constant_ranges)
#[must_use]
pub const fn fits(range: [u32; 2]) -> bool {
    let [first, count] = range;
    first.is_multiple_of(16) && count.is_multiple_of(16) && count <= WHOLE
}

/// 口。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Slot {
    /// 描く先。
    #[save(1)]
    Target(#[save(1)] u32),
    /// 深さとステンシル。
    #[save(2)]
    Depth,
    /// 混ぜ方。
    #[save(3)]
    Blend,
    /// 深さとステンシルの試し方。
    #[save(4)]
    DepthState,
    /// シェーダの資源。
    #[save(5)]
    Resource(#[save(1)] Stage, #[save(2)] u32),
    /// シェーダ。
    #[save(6)]
    Shader(#[save(1)] Stage),
    /// 頂点の並び。
    #[save(7)]
    Layout,
    /// 定数のバッファ。
    #[save(8)]
    Constants(#[save(1)] Stage, #[save(2)] u32),
    /// 標本の取り方。
    #[save(9)]
    Sampler(#[save(1)] Stage, #[save(2)] u32),
    /// 頂点のバッファ。
    #[save(10)]
    Vertex(#[save(1)] u32),
    /// 番号のバッファ。
    #[save(11)]
    Index,
    /// 塗り方。
    #[save(12)]
    Raster,
    /// 流し出す先のバッファ。
    #[save(13)]
    Stream(#[save(1)] u32),
    /// 描くかを決める条件。
    #[save(14)]
    Condition,
    /// 計算の段の、順番の無い見え方。
    #[save(15)]
    ComputeView(#[save(1)] u32),
    /// 描く先と並べる、順番の無い見え方。
    #[save(16)]
    OutputView(#[save(1)] u32),
}

/// 口と、入れる物 (`None` は空)。
pub type Change<I> = (Slot, Option<I>);

/// 見え方の番号と、その見え方。
pub type Seen<I> = (I, View<I>);

/// 口の物を替えたときの、内の参照の動き。
#[must_use = "数えないと、使っている物が消えるか、使わない物が残る"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exchange<I> {
    /// 新しく持つ物。
    pub held: Option<I>,
    /// 手放す物。持つ物の後で手放す。
    pub released: Option<I>,
}

/// 渡された描く先と深さ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Targets<I> {
    /// 0 番からの描く先。
    pub slots: Vec<Option<Seen<I>>>,
    /// 深さ。
    pub depth: Option<Seen<I>>,
    /// 描く先の数。
    pub count: u32,
}

/// 書く口に見え方が無い (内部の不変条件の違反)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unseen;

/// 書く口の並びを結び付けた答え。
#[must_use = "口を替えるか、断ったことを数えないと、後の重なりの調べ方が実機と違う"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placed<I> {
    /// この順に口を替える。
    Changes(Vec<Change<I>>),
    /// 渡した中に同じ番を見る二つがあり、口は替えない。資源の数え落としを [`Pipeline::lose`] へ渡す。
    Refused(Vec<I>),
}

/// 描く先と深さの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// 一緒に結び付けられる。
    Together,
    /// 次元か寸法、枚か標本の数が違う (実機は何も変えない)。
    Differ,
    /// 書くのを止めた深さがある (測っていない)。
    ReadOnly,
}

/// 描く先と深さの見え方と資源 `parts` が、一緒に結び付けられるか。
///
/// # 契約
/// - 拒む: 見え方の番が資源に無ければ `None`
/// - 後: 次元と寸法と枚と標本の数、書くのを止めた深さの順に調べた最初の理由 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11clash::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows)
#[must_use]
pub fn fit<I: Copy + PartialEq, M>(parts: &[(View<I>, &Resource<M>)]) -> Option<Fit> {
    let mut sizes = Vec::new();
    for (view, resource) in parts {
        let part = resource.at(Subresource { level: view.range.mips.0, slice: 0 })?;
        let ([width, height, _], layers) = (part.level.size, view.range.slices.1);
        // バッファの幅は見える要素の数。
        let (width, layers) = if resource.shape == Shape::Buffer { (layers, 1) } else { (width, layers) };
        sizes.push((resource.shape, width, height, layers, resource.samples));
    }
    Some(if sizes.iter().zip(sizes.iter().skip(1)).any(|(one, other)| one != other) {
        Fit::Differ
    } else if parts.iter().any(|(view, _)| view.read_only()) {
        Fit::ReadOnly
    } else {
        Fit::Together
    })
}

/// 書く口か。
///
/// # 契約
/// - 後: 描く先・深さ・順番の無い見え方の口なら真 @test(sake::guests d3d11views::the_default_host_matches_windows)
const fn written(slot: Slot) -> bool {
    matches!(slot, Slot::Target(_) | Slot::Depth | Slot::ComputeView(_) | Slot::OutputView(_))
}

/// 文脈の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pipeline<I: Ord> {
    /// 口に結び付けた物 (内の参照を一つずつ持つ)。
    #[save(1)]
    bound: BTreeMap<Slot, I>,
    /// 描く範囲 (D3D11_VIEWPORT の語)。
    #[save(2)]
    pub viewports: Vec<[u32; 6]>,
    /// 切り抜き (D3D11_RECT の語)。
    #[save(3)]
    pub scissors: Vec<[u32; 4]>,
    /// 混ぜる係数 (float の語)。
    #[save(4)]
    pub factor: [u32; 4],
    /// 標本の覆い。
    #[save(5)]
    pub mask: u32,
    /// ステンシルの基準。
    #[save(6)]
    pub reference: u32,
    /// 定数のバッファの見せる範囲 (最初の定数と数)。無ければ全体。
    #[save(7)]
    pub ranges: BTreeMap<(Stage, u32), [u32; 2]>,
    /// 頂点のバッファの歩幅とずれ。無ければどちらも 0。
    #[save(8)]
    pub vertices: BTreeMap<u32, [u32; 2]>,
    /// 番号のバッファの形とずれ。
    #[save(9)]
    pub index: [u32; 2],
    /// 頂点のつなぎ方 (D3D11_PRIMITIVE_TOPOLOGY)。
    #[save(10)]
    pub topology: u32,
    /// 条件がこの値なら描かない。
    #[save(11)]
    pub expected: u32,
    /// 始めて終えていない、描いた数を数える問い合わせ。
    #[save(12)]
    pub counting: BTreeSet<I>,
    /// 資源ごとの、書く口の数の数え落とし。実機は断った計算の段の呼び出しで数を減らしたまま戻さず、口を空にしても直さない。
    #[save(13, absent = BTreeMap::new())]
    lost: BTreeMap<I, u32>,
    /// この状態を持つ状態の物 (ID3DDeviceContextState)。まだ一度も入れ替えていなければ無い。
    #[save(14, absent = None)]
    pub state: Option<I>,
}

impl<I: Ord> Default for Pipeline<I> {
    fn default() -> Self {
        Pipeline {
            bound: BTreeMap::new(),
            viewports: Vec::new(),
            scissors: Vec::new(),
            factor: [ONE; 4],
            mask: u32::MAX,
            reference: 0,
            ranges: BTreeMap::new(),
            vertices: BTreeMap::new(),
            index: [0; 2],
            topology: 0,
            expected: 0,
            counting: BTreeSet::new(),
            lost: BTreeMap::new(),
            state: None,
        }
    }
}

#[cfg(test)]
mod tests;
