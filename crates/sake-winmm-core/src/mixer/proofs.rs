//! ミキサーの受ける呼び出しの形の証明。Windows 実機との照合は guest/mixer.c と guest/dxsound.c の縦断試験。

use super::controls::{selection, single_value};
use super::notified;

/// 知らせる相手は CALLBACK_WINDOW のウィンドウだけで、旗 0 は相手も渡す値も無いときだけ受ける。
#[kani::proof]
#[kani::unwind(1)]
fn mixer_open_window() {
    let (callback, instance, flags): (u64, u64, u32) = (kani::any(), kani::any(), kani::any());
    let window = notified(callback, instance, flags);
    assert_eq!(window.is_some(), instance == 0 && ((flags == 0x1_0000 && callback <= 0xFFFF_FFFF) || (flags == 0 && callback == 0)));
    assert!(window.is_none_or(|window| u64::from(window) == callback));
}

/// 値の形は四語のどれが違っても受けない。
#[kani::proof]
#[kani::unwind(1)]
fn mixer_details_form() {
    let (len, words): (u32, [u32; 4]) = (kani::any(), kani::any());
    let [size, channels, multiple, value] = words;
    assert_eq!(single_value(len, words), (size, channels, multiple, value) == (len, 1, 0, 4));
}

/// 線の制御は測った大きさの、全てか種類で一つを選ぶ問いだけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn mixer_controls_form() {
    let (len, sizes, flags): (u32, [u32; 2], u32) = (kani::any(), kani::any(), kani::any());
    let [size, control] = sizes;
    let answer = selection([len, 148], sizes, flags);
    assert_eq!(answer.is_ok(), size == len && control == 148 && (flags == 0 || flags == 2));
    assert_eq!(answer == Ok(true), size == len && control == 148 && flags == 2);
}
