//! IUnknown の方法 (QueryInterface と Release)。
//!
//! 全て Windows 実機 (guest/comgraph.golden・graphmidi.golden) で測った。
//! - QueryInterface と、参照の残る Release は最後のエラーを変えない。最後の Release は最後のエラーを 0 にする。

use kome::ObjectId;
use sake_host::SoundStream;
use sake_num::guid;
use sake_ole32_core::shared::Dropped;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::QuartzCase;
use crate::controls::{S_OK, View, not_graph};
use crate::graph::{Face, Lamp};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// IID_IUnknown。
pub const IID_IUNKNOWN: [u8; 16] = guid(0x0000_0000_0000_0000_C000_0000_0000_0046);
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// IID_IFilterGraph。
const IID_IFILTERGRAPH: [u8; 16] = guid(0x56A8689F_0AD4_11CE_B03A_0020AF0BA770);
/// IID_IGraphBuilder。
const IID_IGRAPHBUILDER: [u8; 16] = guid(0x56A868A9_0AD4_11CE_B03A_0020AF0BA770);
/// IID_IMediaControl。
const IID_IMEDIACONTROL: [u8; 16] = guid(0x56A868B1_0AD4_11CE_B03A_0020AF0BA770);
/// IID_IMediaEvent。
const IID_IMEDIAEVENT: [u8; 16] = guid(0x56A868B6_0AD4_11CE_B03A_0020AF0BA770);
/// IID_IMediaEventEx。
const IID_IMEDIAEVENTEX: [u8; 16] = guid(0x56A868C0_0AD4_11CE_B03A_0020AF0BA770);
/// IID_IBasicAudio。
const IID_IBASICAUDIO: [u8; 16] = guid(0x56A868B3_0AD4_11CE_B03A_0020AF0BA770);
/// IID_IDispatch (フィルタグラフが答えないと測った IID)。
const IID_IDISPATCH: [u8; 16] = guid(0x00020400_0000_0000_C000_000000000046);
/// IID_IDirectSound (フィルタグラフが答えないと測った IID)。
const IID_IDIRECTSOUND: [u8; 16] = guid(0x279AFA83_4981_11CE_A521_0020AF0BE560);

/// IID への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// この面のポインタ。
    Face(Face),
    /// E_NOINTERFACE。
    Refused,
}

/// フィルタグラフが IID `iid` に答えるもの。
///
/// # Errors
///
/// 測っていない IID は止める。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredInterface` (実機のフィルタグラフは sake の表に無いインターフェイスも持つ)
/// - 後: IGraphBuilder と IFilterGraph は `Builder`、IMediaControl は `Control`、IMediaEvent と IMediaEventEx は `Event`、IBasicAudio は `Audio`、IUnknown は `Unknown` の面。IDirectSound と IDispatch は `Refused` @test(sake::guests comgraph::the_default_host_matches_windows) @test(sake::guests graphmidi::the_default_host_matches_windows) @kani(quartz_wanted)
pub const fn wanted(iid: [u8; 16]) -> Result<Wanted, QuartzCase> {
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

/// IUnknown の方法がホストに頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Lifecycle {
    /// 面の COM の区画を作り、番地を返す。
    New(Face),
    /// 投函するスレッドを起こす印を立てる。
    Signal(ObjectId),
    /// 出来事のイベントとタイマを放す。
    DropLamp(Lamp),
    /// ホストの音の流れを閉じる。
    CloseSound(SoundStream),
    /// 番地の COM の区画を返す。
    FreeObject(u32),
}

impl Ask for Lifecycle {
    /// `New` は作った番地、他は 0。
    type Reply = u32;
}

/// 面を作った後の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Making {
    /// 照会したポインタ。
    pub this: u32,
    /// 作る面。
    pub face: Face,
    /// 番地を書く先。
    pub out: Va,
}

/// 参照を一つ増やし、ポインタ `pointer` を `out` に書いて S_OK。
fn given(mut view: View<'_>, out: Va, pointer: u32) -> Result<Step<Lifecycle, Making>, Halt> {
    view.graphs.add_ref(pointer, not_graph())?;
    view.guest.write(out, &pointer.to_le_bytes())?;
    Ok(Step::Done(Answer::new(S_OK)))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、NULL の IID か出力先、測っていない IID なら `Halt`。読めないか書けなければ access violation @test(queries_answer_the_measured_interfaces)
/// - 後: 答える IID なら、面ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK。答えない IID は NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(queries_answer_the_measured_interfaces) @test(sake::guests comgraph::the_default_host_matches_windows)
pub struct QueryInterface;

impl Operation for QueryInterface {
    type Args = (ComObject, Va, Va);
    type State<'a> = View<'a>;
    type Ask = Lifecycle;
    type Next = Making;

    fn start(mut view: View<'_>, (this, iid, out): Self::Args) -> Result<Step<Lifecycle, Making>, Halt> {
        view.graphs.kind_ref(this.0).ok_or(not_graph())?;
        if iid.get() == 0 || out.get() == 0 {
            return Err(Halt::Refused(QuartzCase::NullInterfaceOut.into()));
        }
        let iid: [u8; 16] = view.guest.read::<16>(iid)?;
        match wanted(iid).map_err(|case| Halt::Refused(case.into()))? {
            Wanted::Refused => {
                view.guest.write(out, &0_u32.to_le_bytes())?;
                Ok(Step::Done(Answer::new(E_NOINTERFACE)))
            }
            Wanted::Face(face) => match view.graphs.face(this.0, face) {
                Some(pointer) => given(view, out, pointer),
                None => Ok(Step::Ask(Lifecycle::New(face), Making { this: this.0, face, out })),
            },
        }
    }

    fn resume(view: View<'_>, Making { this, face, out }: Making, address: u32) -> Result<Step<Lifecycle, Making>, Halt> {
        view.graphs.add_face(ComObject(this), face, address).ok_or(Halt::Broken(sake_core::end::Broken::State("面を足す COM のオブジェクトが無い")))?;
        given(view, out, address)
    }
}

/// 次の頼み。無ければ最後のエラーを 0 にして 0 を返す。
fn next(mut left: Vec<Lifecycle>) -> Step<Lifecycle, Vec<Lifecycle>> {
    if let Some(ask) = left.pop() {
        return Step::Ask(ask, left);
    }
    let mut answer = Answer::new(0);
    answer.error = Some(WinError::SUCCESS);
    Step::Done(answer)
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタなら `Halt` @test(the_last_release_forgets_the_graph)
/// - 後: 参照を一つ減らし、減らした後の数。0 なら投函するスレッドを起こし、イベントを放し、鳴っている途中の音を閉じ、全ての面のポインタを空けて、最後のエラーを 0 にする @test(the_last_release_forgets_the_graph) @test(sake::guests comgraph::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = View<'a>;
    type Ask = Lifecycle;
    type Next = Vec<Lifecycle>;

    fn start(view: View<'_>, (this,): Self::Args) -> Result<Step<Lifecycle, Vec<Lifecycle>>, Halt> {
        let (dropped, graph) = view.graphs.release_kind(this.0).ok_or(not_graph())?;
        let faces = match dropped {
            Dropped::Left(left) => return Ok(Step::Done(Answer::new(left))),
            Dropped::Last(faces) => faces,
        };
        // 後ろから取り出すので、逆の順に積む。
        let mut asks: Vec<Lifecycle> = faces.into_iter().rev().map(Lifecycle::FreeObject).collect();
        if let Some(graph) = graph {
            if let Some((stream, playback)) = graph.song {
                if playback.left(view.now).sounding {
                    asks.push(Lifecycle::CloseSound(stream));
                }
                view.songs.files.remove(&stream);
                view.notices.remove(&stream);
            }
            asks.extend(graph.lamp.map(Lifecycle::DropLamp));
            asks.extend(graph.service.map(|(_, wake)| Lifecycle::Signal(wake)));
        }
        Ok(next(asks))
    }

    fn resume(_: View<'_>, left: Vec<Lifecycle>, _: u32) -> Result<Step<Lifecycle, Vec<Lifecycle>>, Halt> {
        Ok(next(left))
    }
}
