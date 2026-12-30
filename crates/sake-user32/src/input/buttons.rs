//! マウスのボタンの左右: SwapMouseButton。
//!
//! Windows 実機 (guest/swapbutton.golden、808): 入れ替えていない機械で SwapMouseButton(FALSE) は前の状態 0 (入れ替えて
//! いない) を返し、最後のエラーを変えず、プロセスで一度だけの GetSystemMetrics の準備も済ませない。sake のホストは左右を
//! 入れ替えない機械で、TRUE (左右を入れ替える) は測っていないので断る。断るので、入れ替えた状態は生じない。

use sake::win::api::Api;

/// マウスのボタンの関数。
pub static APIS: [Api; 1] = [
    row!(User32, "SwapMouseButton", narrow pure(crate::desktop::nothing) sake_user32_core::fixed::swap_mouse_button, crate::frame::FirstUse::CALLED),
];
