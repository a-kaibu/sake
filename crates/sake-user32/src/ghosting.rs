//! 応答しない窓の幽霊: DisableProcessWindowsGhosting。
//!
//! Windows は応答しない (メッセージを取りに来ない) トップレベルの窓を、動かせる幽霊の窓に替える。この関数はプロセスで
//! それを止める。sake は幽霊の窓を作らない (窓が応答するかを時間で決めない) ので、止める働きは何も変えない。Windows 実機
//! (guest/noghost.golden、808) では何度呼んでも最後のエラーを変えない。

use sake::win::api::Api;

/// 幽霊の窓の関数。
pub static APIS: [Api; 1] = [
    row!(User32, "DisableProcessWindowsGhosting", narrow pure(crate::desktop::nothing) sake_user32_core::fixed::disable_ghosting, crate::frame::FirstUse::UNMEASURED),
];
