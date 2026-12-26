//! dinput.h の、オブジェクトの種類の GUID。

use sake_num::guid;

/// GUID_Key。
pub const KEY: [u8; 16] = guid(0x5572_8220, 0xD33C, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00]);

/// GUID_Button。
pub const BUTTON: [u8; 16] = axis(0xA36D_02F0);

/// GUID_XAxis・GUID_YAxis・GUID_ZAxis。
pub const AXES: [[u8; 16]; 3] = [axis(0xA36D_02E0), axis(0xA36D_02E1), axis(0xA36D_02E2)];

/// 最初の語が `data1` の、軸の GUID。
const fn axis(data1: u32) -> [u8; 16] {
    guid(data1, 0xC9F3, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00])
}
