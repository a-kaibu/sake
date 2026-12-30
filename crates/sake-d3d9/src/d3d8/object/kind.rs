//! オブジェクトの種類が、core の表と方法に教えること。

use sake_d3d9_core::d3d8::chain::{Chain, Chained};
use sake::guest::Va;
use sake_d3d9_core::common::{Dirty, Guid};
use sake_d3d9_core::d3d8::lock::{Latch, Latching};
use sake_d3d9_core::d3d8::surfaces::Handing;
use sake_d3d9_core::d3d8::drawing::{Drawn, Sight};
use sake_d3d9_core::common::lives::{Refused, Remains};
use sake_d3d9_core::common::table::{Counting, Table};
use sake_d3d9_core::d3d8::bound::{Bindable, Binding};
use sake_d3d9_core::d3d8::buffer::{Buffer, Buffered, INDEX_BUFFER, VERTEX_BUFFER};
use sake_d3d9_core::d3d8::query::{Pictured, Shaped, Textured};
use sake_d3d9_core::d3d8::image::{Area, Shape};
use sake_d3d9_core::d3d8::device::Extent;
use sake_d3d9_core::d3d8::fixed::{Deviced, Parts};
use sake_d3d9_core::d3d8::resource::{Container, Described, Resource};

use sake_d3d9_core::d3d8::equipment::{Device, Framed};
use sake_d3d9_core::d3d8::image::POOL_DEFAULT;
use super::Kind;
use crate::d3d8::image::{Image, Place};


impl Counting<Vec<u8>> for Kind {
    fn part_of(&self) -> Option<u32> {
        match self {
            Kind::Level(level) | Kind::Volume(level) => Some(level.texture),
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Texture(_) | Kind::Vertices(_) | Kind::Indices(_) => None,
        }
    }

    fn remains(self, this: u32, table: &mut Table<Kind>) -> Result<Remains<Va>, Refused> {
        let mut remains = Remains { pinned: Vec::new(), parts: Vec::new(), memory: None, referenced: Vec::new() };
        match self {
            Kind::Factory | Kind::Level(_) | Kind::Volume(_) => {}
            // 装置が消えると、装置を持ち主とする物が全て消える。
            Kind::Device(_) => remains.parts = table.iter().filter_map(|(addr, child)| (child.owner == Some(this)).then_some(*addr)).collect(),
            Kind::Chain(chain) => remains.pinned = chain.surfaces().collect(),
            Kind::Surface(image) => {
                if let Place::Guest(base) = image.place {
                    remains.memory = Some(base);
                }
            }
            Kind::Texture(texture) => {
                remains.parts = texture.handed.into_values().collect();
                remains.memory = texture.memory;
            }
            Kind::Vertices(buffer) | Kind::Indices(buffer) => remains.memory = Some(buffer.base),
        }
        Ok(remains)
    }
}

impl Described for Kind {
    fn identities(&self) -> &'static [Guid] {
        self.face().identities()
    }

    fn resource(&self) -> Option<Resource> {
        match self {
            Kind::Texture(texture) => Some(Resource { kind: texture.layout.resource(), pool: texture.first().map(|image| image.pool) }),
            Kind::Vertices(buffer) => Some(Resource { kind: VERTEX_BUFFER, pool: Some(buffer.pool) }),
            Kind::Indices(buffer) => Some(Resource { kind: INDEX_BUFFER, pool: Some(buffer.pool) }),
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Level(_) | Kind::Volume(_) => None,
        }
    }

    fn container(&self) -> Container {
        match self {
            Kind::Level(level) | Kind::Volume(level) => Container::Level(level.texture),
            Kind::Surface(_) => Container::Surface,
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Texture(_) | Kind::Vertices(_) | Kind::Indices(_) => Container::Other,
        }
    }

    fn is_factory(&self) -> bool {
        matches!(self, Kind::Factory)
    }
}

/// 表の面 `at` の中身。段の面ならテクスチャの段の中身。
fn image(objects: &Table<Kind>, at: u32) -> Option<&Image> {
    match &objects.get(&at)?.kind {
        Kind::Surface(image) => Some(image),
        Kind::Level(level) | Kind::Volume(level) => match &objects.get(&level.texture)?.kind {
            Kind::Texture(texture) => texture.images.get(level.index),
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Level(_) | Kind::Volume(_) | Kind::Vertices(_) | Kind::Indices(_) => None,
        },
        Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Texture(_) | Kind::Vertices(_) | Kind::Indices(_) => None,
    }
}

impl Chained for Kind {
    fn device_chain(&self) -> Option<(&Chain, bool)> {
        let Kind::Device(device) = self else { return None };
        Some((&device.chain, device.lost))
    }

    fn swap_chain(&self) -> Option<&Chain> {
        let Kind::Chain(chain) = self else { return None };
        Some(chain)
    }
}

impl Deviced for Kind {
    fn device(&mut self) -> Option<Parts<'_>> {
        let Kind::Device(device) = self else { return None };
        Some(Parts { state: &mut device.state, clip_status: &mut device.clip_status, palettes: &mut device.palettes, vertex_shaders: &mut device.vertex_shaders, pixel_shaders: &mut device.pixel_shaders, gamma: &mut device.gamma, target: &mut device.target, depth: &mut device.depth, factory: device.factory, creation: device.creation, drawing: &mut device.drawing, blocks: &mut device.blocks, lost: device.lost, cursor: &mut device.cursor })
    }

    fn extent(objects: &Table<Kind>, at: u32) -> Option<Extent> {
        let shape = image(objects, at)?.shape;
        Some(Extent { width: shape.width, height: shape.height })
    }
}

impl Buffered for Kind {
    fn buffer(&self) -> Option<&Buffer> {
        match self {
            Kind::Vertices(buffer) | Kind::Indices(buffer) => Some(buffer),
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Level(_) | Kind::Volume(_) | Kind::Texture(_) => None,
        }
    }
}

impl Shaped for Kind {
    fn textured(&mut self) -> Option<Textured<'_>> {
        let Kind::Texture(texture) = self else { return None };
        Some(Textured { layout: texture.layout, levels: texture.levels, lod: &mut texture.lod })
    }

    fn level_shape(&self, index: usize) -> Option<Shape> {
        let Kind::Texture(texture) = self else { return None };
        Some(texture.images.get(index)?.shape)
    }

    fn pictured(&self) -> Pictured {
        match self {
            Kind::Surface(image) => Pictured::Surface(image.shape),
            Kind::Level(level) | Kind::Volume(level) => Pictured::Level { texture: level.texture, index: level.index },
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Texture(_) | Kind::Vertices(_) | Kind::Indices(_) => Pictured::Other,
        }
    }
}

impl Bindable for Kind {
    fn binding(&self) -> Binding {
        match self {
            Kind::Texture(_) => Binding::Texture,
            Kind::Vertices(_) => Binding::Vertices,
            Kind::Indices(_) => Binding::Indices,
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Level(_) | Kind::Volume(_) => Binding::Other,
        }
    }
}

impl Kind {
    /// `level` が `None` なら自分の中身を持つ面、他はテクスチャの `level` 番目の段。
    fn image_at(&mut self, level: Option<usize>) -> Option<&mut Image> {
        match (self, level) {
            (Kind::Surface(image), None) => Some(image),
            (Kind::Texture(texture), Some(index)) => texture.images.get_mut(index),
            (Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Texture(_) | Kind::Level(_) | Kind::Volume(_) | Kind::Vertices(_) | Kind::Indices(_), _) => None,
        }
    }
}

impl Drawn for Kind {
    fn sight(&self) -> Option<Sight<'_>> {
        let Kind::Device(device) = self else { return None };
        Some(Sight { state: &device.state, palettes: &device.palettes, vertex_shaders: &device.vertex_shaders, pixel_shaders: &device.pixel_shaders, target: device.target, depth: device.depth })
    }

    fn texels(&self, level: usize) -> Option<&[u8]> {
        let Kind::Texture(texture) = self else { return None };
        let Image { place, seen, .. } = texture.images.get(level)?;
        match (place, seen) {
            (Place::Host(pixels), _) | (Place::Guest(_), Some(pixels)) => Some(pixels),
            (Place::Guest(_), None) | (Place::Depth(_), _) => None,
        }
    }
}

impl Latching for Kind {
    fn latch(&mut self, level: Option<usize>) -> Option<Latch<'_>> {
        let image = self.image_at(level)?;
        let base = image.base();
        let host = match &mut image.place {
            Place::Host(pixels) => Some(pixels),
            Place::Guest(_) | Place::Depth(_) => None,
        };
        Some(Latch { shape: image.shape, base, locked: &mut image.locked, seen: &mut image.seen, host })
    }

    fn buried(&mut self, level: Option<usize>) -> Option<&mut Vec<u32>> {
        let image = self.image_at(level)?;
        match &mut image.place {
            Place::Depth(pixels) => Some(pixels),
            Place::Guest(_) | Place::Host(_) => None,
        }
    }

    fn marks(&mut self) -> Option<&mut Vec<Dirty<Area>>> {
        match self {
            Kind::Texture(texture) => Some(&mut texture.dirty),
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Level(_) | Kind::Volume(_) | Kind::Vertices(_) | Kind::Indices(_) => None,
        }
    }
}

impl Handing for Kind {
    fn handed(&self, index: usize) -> Option<u32> {
        match self {
            Kind::Texture(texture) => texture.handed.get(&index).copied(),
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Level(_) | Kind::Volume(_) | Kind::Vertices(_) | Kind::Indices(_) => None,
        }
    }

    fn device_backs(&self) -> Option<&[u32]> {
        match self {
            Kind::Device(device) => Some(&device.chain.backs),
            Kind::Factory | Kind::Chain(_) | Kind::Surface(_) | Kind::Texture(_) | Kind::Level(_) | Kind::Volume(_) | Kind::Vertices(_) | Kind::Indices(_) => None,
        }
    }

    fn chain_backs(&self) -> Option<&[u32]> {
        match self {
            Kind::Chain(chain) => Some(&chain.backs),
            Kind::Factory | Kind::Device(_) | Kind::Surface(_) | Kind::Texture(_) | Kind::Level(_) | Kind::Volume(_) | Kind::Vertices(_) | Kind::Indices(_) => None,
        }
    }
}

impl Framed for Kind {
    fn equipment(&self) -> Option<&Device> {
        let Kind::Device(device) = self else { return None };
        Some(device)
    }

    fn equipment_mut(&mut self) -> Option<&mut Device> {
        let Kind::Device(device) = self else { return None };
        Some(device)
    }

    fn volatile(&self) -> bool {
        match self {
            Kind::Chain(_) => true,
            Kind::Surface(image) => image.shape.pool == POOL_DEFAULT,
            Kind::Texture(texture) => texture.first().is_some_and(|shape| shape.pool == POOL_DEFAULT),
            Kind::Vertices(buffer) | Kind::Indices(buffer) => buffer.pool == POOL_DEFAULT,
            Kind::Factory | Kind::Device(_) | Kind::Level(_) | Kind::Volume(_) => false,
        }
    }
}
