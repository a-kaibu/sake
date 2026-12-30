//! ジョイスティックの関数の表。処理は [`sake_winmm_core::joystick`]。

use sake::win::api::{Api, api};
use sake_winmm_core::joystick::{joy_get_dev_caps_a, joy_get_num_devs, joy_get_pos_ex};

use super::views::{guest, stateless};

/// ジョイスティックの関数。
pub static APIS: [Api; 3] = [
    api!(Winmm, "joyGetNumDevs", narrow pure(stateless) joy_get_num_devs),
    api!(Winmm, "joyGetPosEx", narrow pure(stateless) joy_get_pos_ex, loads Joystick),
    api!(Winmm, "joyGetDevCapsA", narrow pure(guest) joy_get_dev_caps_a, loads Unmeasured),
];
