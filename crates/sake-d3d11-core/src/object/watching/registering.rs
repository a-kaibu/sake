//! 知らせの登録の方法 (RegisterStereoStatusWindow など)。

use sake_save::Save;
use sake_winapi::args::{ComObject, Handle, Hwnd, Param};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{EVENT, INVALID_CALL, NOTHING, Notice, Watching, factory, holder, watches};
use crate::cases::D3d11CoreCase;
use crate::watches::{Target, Watch};

/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// 登録の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Registering {
    /// 窓があるかを待つ。
    Window {
        /// 工場の面。
        this: u32,
        /// 窓。
        window: u32,
        /// 届けるメッセージ。
        message: u32,
        /// 番号の置き場。
        out: u32,
    },
    /// ハンドルが何かを待つ。
    Event {
        /// 工場かアダプタの面。
        this: u32,
        /// ハンドル。
        event: u32,
        /// 番号の置き場。
        out: u32,
    },
    /// 届いたことを待つ。
    Told,
}

/// 一歩。
type Registered = Result<Step<Notice, Registering>, Halt>;

/// 終わりの答え。
const fn done(code: u32) -> Registered {
    Ok(Step::Done(Answer::new(code)))
}

/// 開いていないハンドルへの答え。
const fn unopened(watch: Watch) -> u32 {
    match watch {
        Watch::Protection => E_OUTOFMEMORY,
        Watch::Stereo | Watch::Occlusion | Watch::Budget => INVALID_CALL,
    }
}

/// 登録の直後に届ける知らせ。保護は壊れた時だけ知らせるので、イベントを立てない。
const fn raised(watch: Watch, event: u32) -> Option<Notice> {
    match watch {
        Watch::Protection => None,
        Watch::Stereo | Watch::Occlusion | Watch::Budget => Some(Notice::Raise(event)),
    }
}

/// `target` を登録して番号を `out` へ書き、知らせ `notice` を頼む。
fn add(mut state: Watching<'_>, watch: Watch, (this, target, out): (u32, Target, u32), notice: Option<Notice>) -> Registered {
    let id = holder(state.objects, watch, ComObject(this))?;
    let Some(cookie) = watches(state.objects, id)?.add(watch, target) else { return done(INVALID_CALL) };
    state.guest.write_words(Va::new(out), &[cookie])?;
    match notice {
        Some(notice) => Ok(Step::Ask(notice, Registering::Told)),
        None => done(0),
    }
}

/// 答えを受けて続ける。
fn resumed(state: Watching<'_>, watch: Watch, next: Registering, found: u32) -> Registered {
    match next {
        Registering::Window { this, window, message, out } => {
            if found == 0 {
                return Ok(Step::Done(Answer::fail(WinError::INVALID_WINDOW_HANDLE, INVALID_CALL)));
            }
            add(state, watch, (this, Target::Window(window), out), Some(Notice::Post { window, message }))
        }
        Registering::Event { this, event, out } => match found {
            NOTHING => Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, unopened(watch)))),
            EVENT => add(state, watch, (this, Target::Event(event), out), raised(watch, event)),
            _ => Err(Halt::Refused(D3d11CoreCase::EventHandle.into())),
        },
        Registering::Told => done(0),
    }
}

/// 窓への登録を始める。
fn window_start(state: &Watching<'_>, (this, window, message, out): (ComObject, Hwnd, Param, Va)) -> Registered {
    factory(state.objects, this)?;
    if window.0 == 0 || out.get() == 0 {
        return done(INVALID_CALL);
    }
    Ok(Step::Ask(Notice::Window(window.0), Registering::Window { this: this.0, window: window.0, message: message.0, out: out.get() }))
}

/// イベントへの登録を始める。
fn event_start(state: &Watching<'_>, (this, event, out): (ComObject, Handle, Va)) -> Registered {
    factory(state.objects, this)?;
    if event.0 == 0 || out.get() == 0 {
        return done(INVALID_CALL);
    }
    Ok(Step::Ask(Notice::Named(event.0), Registering::Event { this: this.0, event: event.0, out: out.get() }))
}

/// アダプタのイベントへの登録を始める。
fn adapter_start(state: &Watching<'_>, watch: Watch, (this, event, out): (ComObject, Handle, Va)) -> Registered {
    holder(state.objects, watch, this)?;
    if event.0 == 0 || out.get() == 0 {
        return done(INVALID_CALL);
    }
    Ok(Step::Ask(Notice::Named(event.0), Registering::Event { this: this.0, event: event.0, out: out.get() }))
}

/// 保護の知らせを始める。
fn protection_start(state: &Watching<'_>, args: (ComObject, Handle, Va)) -> Registered {
    adapter_start(state, Watch::Protection, args)
}

/// メモリの量の知らせを始める。
fn budget_start(state: &Watching<'_>, args: (ComObject, Handle, Va)) -> Registered {
    adapter_start(state, Watch::Budget, args)
}

/// 登録の方法の操作。
macro_rules! registering {
    ($($(#[$doc:meta])* $name:ident($args:ty) = $start:ident, $watch:ident;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Watching<'a>;
            type Ask = Notice;
            type Next = Registering;

            fn start(state: Watching<'_>, args: Self::Args) -> Registered {
                $start(&state, args)
            }

            fn resume(state: Watching<'_>, next: Registering, found: u32) -> Registered {
                resumed(state, Watch::$watch, next, found)
            }
        }
    )*};
}

registering! {
    /// IDXGIFactory2::RegisterStereoStatusWindow。
    ///
    /// # 契約
    /// - 拒む: 工場でない、書けない出力先
    /// - 後: 出力先か窓が NULL なら DXGI_ERROR_INVALID_CALL。無い窓は最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして同じ答え。登録済みの窓も同じ答え。他は番号を書き、窓へメッセージを積んで S_OK @test(sake_d3d11_core::object::watching::tests::a_target_registers_once) @test(sake::guests dxginotify::the_default_host_matches_windows)
    RegisterStereoWindow((ComObject, Hwnd, Param, Va)) = window_start, Stereo;
    /// IDXGIFactory2::RegisterOcclusionStatusWindow。
    ///
    /// # 契約
    /// - 拒む: 工場でない、書けない出力先
    /// - 後: [`RegisterStereoWindow`] と同じ答えを、隠れの知らせの番号で返す @test(sake_d3d11_core::object::watching::tests::a_target_registers_once) @test(sake::guests dxginotify::the_default_host_matches_windows)
    RegisterOcclusionWindow((ComObject, Hwnd, Param, Va)) = window_start, Occlusion;
    /// IDXGIFactory2::RegisterStereoStatusEvent。
    ///
    /// # 契約
    /// - 拒む: 工場でない、イベントでない物のハンドル、書けない出力先
    /// - 後: 出力先かハンドルが NULL なら DXGI_ERROR_INVALID_CALL。開いていないハンドルは最後のエラーを ERROR_INVALID_HANDLE にして同じ答え。登録済みのイベントも同じ答え。他は番号を書き、イベントを立てて S_OK @test(sake_d3d11_core::object::watching::tests::a_target_registers_once) @test(sake::guests dxginotify::the_default_host_matches_windows)
    RegisterStereoEvent((ComObject, Handle, Va)) = event_start, Stereo;
    /// IDXGIFactory2::RegisterOcclusionStatusEvent。
    ///
    /// # 契約
    /// - 拒む: 工場でない、イベントでない物のハンドル、書けない出力先
    /// - 後: [`RegisterStereoEvent`] と同じ答えを、隠れの知らせの番号で返す @test(sake_d3d11_core::object::watching::tests::a_target_registers_once) @test(sake::guests dxginotify::the_default_host_matches_windows)
    RegisterOcclusionEvent((ComObject, Handle, Va)) = event_start, Occlusion;
    /// IDXGIAdapter3::RegisterHardwareContentProtectionTeardownStatusEvent。
    ///
    /// # 契約
    /// - 拒む: アダプタでない、イベントでない物のハンドル、書けない出力先
    /// - 後: 出力先かハンドルが NULL か登録済みのイベントなら DXGI_ERROR_INVALID_CALL。開いていないハンドルは最後のエラーを ERROR_INVALID_HANDLE にして E_OUTOFMEMORY。他は番号を書いて S_OK、イベントは立てない @test(sake_d3d11_core::object::watching::tests::an_adapter_keeps_its_own_events) @test(sake::guests dxgilater::the_default_host_matches_windows)
    RegisterProtectionEvent((ComObject, Handle, Va)) = protection_start, Protection;
    /// IDXGIAdapter3::RegisterVideoMemoryBudgetChangeNotificationEvent。
    ///
    /// # 契約
    /// - 拒む: アダプタでない、イベントでない物のハンドル、書けない出力先
    /// - 後: 出力先かハンドルが NULL か登録済みのイベントなら DXGI_ERROR_INVALID_CALL。開いていないハンドルは最後のエラーを ERROR_INVALID_HANDLE にして同じ答え。他は番号を書き、イベントを立てて S_OK @test(sake_d3d11_core::object::watching::tests::an_adapter_keeps_its_own_events) @test(sake::guests dxgilater::the_default_host_matches_windows)
    RegisterBudgetEvent((ComObject, Handle, Va)) = budget_start, Budget;
}
