//! フィルタグラフ (CLSID_FilterGraph) のオブジェクトと、その IUnknown の方法。
//!
//! 全て Windows 実機 (guest/comgraph.golden・graphmidi.golden) で測った。
//! - IGraphBuilder と IFilterGraph、IMediaEvent と IMediaEventEx はそれぞれ一つのポインタで、IMediaControl・IBasicAudio・IUnknown は
//!   それぞれ別のポインタ。参照の数はどのポインタからも同じ一つを数える。
//! - QueryInterface と、参照の残る Release は最後のエラーを変えない。最後の Release は最後のエラーを 0 にする。
//!
//! 音楽を鳴らす方法は [`super::music`]。他の方法は、呼ばれたら実装していない import として止まる。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{api, unsupported};
use sake::win::args::ComObject;
use crate::cases::QuartzCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, Slot, guid};
use sake::win::ole32::shared::Dropped;

use super::{Quartz, music};
use super::events::{get_event, set_notify_flags, set_notify_window};
use super::music::{Graph, get_balance, get_state, get_volume, pause, put_balance, put_volume, render_file, run, stop, wait_for_completion};

#[cfg(kani)]
mod proofs;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// IID の Data4 (DirectShow の古いインターフェイスに共通)。
const TAIL: [u8; 8] = [0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70];
/// IID_IFilterGraph。
const IID_IFILTERGRAPH: [u8; 16] = guid(0x56A8_689F, 0x0AD4, 0x11CE, TAIL);
/// IID_IGraphBuilder。
const IID_IGRAPHBUILDER: [u8; 16] = guid(0x56A8_68A9, 0x0AD4, 0x11CE, TAIL);
/// IID_IMediaControl。
const IID_IMEDIACONTROL: [u8; 16] = guid(0x56A8_68B1, 0x0AD4, 0x11CE, TAIL);
/// IID_IMediaEvent。
const IID_IMEDIAEVENT: [u8; 16] = guid(0x56A8_68B6, 0x0AD4, 0x11CE, TAIL);
/// IID_IMediaEventEx。
const IID_IMEDIAEVENTEX: [u8; 16] = guid(0x56A8_68C0, 0x0AD4, 0x11CE, TAIL);
/// IID_IBasicAudio。
const IID_IBASICAUDIO: [u8; 16] = guid(0x56A8_68B3, 0x0AD4, 0x11CE, TAIL);
/// IID_IDispatch (フィルタグラフが答えないと測った IID)。
const IID_IDISPATCH: [u8; 16] = guid(0x0002_0400, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
/// IID_IDirectSound (フィルタグラフが答えないと測った IID)。
const IID_IDIRECTSOUND: [u8; 16] = guid(0x279A_FA83, 0x4981, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);

/// フィルタグラフのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(super) enum Face {
    /// IGraphBuilder (と、表の頭が同じ IFilterGraph)。
    #[save(1)]
    Builder,
    /// IMediaControl。
    #[save(2)]
    Control,
    /// IMediaEvent (と、表の頭が同じ IMediaEventEx)。
    #[save(3)]
    Event,
    /// IBasicAudio。
    #[save(4)]
    Audio,
    /// IUnknown。
    #[save(5)]
    Unknown,
}

/// IID への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    /// この面のポインタ。
    Face(Face),
    /// E_NOINTERFACE。
    Refused,
}

/// フィルタグラフが IID `iid` に答えるもの。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredInterface` (実機のフィルタグラフは sake の表に無いインターフェイスも持つ)
/// - 後: IGraphBuilder と IFilterGraph は `Builder`、IMediaControl は `Control`、IMediaEvent と IMediaEventEx は `Event`、IBasicAudio は `Audio`、IUnknown は `Unknown` の面。IDirectSound と IDispatch は `Refused` @test(sake::guests comgraph::the_default_host_matches_windows) @test(sake::guests graphmidi::the_default_host_matches_windows) @kani(quartz_wanted)
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
const fn wanted(iid: [u8; 16]) -> Result<Wanted, QuartzCase> {
    match iid {
        IID_IGRAPHBUILDER | IID_IFILTERGRAPH => Ok(Wanted::Face(Face::Builder)),
        IID_IMEDIACONTROL => Ok(Wanted::Face(Face::Control)),
        IID_IMEDIAEVENT | IID_IMEDIAEVENTEX => Ok(Wanted::Face(Face::Event)),
        IID_IBASICAUDIO => Ok(Wanted::Face(Face::Audio)),
        IID_IUNKNOWN => Ok(Wanted::Face(Face::Unknown)),
        IID_IDIRECTSOUND | IID_IDISPATCH => Ok(Wanted::Refused),
        _ => Err(QuartzCase::UnmeasuredInterface),
    }
}

/// `face` の仮想関数の表。
const fn interface(face: Face) -> &'static Interface {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut Ctx<Quartz>) -> Result<u32, End>)]
pub(super) fn music_builder(ctx: &mut Ctx<'_, '_, Quartz>) -> Result<u32, End> {
    let addr = ctx.com_object(interface(Face::Builder))?;
    ctx.dll_mut().graphs.insert(Face::Builder, addr, Graph::default());
    Ok(addr)
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、NULL の IID か出力先、測っていない IID なら `End`。読めないか書けなければ access violation
/// - 後: 答える IID なら、面ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK。答えない IID は NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests comgraph::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Quartz>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IFilterGraph::QueryInterface";
    ctx.dll().graphs.kind(this.0).ok_or(unsupported(API, QuartzCase::NotGraph))?;
    if iid.get() == 0 || out.get() == 0 {
        return Err(unsupported(API, QuartzCase::NullInterfaceOut));
    }
    let iid = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(iid) => iid,
        Err(reply) => return Ok(reply),
    };
    let (addr, answer) = match wanted(iid).map_err(|case| unsupported(API, case))? {
        Wanted::Refused => (0, E_NOINTERFACE),
        Wanted::Face(face) => {
            let addr = if let Some(addr) = ctx.dll().graphs.face(this.0, face) {
                addr
            } else {
                let addr = ctx.com_object(interface(face))?;
                ctx.dll_mut().graphs.add_face(this, face, addr)?;
                addr
            };
            ctx.dll_mut().graphs.add_ref(this.0, unsupported(API, QuartzCase::NotGraph))?;
            (addr, S_OK)
        }
    };
    Ok(match ctx.write_or_raise(out, &addr.to_le_bytes())? {
        Ok(()) => Reply::Return(answer),
        Err(reply) => reply,
    })
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests comgraph::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Quartz>, (this,): (ComObject,)) -> Result<Reply, End> {
    let refs = ctx.dll_mut().graphs.add_ref(this.0, unsupported("IFilterGraph::AddRef", QuartzCase::NotGraph))?;
    Ok(Reply::Return(refs))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 なら鳴っている音楽を止め、全ての面のポインタを空け、最後のエラーを 0 にする @test(sake::guests comgraph::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — フィルタグラフを忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, Quartz>, (this,): (ComObject,)) -> Result<Reply, End> {
    let graph = ctx.dll().graphs.kind(this.0);
    match ctx.dll_mut().graphs.release(this.0).ok_or(unsupported("IFilterGraph::Release", QuartzCase::NotGraph))? {
        Dropped::Left(left) => Ok(Reply::Return(left)),
        Dropped::Last(faces) => {
            if let Some(graph) = graph {
                music::forget(ctx, graph)?;
            }
            for face in faces {
                ctx.free_com_object(face)?;
            }
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(Reply::Return(0))
        }
    }
}

/// IGraphBuilder (頭は IFilterGraph)。並びは strmif.h の宣言の順。
pub static IGRAPHBUILDER: Interface = Interface {
    module: sake::win::api::Dll::Quartz,
    name: "IGraphBuilder",
    slots: &[
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", query_interface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", release)),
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
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", query_interface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", release)),
        Slot::Missing("IMediaControl::GetTypeInfoCount"),
        Slot::Missing("IMediaControl::GetTypeInfo"),
        Slot::Missing("IMediaControl::GetIDsOfNames"),
        Slot::Missing("IMediaControl::Invoke"),
        Slot::Api(api!(Quartz, "IMediaControl::Run", run)),
        Slot::Api(api!(Quartz, "IMediaControl::Pause", pause)),
        Slot::Api(api!(Quartz, "IMediaControl::Stop", stop)),
        Slot::Api(api!(Quartz, "IMediaControl::GetState", get_state)),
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
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", query_interface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", release)),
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
        Slot::Api(api!(Quartz, "IMediaEvent::SetNotifyFlags", set_notify_flags)),
        Slot::Missing("IMediaEvent::GetNotifyFlags"),
    ],
};

/// IBasicAudio (頭は IDispatch)。並びは control.h の宣言の順。
pub static IBASICAUDIO: Interface = Interface {
    module: sake::win::api::Dll::Quartz,
    name: "IBasicAudio",
    slots: &[
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", query_interface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", release)),
        Slot::Missing("IBasicAudio::GetTypeInfoCount"),
        Slot::Missing("IBasicAudio::GetTypeInfo"),
        Slot::Missing("IBasicAudio::GetIDsOfNames"),
        Slot::Missing("IBasicAudio::Invoke"),
        Slot::Api(api!(Quartz, "IBasicAudio::put_Volume", put_volume)),
        Slot::Api(api!(Quartz, "IBasicAudio::get_Volume", get_volume)),
        Slot::Api(api!(Quartz, "IBasicAudio::put_Balance", put_balance)),
        Slot::Api(api!(Quartz, "IBasicAudio::get_Balance", get_balance)),
    ],
};

/// フィルタグラフの IUnknown。
pub static FILTERGRAPH_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Quartz,
    name: "FilterGraphUnknown",
    slots: &[
        Slot::Api(api!(Quartz, "IFilterGraph::QueryInterface", query_interface)),
        Slot::Api(api!(Quartz, "IFilterGraph::AddRef", add_ref)),
        Slot::Api(api!(Quartz, "IFilterGraph::Release", release)),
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
