//! D3D12CreateDevice: 渡されたアダプターへの問い合わせと、装置の作成。
//!
//! アダプターはゲストの書いたオブジェクトかもしれないので、身元は COM の方法を呼んで聞く。呼ぶ順は Windows と同じで
//! (guest/d3d12given.golden)、次に何を呼ぶかは [`Inquiry::next`] が決める。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::adapters::{DisplayAdapter, Luid};
use sake_winapi::args::{ComObject, FeatureLevel};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_UNSUPPORTED, E_INVALIDARG, Made, NewObject, S_FALSE, State, Wanted, hand, publish, put, unmakeable};
use crate::cases::D3d12Case;
use crate::device::{Closed, Heard, Inquiry, Method, Next, Reach, closed, reach};
use crate::object::{Body, Device, Kind};

/// DXGI_ADAPTER_DESC のバイト数。
const DESCRIPTION_LEN: usize = 0x124;

/// 装置の作成の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 頼まれた最低の水準。
    level: u32,
    /// IID の番地。
    iid: Va,
    /// 出力先。
    out: Va,
}

/// 外へ頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// オブジェクトの方法を呼ぶ。
    Call {
        /// オブジェクト。
        object: u32,
        /// 仮想関数の表の番号。
        slot: u32,
        /// `object` の後の引数。スタックに置いて番地を渡す中身。
        blocks: Vec<Vec<u8>>,
    },
    /// 装置の区画を作る。
    Make(NewObject),
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replied {
    /// 方法の戻り値と、渡した中身を読み戻したもの。
    Returned(u32, Vec<Vec<u8>>),
    /// 作ったもの。
    Made(Made),
}

impl Ask for Asked {
    type Reply = Replied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// アダプターに聞いている。
    Asking {
        /// 渡されたアダプター。
        adapter: u32,
        /// 頼み。
        request: Request,
        /// 今呼んでいるもの。
        inquiry: Inquiry<DisplayAdapter>,
    },
    /// 装置を作っている。
    Making(DisplayAdapter, Wanted),
}

/// 一手の結果。
type Moved = Result<Step<Asked, Waiting>, Halt>;

/// アダプターへの今の問い合わせを頼む。
fn ask(adapter: u32, request: Request, inquiry: Inquiry<DisplayAdapter>) -> Step<Asked, Waiting> {
    let (object, method) = inquiry.call(adapter);
    let (slot, blocks) = match method {
        Method::Query(iid) => (0, vec![iid.to_vec(), vec![0; 4]]),
        Method::Release => (2, Vec::new()),
        Method::Describe => (8, vec![vec![0; DESCRIPTION_LEN]]),
    };
    Step::Ask(Asked::Call { object, slot, blocks }, Waiting::Asking { adapter, request, inquiry })
}

/// 方法 `method` の戻り値 `result` と、読み戻した中身 `contents` の読み方。渡した中身が戻っていなければ `None`。
///
/// # 契約
/// - 後: 失敗の HRESULT は [`Heard::Failed`]、照会は出力先の語、説明は終わりの LUID @test(sake::guests d3d12given::the_default_host_matches_windows)
fn heard(method: Method, result: u32, contents: &[Vec<u8>]) -> Option<Heard<DisplayAdapter>> {
    match method {
        Method::Release => Some(Heard::Released),
        Method::Query(_) | Method::Describe if result.cast_signed() < 0 => Some(Heard::Failed),
        Method::Query(_) => contents.last()?.last_chunk().map(|out| Heard::Pointer(u32::from_le_bytes(*out))),
        Method::Describe => contents.last()?.last_chunk().map(|luid| Heard::Described(DisplayAdapter::with_luid(Luid::new(*luid)))),
    }
}

/// 失敗 `result` の答え。出力先があれば NULL を書く。
fn fail(state: &mut State<'_>, out: Va, error: WinError, result: u32) -> Moved {
    if out.get() != 0 {
        put(&mut state.guest, out, 0)?;
    }
    Ok(Step::Done(Answer::fail(error, result)))
}

/// 機械のアダプターに届く前に断る。最後のエラーは、プロセスで始めての D3D12CreateDevice なら 0、他は ERROR_FILE_NOT_FOUND。
fn refuse(state: &mut State<'_>, out: Va, result: u32) -> Moved {
    let error = if state.runtime.visit() { WinError::FILE_NOT_FOUND } else { WinError::SUCCESS };
    fail(state, out, error, result)
}

/// 機械のアダプター `adapter` の装置を、作るか返す。
///
/// # 契約
/// - 後: 生きている装置が外れていれば DXGI_ERROR_DEVICE_RESET、届かない水準は DXGI_ERROR_UNSUPPORTED。NULL の出力先は IID を見ずに S_FALSE。最後のエラーは、生きている装置があれば ERROR_FILE_NOT_FOUND、無ければ 0 で、IID を答えずに消えた装置が最後のものなら ERROR_NOT_LOCKED @test(sake::guests d3d12dev::the_default_host_matches_windows) @test(sake::guests d3d12rest::the_default_host_matches_windows)
fn open(state: &mut State<'_>, adapter: DisplayAdapter, Request { level, iid, out }: Request) -> Moved {
    state.runtime.visit();
    let removed = state.runtime.device_on(adapter).map(|(_, device)| device.removed);
    let error = if removed.is_some() { WinError::FILE_NOT_FOUND } else { WinError::SUCCESS };
    match closed(removed == Some(true), level) {
        Some(Closed::Reset) => return fail(state, out, error, DXGI_ERROR_DEVICE_RESET),
        Some(Closed::Beyond) => return fail(state, out, error, DXGI_ERROR_UNSUPPORTED),
        None => {}
    }
    if out.get() == 0 {
        return Ok(Step::Done(Answer::fail(error, S_FALSE)));
    }
    let wanted = Wanted { iid: state.guest.read(iid)?, out };
    if let Some((object, _)) = state.runtime.device_on(adapter) {
        return Ok(Step::Done(Answer::fail(error, hand(object, &mut state.guest, wanted)?)));
    }
    Ok(match unmakeable(&mut state.guest, Kind::Device, wanted)? {
        Some(refused) => Step::Done(Answer::fail(if state.runtime.has_device() { error } else { WinError::NOT_LOCKED }, refused)),
        None => Step::Ask(Asked::Make(NewObject { kind: Kind::Device, block: 0 }), Waiting::Making(adapter, wanted)),
    })
}

/// D3D12CreateDevice — アダプターの装置を作るか、そのアダプターの生きている装置を返す。
pub struct CreateDevice;

impl Operation for CreateDevice {
    type Args = (ComObject, FeatureLevel, Va, Va);
    type State<'a> = State<'a>;
    type Ask = Asked;
    type Next = Waiting;

    /// # 契約
    /// - 後: 水準でない番号はアダプターに触れず E_INVALIDARG。NULL のアダプターは [`DisplayAdapter::Screen`]。他は [`Inquiry`] の順に聞く @test(sake::guests d3d12given::the_default_host_matches_windows)
    fn start(mut state: State<'_>, (adapter, level, iid, out): Self::Args) -> Moved {
        if reach(level.0) == Reach::Unknown {
            return refuse(&mut state, out, E_INVALIDARG);
        }
        let request = Request { level: level.0, iid, out };
        if adapter.0 == 0 { open(&mut state, DisplayAdapter::Screen, request) } else { Ok(ask(adapter.0, request, Inquiry::Adapter)) }
    }

    /// # 契約
    /// - 拒む: 測っていない答え方なら止まる
    /// - 後: DXGI のアダプターでなければ E_INVALIDARG、機械に無い LUID は DXGI_ERROR_UNSUPPORTED @test(sake::guests d3d12given::the_default_host_matches_windows)
    fn resume(mut state: State<'_>, waiting: Waiting, reply: Replied) -> Moved {
        const LOST: Halt = Halt::Broken(Broken::State("D3D12CreateDevice の頼みと違う答えが届いた"));
        match (waiting, reply) {
            (Waiting::Asking { adapter, request, inquiry }, Replied::Returned(result, contents)) => {
                let (_, method) = inquiry.call(adapter);
                match inquiry.next(heard(method, result, &contents).ok_or(LOST)?) {
                    Next::Call(inquiry) => Ok(ask(adapter, request, inquiry)),
                    Next::NotAdapter => refuse(&mut state, request.out, E_INVALIDARG),
                    Next::Found(Some(found)) => open(&mut state, found, request),
                    Next::Found(None) => refuse(&mut state, request.out, DXGI_ERROR_UNSUPPORTED),
                    Next::Unmeasured => Err(Halt::Refused(D3d12Case::AdapterAnswer.into())),
                }
            }
            (Waiting::Making(adapter, wanted), Replied::Made(made)) => {
                let answer = publish(&mut state, made.faces, Body::Device(Device { adapter, removed: false }), wanted)?;
                Ok(Step::Done(Answer { error: Some(WinError::SUCCESS), ..answer }))
            }
            (Waiting::Asking { .. }, Replied::Made(_)) | (Waiting::Making(..), Replied::Returned(..)) => Err(LOST),
        }
    }
}
