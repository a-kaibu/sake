//! 作る面の並びと、一つずつ作る続き。
//!
//! 実機: 根の面は一番下の旗の面の一番大きい段で、キューブマップのほかの面を旗の上から順に、その後に次の段を付ける。ほかの面も自らの次の段を付ける
//! (guest/ddmips.golden)。根でない面は、作った DirectDraw の参照を持たない。DirectDrawCreateEx の DirectDraw のテクスチャは、IDirect3D7 の参照も一つ持つ。

use sake_raster::geom::Size;
use sake_raster::surface::plane::Plane;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Halt, Step};

use super::{Build, Built, Making, Order, finished, ring};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::create::face::Face;
use crate::create::NewFace;
use crate::creation::{DDSCAPS2_MIPMAPSUBLEVEL, DDSCAPS_TEXTURE, Level, Link, Member, faces_below, first_face};
use crate::device7::broken;
use crate::faces::{Direct3dVersion, Maker, SurfaceVersion};
use crate::objects::{Kind, Table};
use crate::planes::{Backing, Chain, Owner};
use crate::planning::{Body, Group, Pixels};
use crate::surface::Surface;
use crate::wire::Caps2;

/// 作る面の一つ。番号は作る順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Item {
    /// 一つの面。
    Single,
    /// 連鎖の `position` 番目 (0 が先頭)。
    Chain(u32),
    /// キューブマップの面 `face` の段 `level`。`below` は次の段。
    Part { face: u32, level: u32, below: Option<usize> },
    /// ミップマップとキューブマップの組の根。`parts` は付ける面。
    Whole { parts: Vec<usize> },
}

impl Item {
    /// 作った DirectDraw の参照を持つ面か。
    const fn is_root(&self) -> bool {
        match self {
            Self::Single | Self::Chain(_) | Self::Whole { .. } => true,
            Self::Part { .. } => false,
        }
    }
}

/// キューブマップの面 `face` の、一番大きい段より下の段を `items` へ小さいほうから足し、二つ目の段の番号を返す。
fn sublevels(items: &mut Vec<Item>, face: u32, levels: u32) -> Option<usize> {
    let mut below = None;
    for level in (1..levels).rev() {
        items.push(Item::Part { face, level, below });
        below = items.len().checked_sub(1);
    }
    below
}

/// 作る面を作る順に並べる。
fn items(group: Group, mipmapped: bool) -> Result<Vec<Item>, Halt> {
    Ok(match group {
        Group::Chain(_) if mipmapped => return Err(Halt::Refused(DdrawCase::FlipChainWithMipmaps.into())),
        Group::Chain(backs) => (0..=backs).map(Item::Chain).collect(),
        Group::One => vec![Item::Single],
        Group::Parts { levels, faces } => {
            let first = first_face(faces);
            let mut items = Vec::new();
            let mut attached = Vec::new();
            for face in faces_below(faces) {
                if face != first {
                    let below = sublevels(&mut items, face, levels);
                    items.push(Item::Part { face, level: 0, below });
                    attached.extend(items.len().checked_sub(1));
                }
            }
            attached.extend(sublevels(&mut items, first, levels));
            items.push(Item::Whole { parts: attached });
            items
        }
    })
}

/// 面が持つ IDirect3D7 の参照。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holding {
    /// 持たない。
    Nothing,
    /// 持つが、まだ作っていない。
    Missing,
    /// この番地のものを持つ。
    Face(u32),
}

/// 面を一つずつ作る続き。
#[derive(Clone, Debug, Save)]
pub struct Recipe {
    order: Order,
    plane: Plane,
    items: Vec<Item>,
    made: Vec<u32>,
    backing: Option<Backing>,
    direct3d: bool,
}

impl Recipe {
    pub(super) fn new(order: Order, plane: Plane) -> Result<Self, Halt> {
        let items = items(order.plan.group, order.plan.mipmaps.is_some())?;
        Ok(Self { order, plane, items, made: Vec::new(), backing: None, direct3d: false })
    }

    /// 次に作る面。
    fn next(&self) -> Option<&Item> {
        self.items.get(self.made.len())
    }

    /// 面 `item` の画素の並び。
    fn shape(&self, item: &Item) -> Result<Plane, Halt> {
        let Item::Part { face: _, level, below: _ } = *item else { return Ok(self.plane) };
        let Body::Pixels(Pixels { width, height, format, align }) = self.order.plan.body else { return Err(broken("大きさの無い面のミップマップ")) };
        let shrink = |side: u32| side.unbounded_shr(level).max(1);
        Plane::aligned(Size { width: shrink(width), height: shrink(height) }, format, align).ok_or(broken("ミップマップの段の大きさ"))
    }

    /// 画素のメモリを持たない面か: 排他でないレベルの主面は、クリッパのウィンドウへ描く。
    fn windowed(&self, state: &Surfaces<'_>, item: &Item) -> Result<bool, Halt> {
        Ok(*item == Item::Single && self.order.plan.body == Body::Screen && !state.table.directdraw(self.order.this)?.exclusive)
    }

    /// 面 `item` の、連鎖と組のつなぎを除いた姿。
    fn draft(&self, item: &Item, owner: Owner, version: SurfaceVersion) -> Result<Surface, Halt> {
        let plan = &self.order.plan;
        let mut surface = Surface::new(owner, plan.traits(), self.shape(item)?, self.backing, version);
        match *item {
            Item::Single | Item::Whole { .. } => {}
            Item::Chain(position) => {
                let Group::Chain(backs) = plan.group else { return Err(broken("連鎖でない組の連鎖の面")) };
                surface.chain = if position == 0 { Chain::Front { next: 0, backs } } else { Chain::Back { next: 0 } };
                surface.caps.caps = Link { caps: surface.caps.caps, position }.link_caps();
            }
            Item::Part { face, level, below: _ } => {
                let Group::Parts { levels, faces: _ } = plan.group else { return Err(broken("組でない面の段")) };
                let sublevel = if level > 0 { DDSCAPS2_MIPMAPSUBLEVEL } else { 0 };
                let caps2 = Member { caps2: plan.caps.caps2, face }.face_caps2();
                surface.caps = Caps2 { caps2: caps2 | sublevel, ..plan.caps };
                surface.mipmaps = plan.mipmaps.and(Level { levels, level }.left());
                surface.key = None;
            }
        }
        Ok(surface)
    }

    /// 面 `item` が IDirect3D7 の参照を持つか (DirectDrawCreateEx の本体の根のテクスチャ) と、その IDirect3D7 がもうあるか。
    fn holding(&self, state: &Surfaces<'_>, item: &Item, version: SurfaceVersion) -> Result<Holding, Halt> {
        let texture = item.is_root() && self.draft(item, Owner::borrowed(self.order.this), version)?.is(DDSCAPS_TEXTURE);
        if !texture || state.table.directdraw(self.order.this)?.maker != Maker::Ex {
            return Ok(Holding::Nothing);
        }
        Ok(match state.table.known_face(self.d3d_face())? {
            Some(face) => Holding::Face(face),
            None => Holding::Missing,
        })
    }

    const fn d3d_face(&self) -> Face {
        Face::Direct3d { draw: self.order.this, version: Direct3dVersion::Seventh }
    }

    /// 次の頼みを出す。全て作れば、つないで番地を書く。
    pub(super) fn advance(self, mut state: Surfaces<'_>) -> Result<Step<Build, Making>, Halt> {
        let Some(item) = self.next() else { return self.finish(&mut state) };
        let version = state.table.draw_version(self.order.this)?.surface();
        let ask = if self.backing.is_none() && !self.windowed(&state, item)? {
            Build::Pages(self.shape(item)?.bytes())
        } else if self.holding(&state, item, version)? == Holding::Missing {
            Build::Object(NewFace::Of(self.d3d_face()))
        } else {
            Build::Object(NewFace::Surface(version))
        };
        Ok(Step::Ask(ask, Making::Surfaces(self)))
    }

    /// 頼みの答えを受けて続ける。
    pub(super) fn told(mut self, state: Surfaces<'_>, built: Built) -> Result<Step<Build, Making>, Halt> {
        let item = self.next().ok_or(broken("作る面が残っていない"))?.clone();
        match built {
            Built::Pages(backing) => self.backing = Some(backing),
            Built::Object(at) => {
                let version = state.table.draw_version(self.order.this)?.surface();
                let holding = self.holding(&state, &item, version)?;
                if holding == Holding::Missing {
                    state.table.add_face(self.d3d_face(), at)?;
                    self.direct3d = true;
                } else {
                    self.insert(state.table, &item, (version, at, holding))?;
                }
            }
            Built::Screen(_) | Built::Freed => return Err(broken("頼んでいない答え")),
        }
        self.advance(state)
    }

    /// 区画 `at` に面 `item` を入れる。
    fn insert(&mut self, table: &mut Table, item: &Item, (version, at, holding): (SurfaceVersion, u32, Holding)) -> Result<(), Halt> {
        let owner = if item.is_root() { table.owned_by(ComObject(self.order.this))? } else { Owner::borrowed(self.order.this) };
        let mut surface = self.draft(item, owner, version)?;
        match holding {
            Holding::Face(face) => {
                table.retain(ComObject(face), 1)?;
                surface.d3d7 = Some(face);
            }
            Holding::Missing => return Err(broken("テクスチャの IDirect3D7 が無い")),
            Holding::Nothing => {}
        }
        let address = |index: &usize| self.made.get(*index).copied().ok_or(broken("まだ作っていない段"));
        match item {
            Item::Part { face: _, level: _, below } => surface.chain = Chain::Part { parts: below.iter().map(address).collect::<Result<_, _>>()? },
            Item::Whole { parts } => surface.chain = Chain::Whole { parts: parts.iter().map(address).collect::<Result<_, _>>()? },
            Item::Single | Item::Chain(_) => {}
        }
        table.insert(at, Kind::Surface(Box::new(surface)));
        self.made.push(at);
        self.backing = None;
        Ok(())
    }

    /// 連鎖をつなぎ、組の番号を付け直し、主面なら本体に覚えて、根の面の番地を書く。
    fn finish(self, state: &mut Surfaces<'_>) -> Result<Step<Build, Making>, Halt> {
        let root = match self.order.plan.group {
            Group::Chain(_) => *self.made.first().ok_or(broken("連鎖の先頭"))?,
            Group::One | Group::Parts { .. } => *self.made.last().ok_or(broken("根の面"))?,
        };
        match self.order.plan.group {
            Group::Chain(_) => state.table.link_ring(&self.made)?,
            Group::Parts { .. } => state.table.renumber(root)?,
            Group::One => {}
        }
        if self.order.plan.body == Body::Screen {
            let held = ring(state, self.order.plan.group, root)?;
            state.table.directdraw_mut(self.order.this)?.primary = Some(root);
            state.table.hold(self.order.this, (root, &held))?;
        }
        state.put_words(self.order.out, &[root])?;
        Ok(Step::Done(finished(self.direct3d)))
    }
}

/// 組 `group` で作る面の数。
#[cfg(test)]
pub(super) fn items_count(group: Group) -> Result<usize, Halt> {
    Ok(items(group, false)?.len())
}
