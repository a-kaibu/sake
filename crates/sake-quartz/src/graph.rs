//! フィルタグラフ (CLSID_FilterGraph) のオブジェクトと、その IUnknown の方法。
//!
//! 全て Windows 実機 (guest/comgraph.golden・graphmidi.golden) で測った。
//! - IGraphBuilder と IFilterGraph、IMediaEvent と IMediaEventEx はそれぞれ一つのポインタで、IMediaControl・IBasicAudio・IUnknown は
//!   それぞれ別のポインタ。参照の数はどのポインタからも同じ一つを数える。
//! - QueryInterface と、参照の残る Release は最後のエラーを変えない。最後の Release は最後のエラーを 0 にする。
//!
//! 音楽を鳴らす方法は [`super::music`]。他の方法は、呼ばれたら実装していない import として止まる。

use sake::end::End;
use sake::win::api::api;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

use super::Quartz;
use super::events::{get_event, set_notify_window};
use super::music::{render_file, wait_for_completion};
use super::view::controls;
use sake_quartz_core::com;
use sake_quartz_core::transport;
use sake_quartz_core::controls as control;
use sake_quartz_core::graph::{Face, Graph};

/// `face` の仮想関数の表。
pub(super) const fn interface(face: Face) -> &'static Interface {
    match face {
        Face::Builder => &IGRAPHBUILDER,
        Face::Control => &IMEDIACONTROL,
        Face::Event => &IMEDIAEVENT,
        Face::Audio => &IBASICAUDIO,
        Face::Unknown => &FILTERGRAPH_UNKNOWN,
    }
}

/// 新しいフィルタグラフの IGraphBuilder (ゲストの quartz.dll が音楽のために作る)。
///
/// # 契約
/// - 拒む: 作れない COM の区画なら `End`
/// - 後: 参照 1 の新しいフィルタグラフの IGraphBuilder @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>) -> Result<u32, End>)]
pub(super) fn music_builder(ctx: &mut Ctx<'_, '_, Quartz>) -> Result<u32, End> {
    let addr = ctx.com_object(interface(Face::Builder))?;
    ctx.dll_mut().graphs.insert(Face::Builder, addr, Graph::default());
    Ok(addr)
}

/// IGraphBuilder (頭は IFilterGraph)。並びは strmif.h の宣言の順。
pub static IGRAPHBUILDER: Interface = Interface {
    module: sake::win::api::Dll::Quartz,
    name: "IGraphBuilder",
    slots: &[
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", narrow step(controls) com::QueryInterface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", narrow pure(controls) control::add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", narrow step(controls) com::Release)),
        Slot::Missing("IFilterGraph::AddFilter"),
        Slot::Missing("IFilterGraph::RemoveFilter"),
        Slot::Missing("IFilterGraph::EnumFilters"),
        Slot::Missing("IFilterGraph::FindFilterByName"),
        Slot::Missing("IFilterGraph::ConnectDirect"),
        Slot::Missing("IFilterGraph::Reconnect"),
        Slot::Missing("IFilterGraph::Disconnect"),
        Slot::Missing("IFilterGraph::SetDefaultSyncSource"),
        Slot::Missing("IGraphBuilder::Connect"),
        Slot::Missing("IGraphBuilder::Render"),
        Slot::Api(api!(Quartz, "IGraphBuilder::RenderFile", render_file)),
        Slot::Missing("IGraphBuilder::AddSourceFilter"),
        Slot::Missing("IGraphBuilder::SetLogFile"),
        Slot::Missing("IGraphBuilder::Abort"),
        Slot::Missing("IGraphBuilder::ShouldOperationContinue"),
    ],
};

/// IMediaControl (頭は IDispatch)。並びは control.h の宣言の順。
pub static IMEDIACONTROL: Interface = Interface {
    module: sake::win::api::Dll::Quartz,
    name: "IMediaControl",
    slots: &[
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", narrow step(controls) com::QueryInterface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", narrow pure(controls) control::add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", narrow step(controls) com::Release)),
        Slot::Missing("IMediaControl::GetTypeInfoCount"),
        Slot::Missing("IMediaControl::GetTypeInfo"),
        Slot::Missing("IMediaControl::GetIDsOfNames"),
        Slot::Missing("IMediaControl::Invoke"),
        Slot::Api(api!(Quartz, "IMediaControl::Run", narrow step(controls) transport::Transport<transport::Running>)),
        Slot::Api(api!(Quartz, "IMediaControl::Pause", narrow step(controls) transport::Transport<transport::Pausing>)),
        Slot::Api(api!(Quartz, "IMediaControl::Stop", narrow step(controls) transport::Transport<transport::Stopping>)),
        Slot::Api(api!(Quartz, "IMediaControl::GetState", narrow pure(controls) control::get_state)),
        Slot::Missing("IMediaControl::RenderFile"),
        Slot::Missing("IMediaControl::AddSourceFilter"),
        Slot::Missing("IMediaControl::get_FilterCollection"),
        Slot::Missing("IMediaControl::get_RegFilterCollection"),
        Slot::Missing("IMediaControl::StopWhenReady"),
    ],
};

/// IMediaEvent (頭は IDispatch) と、その後ろに続く IMediaEventEx。並びは control.h の宣言の順。
pub static IMEDIAEVENT: Interface = Interface {
    module: sake::win::api::Dll::Quartz,
    name: "IMediaEvent",
    slots: &[
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", narrow step(controls) com::QueryInterface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", narrow pure(controls) control::add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", narrow step(controls) com::Release)),
        Slot::Missing("IMediaEvent::GetTypeInfoCount"),
        Slot::Missing("IMediaEvent::GetTypeInfo"),
        Slot::Missing("IMediaEvent::GetIDsOfNames"),
        Slot::Missing("IMediaEvent::Invoke"),
        Slot::Missing("IMediaEvent::GetEventHandle"),
        Slot::Api(api!(Quartz, "IMediaEvent::GetEvent", get_event)),
        Slot::Api(api!(Quartz, "IMediaEvent::WaitForCompletion", wait_for_completion)),
        Slot::Missing("IMediaEvent::CancelDefaultHandling"),
        Slot::Missing("IMediaEvent::RestoreDefaultHandling"),
        Slot::Missing("IMediaEvent::FreeEventParams"),
        Slot::Api(api!(Quartz, "IMediaEvent::SetNotifyWindow", set_notify_window)),
        Slot::Api(api!(Quartz, "IMediaEvent::SetNotifyFlags", narrow pure(controls) control::set_notify_flags)),
        Slot::Missing("IMediaEvent::GetNotifyFlags"),
    ],
};

/// IBasicAudio (頭は IDispatch)。並びは control.h の宣言の順。
pub static IBASICAUDIO: Interface = Interface {
    module: sake::win::api::Dll::Quartz,
    name: "IBasicAudio",
    slots: &[
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", narrow step(controls) com::QueryInterface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", narrow pure(controls) control::add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", narrow step(controls) com::Release)),
        Slot::Missing("IBasicAudio::GetTypeInfoCount"),
        Slot::Missing("IBasicAudio::GetTypeInfo"),
        Slot::Missing("IBasicAudio::GetIDsOfNames"),
        Slot::Missing("IBasicAudio::Invoke"),
        Slot::Api(api!(Quartz, "IBasicAudio::put_Volume", narrow pure(controls) control::put_volume)),
        Slot::Api(api!(Quartz, "IBasicAudio::get_Volume", narrow pure(controls) control::get_volume)),
        Slot::Api(api!(Quartz, "IBasicAudio::put_Balance", narrow pure(controls) control::put_balance)),
        Slot::Api(api!(Quartz, "IBasicAudio::get_Balance", narrow pure(controls) control::get_balance)),
    ],
};

/// フィルタグラフの IUnknown。
pub static FILTERGRAPH_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Quartz,
    name: "FilterGraphUnknown",
    slots: &[
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", narrow step(controls) com::QueryInterface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", narrow pure(controls) control::add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", narrow step(controls) com::Release)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 5] = [
    &IGRAPHBUILDER,
    &IMEDIACONTROL,
    &IMEDIAEVENT,
    &IBASICAUDIO,
    &FILTERGRAPH_UNKNOWN,
];
