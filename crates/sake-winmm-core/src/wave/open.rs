//! waveOutOpen の処理: 知らせ方を読み、何をどの順で確かめるか (guest/waveopen.golden)。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{DeviceNumber, Flags, Handle, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, SizeT};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::pcm::Pcm;
use crate::flags::{CallbackKind, callback_kind, unaccepted};

/// MMSYSERR_NOERROR。
const NOERROR: u32 = 0;
/// MMSYSERR_BADDEVICEID。
const BADDEVICEID: u32 = 2;
/// MMSYSERR_INVALFLAG。
const INVALFLAG: u32 = 10;
/// MMSYSERR_INVALPARAM。
const INVALPARAM: u32 = 11;
/// 形式だけを問い合わせる指定 (WAVE_FORMAT_QUERY)。
const QUERY: u32 = 0x0000_0001;
/// WAVE_MAPPED。
const MAPPED: u32 = 0x0000_0004;
/// 装置を選ばせる番号 (WAVE_MAPPER)。
pub const WAVE_MAPPER: u32 = 0xFFFF_FFFF;

/// 通知の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notify {
    /// 通知しない (CALLBACK_NULL)。
    Nothing,
    /// イベントのハンドル (CALLBACK_EVENT)。知らせるときにイベントなら立てる。
    Event(Handle),
    /// ウィンドウへ投函する (CALLBACK_WINDOW)。
    Window(Hwnd),
    /// スレッドの番号へ投函する (CALLBACK_THREAD)。
    Thread(u32),
    /// 手続きを呼ぶ (CALLBACK_FUNCTION)。
    Function {
        /// 手続き。
        proc_addr: u32,
        /// 手続きへ渡す値 (番地の幅)。
        instance: u64,
    },
}

/// 音を出す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Route {
    /// 番号 0 の仮想の装置。
    Device,
    /// WAVE_MAPPER。
    Mapper,
}

impl Route {
    /// 番号の先。
    ///
    /// # 契約
    /// - 拒む: 0 と WAVE_MAPPER の他の番号なら `None`
    /// - 後: 0 は仮想の装置、WAVE_MAPPER は [`Route::Mapper`] @kani(wave_routes)
    #[must_use]
    pub const fn of(id: u32) -> Option<Route> {
        match id {
            0 => Some(Route::Device),
            WAVE_MAPPER => Some(Route::Mapper),
            _ => None,
        }
    }

    /// 先の番号。
    ///
    /// # 契約
    /// - 後: [`Route::of`] で同じ先に戻る番号 @kani(wave_routes)
    #[must_use]
    pub const fn id(self) -> u32 {
        match self {
            Route::Device => 0,
            Route::Mapper => WAVE_MAPPER,
        }
    }
}

/// 確かめが済んで、開く装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Install {
    /// HWAVEOUT の書き戻し先。
    pub out: HandleOut,
    /// 開く先。
    pub route: Route,
    /// 形式。
    pub pcm: Pcm,
    /// 通知の仕方。
    pub notify: Notify,
}

/// 処理が関数の外へ頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 窓があるかを調べる。
    Window(Hwnd),
    /// 番地の WAVEFORMATEX を読んで形式を確かめる。
    Format(Va),
    /// 装置を開く。
    Install(Install),
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// 窓がある。
    Window(bool),
    /// 形式か、拒むときに返す番号。
    Format(Result<Pcm, u32>),
}

impl Ask for Asked {
    type Reply = Told;
}

/// 確かめの間に持ち越す呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// HWAVEOUT の書き戻し先。
    out: HandleOut,
    /// 装置の番号。
    device: u32,
    /// WAVEFORMATEX の番地。
    format: Va,
    /// 通知の仕方。
    notify: Notify,
    /// 指定。
    flags: u32,
}

/// waveOutOpen の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// 窓を調べた後。
    Window(Request),
    /// 形式を読んだ後。
    Format(Request, Route),
    /// 装置を開く頼みの後 (答えを返すのは頼まれた側なので、続かない)。
    Installed,
}

/// waveOutOpen が借りる状態。
#[derive(Clone, Copy, Debug)]
pub struct Devices {
    /// 音の装置がある。
    pub sounds: bool,
}

/// ポインタの幅の値の下の 32 ビット。
const fn low_word(value: SizeT) -> u32 {
    let [b0, b1, b2, b3, ..] = value.0.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// 通知の仕方の外の確かめを進める。
fn checked(sounds: bool, request: Request) -> Step<Asked, Waiting> {
    let done = |value| Step::Done(Answer::new(value));
    let query = request.flags & QUERY != 0;
    if unaccepted(request.flags) {
        return done(INVALFLAG);
    }
    if !query && request.out.at().get() == 0 {
        return done(INVALPARAM);
    }
    // 装置が無ければ、どの番号も WAVE_MAPPER も無い装置 (Windows 実機: 音の装置の無い CI)。
    let Some(route) = Route::of(request.device).filter(|_| sounds) else { return done(BADDEVICEID) };
    if request.flags & MAPPED != 0 && route == Route::Mapper {
        return done(INVALFLAG);
    }
    Step::Ask(Asked::Format(request.format), Waiting::Format(request, route))
}

/// waveOutOpen の引数。
pub type OpenArgs = (HandleOut, DeviceNumber, Va, SizeT, SizeT, Flags);

/// `waveOutOpen(出力先, 装置の番号, 形式, 知らせ先, 値, 指定)`。
///
/// # 契約
/// - 後: Windows と同じ順で、無い窓への知らせなら MMSYSERR_INVALPARAM、受けない指定なら MMSYSERR_INVALFLAG、出力先が NULL なら MMSYSERR_INVALPARAM、装置が無いか番号が違えば MMSYSERR_BADDEVICEID、WAVE_MAPPER に WAVE_MAPPED なら MMSYSERR_INVALFLAG、形式の誤りならその番号、問い合わせなら MMSYSERR_NOERROR、他は装置を開く頼み @test(checks_come_in_the_measured_order) @test(sake::guests waveopen::the_default_host_matches_windows) @test(sake::guests waveinfo::the_default_host_matches_windows)
pub struct WaveOutOpen;

impl Operation for WaveOutOpen {
    type Args = OpenArgs;
    type State<'a> = Devices;
    type Ask = Asked;
    type Next = Waiting;

    fn start(state: Devices, (out, device, format, callback, instance, flags): OpenArgs) -> Result<Step<Asked, Waiting>, Halt> {
        // 手続きの番地・ハンドル・スレッドの番号は 4 GiB の下にある (DWORD_PTR の下の半分)。
        let (callback, flags) = (low_word(callback), flags.0);
        let mut request = Request { out, device: device.0, format, notify: Notify::Nothing, flags };
        request.notify = match callback_kind(flags) {
            CallbackKind::Nothing => Notify::Nothing,
            CallbackKind::Event => Notify::Event(Handle(callback)),
            CallbackKind::Thread => Notify::Thread(callback),
            CallbackKind::Function | CallbackKind::Window if callback == 0 => Notify::Nothing,
            CallbackKind::Function => Notify::Function { proc_addr: callback, instance: instance.0 },
            CallbackKind::Window => {
                request.notify = Notify::Window(Hwnd(callback));
                return Ok(Step::Ask(Asked::Window(Hwnd(callback)), Waiting::Window(request)));
            }
        };
        Ok(checked(state.sounds, request))
    }

    fn resume(state: Devices, next: Waiting, told: Told) -> Result<Step<Asked, Waiting>, Halt> {
        let done = |value| Step::Done(Answer::new(value));
        match (next, told) {
            (Waiting::Window(_), Told::Window(false)) => Ok(done(INVALPARAM)),
            (Waiting::Window(request), Told::Window(true)) => Ok(checked(state.sounds, request)),
            (Waiting::Format(..), Told::Format(Err(code))) => Ok(done(code)),
            (Waiting::Format(request, route), Told::Format(Ok(pcm))) => Ok(if request.flags & QUERY != 0 {
                done(NOERROR)
            } else {
                Step::Ask(Asked::Install(Install { out: request.out, route, pcm, notify: request.notify }), Waiting::Installed)
            }),
            (Waiting::Window(_), Told::Format(_)) | (Waiting::Format(..), Told::Window(_)) | (Waiting::Installed, _) => {
                Err(Halt::Broken(Broken::State("waveOutOpen の続きと答えが合わない")))
            }
        }
    }
}

#[cfg(test)]
mod tests;
