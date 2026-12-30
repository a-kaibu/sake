//! 装置の子 (ID3D11DeviceChild) の種類と状態。

use std::rc::Rc;

use sake_save::Save;

use super::commands::{Command, Deferred};
use super::parts::{Opened, Resource, Shader, State, View};
use crate::context_state::Stored;
use crate::faces::Shape;
use crate::vertices::Place;
use crate::linkage::{Instance, Names};
use crate::lives::Id;
use crate::pipeline::Pipeline;
use crate::query::Query;
use crate::resource::{MISC_STRUCTURED, Shape as Dimensions};

/// 装置の子の種類と状態。
#[derive(Debug, Save)]
pub enum Child {
    /// ID3D11DeviceContext2 (直ちの文脈)。
    Context(Box<Pipeline<Id>>),
    /// ID3D11Buffer・ID3D11Texture2D・ID3D11Texture3D。
    Resource(Box<Resource>),
    /// ID3D11View。
    View(View),
    /// 状態の物。
    State(State),
    /// ID3D11Query・ID3D11Predicate。
    Query(Query),
    /// ID3D11VertexShader・ID3D11PixelShader。
    Shader(Shader),
    /// ID3D11InputLayout。
    Layout(Rc<Vec<Place>>),
    /// ID3D11DeviceContext2 (遅延コンテキスト)。
    Deferred(Box<Deferred>),
    /// ID3D11CommandList。
    List(Rc<Vec<Command>>),
    /// ID3D11ClassLinkage。
    Linkage(Box<Names>),
    /// ID3D11ClassInstance と、作った結び付き。
    Instance(Id, Box<Instance>),
    /// ID3DDeviceContextState。
    ContextState(Box<Stored<Id>>),
    /// OpenSharedResource で開いた資源。
    Opened(Opened),
}

impl Child {
    /// QueryInterface の答えを決める形。
    ///
    /// # 契約
    /// - 後: 種類の形 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11make::the_default_host_matches_windows)
    #[must_use]
    pub const fn shape(&self, multithread: bool) -> Shape {
        match self {
            Child::Context(_) => Shape::Context { multithread },
            // 遅延コンテキストは ID3D11Multithread に答えない (guest/d3d11deferred.golden)。
            Child::Deferred(_) => Shape::Context { multithread: false },
            Child::List(_) => Shape::CommandList,
            Child::Resource(resource) => match resource.shape {
                Dimensions::Buffer => Shape::Buffer { structured: resource.misc & MISC_STRUCTURED != 0 },
                Dimensions::Line if resource.subs() == 1 => Shape::Line,
                Dimensions::Line => Shape::Lines,
                Dimensions::Plane if resource.subs() == 1 => Shape::Plane,
                Dimensions::Plane => Shape::Planes,
                Dimensions::Volume => Shape::Volume,
            },
            Child::Opened(opened) => opened.shape(),
            Child::View(view) => Shape::View(view.role, false),
            Child::State(state) => Shape::State(state.class),
            Child::Query(query) => Shape::Query { predicate: query.predicate(), legacy: query.kind <= 7 },
            Child::Shader(shader) => Shape::Shader(shader.stage),
            Child::Layout(_) => Shape::Layout,
            Child::Linkage(_) => Shape::ClassLinkage,
            Child::ContextState(_) => Shape::ContextState,
            Child::Instance(..) => Shape::ClassInstance,
        }
    }

    /// 自分の状態の中で内の参照を持つ物。
    ///
    /// # 契約
    /// - 後: 文脈は結び付けた物、他は無い @test(sake::guests d3d11use::the_default_host_matches_windows)
    #[must_use]
    pub fn holding(&self) -> Vec<Id> {
        match self {
            Child::Context(pipeline) => pipeline.all().into_iter().chain(pipeline.state).collect(),
            Child::ContextState(stored) => stored.pipeline.all(),
            Child::Deferred(deferred) => deferred.holding(),
            Child::List(commands) => commands.iter().flat_map(Command::objects).collect(),
            Child::Resource(_) | Child::View(_) | Child::State(_) | Child::Query(_) | Child::Shader(_) | Child::Layout(_) | Child::Linkage(_) | Child::Instance(..) | Child::Opened(_) => Vec::new(),
        }
    }
}
