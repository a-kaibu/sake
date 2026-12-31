//! `NSApplication` の、値を返すだけのメソッド。

use sake_mac_core::appkit::library::{Application, Class};

use super::{App, argument, receiver};
use crate::calls::Stop;

/// `this` に送られた `method` の答え。
pub(super) fn application(state: &mut App, this: u64, method: Application, value: u64) -> Result<u64, Stop> {
    if method == Application::Shared {
        // (クラスへ送るメソッドは、`NSApplication` そのものだけが受ける。下のクラスの一つだけのアプリは作り方が違う)
        if this != state.class(Class::Application)? {
            return Err(receiver());
        }
        return Ok(state.page.shared);
    }
    if this != state.page.shared {
        return Err(receiver());
    }
    match method {
        Application::SetDelegate => {
            state.delegate = value;
            Ok(0)
        }
        // (`run` に入る前の `stop:` は測っていない)
        Application::Stop => {
            if !state.lifecycle.stop() {
                return Err(argument());
            }
            Ok(0)
        }
        Application::IsRunning => Ok(u64::from(state.lifecycle.running())),
        Application::Delegate => Ok(state.delegate),
        // (測ったのは普通のアプリ (0) だけ)
        Application::SetActivationPolicy | Application::Shared => {
            if value != 0 {
                return Err(argument());
            }
            Ok(1)
        }
    }
}
