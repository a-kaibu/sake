//! 装置の状態と、裏の面の並びと深度の面を据えること・外すこと。
//!
//! 実機 (guest/d3d8init.golden): 成功した Reset は裏の面と深度の面を作り直し、据えた物と状態を全て初めの値に戻し、描いている間を終える。

#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;
use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::guest::Va;

use super::block::Block;
use super::bound::release_values;
use super::cases::D3d8Case;
use super::chain::{Chain, Chained};
use super::create::Storage;
use super::cursor::CursorHandle;
use super::device::SOFTWARE;
use super::fixed::Deviced;
use super::resource::Described;
use super::image::{D16_LOCKABLE, POOL_DEFAULT, Shape, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET};
use super::present::FLIP;
use super::resource::stopped;
use super::settle::Frame;
use super::shader::VertexShader;
use super::state::{Setup, State, Stripped, Values};
use crate::common::lives::{Cleanup, pin, unpin};
use crate::common::table::{Counting, Table};

/// GetClipStatus の初めの値。
const CLIP_STATUS: [u32; 2] = [0, 0xFFFF_FFFF];

/// 装置の状態。
#[derive(Debug, Default, Save)]
pub struct Device {
    /// 作った IDirect3D8。
    pub factory: u32,
    /// D3DDEVICE_CREATION_PARAMETERS (アダプター・種類・窓・振る舞い)。
    pub creation: [u32; 4],
    /// 裏の面の並び。
    pub chain: Chain,
    /// 自動の深度の面。
    pub auto_depth: Option<u32>,
    /// 描く先。
    pub target: u32,
    /// 据えている深度の面。
    pub depth: Option<u32>,
    /// 番号のある状態。
    pub state: State,
    /// 状態の塊。
    pub blocks: BTreeMap<u32, Block>,
    /// 頂点シェーダー。
    pub vertex_shaders: BTreeMap<u32, VertexShader>,
    /// 画素シェーダーのコード。
    pub pixel_shaders: BTreeMap<u32, Vec<u32>>,
    /// パレット。
    pub palettes: BTreeMap<u32, Vec<u32>>,
    /// D3DCLIPSTATUS8。
    pub clip_status: [u32; 2],
    /// 据えた D3DGAMMARAMP。
    pub gamma: Option<Vec<u8>>,
    /// 描いている間か (BeginScene から EndScene まで)。
    pub drawing: bool,
    /// Reset に失敗して、まだ成功していないか。
    pub lost: bool,
    /// 装置のマウスの印。
    pub cursor: Option<CursorHandle>,
}

impl Device {
    /// 工場 `factory` が `creation` の頼みで作る、まだ面の無い装置。
    ///
    /// # 契約
    /// - 後: 工場と作成の語の他は初めの値 @test(tests::a_new_device_has_only_its_origin) @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[must_use]
    pub fn of(factory: u32, creation: [u32; 4]) -> Device {
        Device { factory, creation, ..Device::default() }
    }
}

/// 装置を作る・作り直すことが、オブジェクトの種類に尋ねること。
pub trait Framed: Chained + Deviced + Counting<Vec<u8>> + Described {
    /// IDirect3DDevice8 なら、その状態。
    fn equipment(&self) -> Option<&Device>;

    /// IDirect3DDevice8 なら、その状態を変えるもの。
    fn equipment_mut(&mut self) -> Option<&mut Device>;

    /// D3DPOOL_DEFAULT の資源か、スワップチェーンか。
    fn volatile(&self) -> bool;
}

/// 頼み `frame` の並びと深度の面の、作る面の形と置き場。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 裏の面、FLIP の表の面、自動の深度の面の順。
    pub surfaces: Vec<(Shape, Storage)>,
    /// 裏の面の大きさ。
    pub size: Size<u32>,
    /// 裏の面の数。
    pub backs: u32,
    /// 表の面があるか。
    pub front: bool,
    /// 深度の面があるか。
    pub depth: bool,
}

/// クライアント領域が `client` の窓へ出す、頼み `frame` の面。
///
/// # 契約
/// - 拒む: 幅か高さが 0 になれば `None`
/// - 後: 大きさ 0 の頼みはクライアント領域の大きさ。裏の面は Lock できる頼みで標本が無ければゲストのメモリ、他はホスト @test(tests::a_layout_holds_the_surfaces_that_were_asked_for) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[must_use]
pub fn layout(frame: Frame, client: Size<u32>) -> Option<Layout> {
    let or = |given: u32, other: u32| if given == 0 { other } else { given };
    let size = Size { width: or(frame.width, client.width), height: or(frame.height, client.height) };
    if size.width == 0 || size.height == 0 {
        return None;
    }
    let shape = Shape { format: frame.format, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, samples: frame.samples, width: size.width, height: size.height, depth: 1 };
    let back = if frame.lockable && frame.samples == 0 { Storage::Guest } else { Storage::Hosted };
    let front = frame.swap == FLIP;
    let mut surfaces: Vec<(Shape, Storage)> = (0..frame.count).map(|_| (shape, back)).collect();
    if front {
        surfaces.push((shape, Storage::Hosted));
    }
    if let Some(format) = frame.depth {
        let storage = if format == D16_LOCKABLE { Storage::Guest } else { Storage::Depth };
        surfaces.push((Shape { format, usage: USAGE_DEPTHSTENCIL, ..shape }, storage));
    }
    Some(Layout { surfaces, size, backs: frame.count, front, depth: frame.depth.is_some() })
}

/// 作った面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surfaces {
    /// 裏の面の並び。
    pub chain: Chain,
    /// 自動の深度の面。
    pub depth: Option<u32>,
}

impl Layout {
    /// 作った面の番地 `made` ([`Layout::surfaces`] の順) を、頼み `frame` の窓と出し方の並びにする。
    ///
    /// # 契約
    /// - 拒む: 番地の数が面の数と違えば `None`
    /// - 後: 裏の面、表の面、深度の面に分けた並び @test(tests::a_layout_holds_the_surfaces_that_were_asked_for)
    #[must_use]
    pub fn assemble(&self, made: &[u32], frame: Frame) -> Option<Surfaces> {
        if made.len() != self.surfaces.len() {
            return None;
        }
        let mut rest = made.iter().copied();
        let backs: Vec<u32> = (0..self.backs).map_while(|_| rest.next()).collect();
        let front = if self.front { rest.next()? } else { 0 };
        let depth = if self.depth { Some(rest.next()?) } else { None };
        Some(Surfaces { chain: Chain { backs, window: frame.window, swap: frame.swap, front }, depth })
    }
}

fn missing() -> sake_winapi::step::Halt {
    sake_winapi::step::Halt::Refused(D3d8Case::NotDirect3dObject.into())
}

/// 装置 `this` の状態。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 状態 @test(tests::stripping_returns_the_pins)
///
/// # Errors
/// 上の拒む場合。
pub fn equipment<K: Framed>(objects: &mut Table<K>, this: u32) -> Result<&mut Device, sake_winapi::step::Halt> {
    objects.get_mut(&this).and_then(|object| object.kind.equipment_mut()).ok_or_else(missing)
}

/// 装置 `this` の面の並び `surfaces` を描く先に据え、状態を `kept` の他は初めの値にする。
///
/// # 契約
/// - 前: 装置の面は無く、値の持つ物の留めは外してある @caller
/// - 拒む: 装置でないか、裏の面が無いか、留められなければ止まる
/// - 後: 初めの裏の面が描く先、自動の深度の面が深度の面で、ビューポートは全体。D3DRS_ZENABLE は深度の面のあるとき、D3DRS_SOFTWAREVERTEXPROCESSING はソフトウェアの処理のとき 1 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8state::the_default_host_matches_windows) @test(tests::stripping_returns_the_pins)
/// - 失敗: 変えうる objects — 留めの途中で止まる
///
/// # Errors
/// 上の拒む場合。
pub fn furnish<K: Framed>(objects: &mut Table<K>, this: u32, surfaces: Surfaces, size: Size<u32>, kept: Values) -> Result<(), sake_winapi::step::Halt> {
    let Surfaces { chain, depth } = surfaces;
    let target = *chain.backs.first().ok_or_else(missing)?;
    for surface in std::iter::once(target).chain(depth) {
        pin(objects, surface).map_err(stopped)?;
    }
    let device = equipment(objects, this)?;
    let software = device.creation[3] & SOFTWARE != 0;
    device.state = State::new(kept, Setup { width: size.width, height: size.height, depth: depth.is_some(), software });
    (device.chain, device.auto_depth, device.target, device.depth) = (chain, depth, target, depth);
    (device.clip_status, device.drawing, device.lost) = (CLIP_STATUS, false, false);
    Ok(())
}

/// 装置 `this` の据えた物・裏の面・深度の面の留めを外す。残す値と返すもの。
///
/// # 契約
/// - 拒む: 装置でないか、留めが無ければ止まる
/// - 後: 装置は面も塊も持たず、状態は空 @test(tests::stripping_returns_the_pins) @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 変えうる objects — 途中まで外して止まる
///
/// # Errors
/// 上の拒む場合。
pub fn strip<K: Framed>(objects: &mut Table<K>, this: u32) -> Result<(Values, Cleanup<Va>), sake_winapi::step::Halt> {
    let device = equipment(objects, this)?;
    let blocks = std::mem::take(&mut device.blocks);
    let state = std::mem::take(&mut device.state);
    let chain = std::mem::take(&mut device.chain);
    let (target, depth, auto_depth) = (std::mem::take(&mut device.target), device.depth.take(), device.auto_depth.take());
    let Stripped { kept, dropped } = state.strip();
    let mut freed = release_values(objects, dropped)?;
    for block in blocks.into_values() {
        freed.append(release_values(objects, block.values)?);
    }
    for surface in chain.surfaces().chain([target]).chain(depth).chain(auto_depth) {
        freed.append(unpin(objects, surface).map_err(stopped)?);
    }
    Ok((kept, freed))
}
