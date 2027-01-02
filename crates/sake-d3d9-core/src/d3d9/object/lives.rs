//! 物の参照を数えるのに要ることと、消えるときに残すもの。

use sake_winapi::guest::Va;

use super::super::image::Image;
use super::super::state::objects_in;
use super::{Kind, Private, Surface, VolumeLevel};
use crate::common::lives::{Refused, Remains};
use crate::common::table::{Counting, Table};

impl Counting<Private> for Kind {
    fn part_of(&self) -> Option<u32> {
        match self {
            Kind::Surface(Surface::Level { texture, .. }) | Kind::Volume(VolumeLevel { texture, .. }) => Some(*texture),
            Kind::Factory | Kind::Device(_) | Kind::Surface(Surface::Back { .. } | Surface::Own { .. }) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) => None,
        }
    }

    fn remains(self, this: u32, table: &mut Table<Self, Private>) -> Result<Remains<Va>, Refused> {
        let mut remains = Remains { pinned: Vec::new(), parts: Vec::new(), memory: None, referenced: Vec::new() };
        match self {
            Kind::Factory | Kind::Validator(_) | Kind::Surface(Surface::Level { .. }) | Kind::Volume(_) | Kind::Declaration(_) | Kind::Shader(_) => {}
            Kind::Device(device) => remains.pinned = device.pinned(),
            Kind::StateBlock(block) => remains.pinned = objects_in(&block.values),
            Kind::Query(query) => forget_query(table, query.device(), this)?,
            Kind::SwapChain(chain) => {
                remains.pinned = chain.backs.all();
                for back in &remains.pinned {
                    leave_chain(table, *back)?;
                }
            }
            Kind::Surface(Surface::Back { image, .. } | Surface::Own { image, .. }) => remains.memory = returned(image.region(), Image::drawn_on(&image))?,
            Kind::Texture(texture) => {
                remains.memory = returned(texture.memory, texture.drawn_on())?;
                remains.parts = texture.surfaces();
            }
            Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => remains.memory = Some(buffer.base),
        }
        Ok(remains)
    }
}

/// 消える面の中身の領域 `memory`。DC を貸したまま (`lent`) なら消せない。
const fn returned(memory: Option<Va>, lent: bool) -> Result<Option<Va>, Refused> {
    if lent { Err(Refused::Lent) } else { Ok(memory) }
}

/// 装置 `device` の、画素を数えているクエリから、消える `query` を外す。
#[flux_rs::spec(fn(&mut Table<Kind, Private>, u32, u32) -> Result<(), Refused>)]
fn forget_query(table: &mut Table<Kind, Private>, device: u32, query: u32) -> Result<(), Refused> {
    match table.get_mut(&device).map(|object| &mut object.kind) {
        Some(Kind::Device(device)) => {
            device.counting.remove(&query);
            Ok(())
        }
        _ => Err(Refused::Broken("クエリの装置が無い")),
    }
}

/// 裏の面 `back` から、消えるスワップチェーンの番地を外す。据えたままの面は残る。
#[flux_rs::spec(fn(&mut Table<Kind, Private>, u32) -> Result<(), Refused>)]
fn leave_chain(table: &mut Table<Kind, Private>, back: u32) -> Result<(), Refused> {
    match table.get_mut(&back).map(|object| &mut object.kind) {
        Some(Kind::Surface(Surface::Back { chain, .. })) => {
            *chain = None;
            Ok(())
        }
        _ => Err(Refused::Broken("スワップチェーンの裏の面が面でない")),
    }
}
