//! 生の入力 (WM_INPUT) の中身と、RAWINPUT の並び。

#[cfg(kani)]
mod proofs;

use sake_host::Button;
use sake_input_core::key::{Scan, Vk};
use sake_save::Save;

use crate::input::{WM_KEYDOWN, WM_KEYUP};
use crate::rawwords::{scan_word, transition, upper_word, wheel_word};

/// sake の機械のマウスの、生の入力の機器のハンドル。
pub const MOUSE_DEVICE: u32 = 0x0001_0043;
/// sake の機械のキーボードの、生の入力の機器のハンドル。
pub const KEYBOARD_DEVICE: u32 = 0x0001_0041;
/// RIM_TYPEMOUSE。
pub const TYPE_MOUSE: u32 = 0;
/// RIM_TYPEKEYBOARD。
pub const TYPE_KEYBOARD: u32 = 1;
/// ホイールの usButtonFlags (RI_MOUSE_WHEEL)。
const WHEEL: u32 = 0x0400;
/// 離したキーの Flags (RI_KEY_BREAK)。
const BREAK: u32 = 1;
/// 拡張キーの Flags (RI_KEY_E0)。
const EXTENDED: u32 = 2;

/// 出来事を出したもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Origin {
    /// ホストの機器。
    Device,
    /// SendInput。値は dwExtraInfo。
    Sent(u32),
}

impl Origin {
    /// メッセージの付け足しの値 (GetMessageExtraInfo)。
    ///
    /// # 契約
    /// - 後: SendInput なら渡された値、機器なら 0 @kani(raw_data_layout)
    #[must_use]
    pub const fn extra(self) -> u32 {
        match self {
            Origin::Device => 0,
            Origin::Sent(extra) => extra,
        }
    }

    /// RAWINPUTHEADER の機器のハンドル。
    ///
    /// # 契約
    /// - 後: SendInput なら 0、機器なら `device` @kani(raw_data_layout)
    const fn device(self, device: u32) -> u32 {
        match self {
            Origin::Device => device,
            Origin::Sent(_) => 0,
        }
    }
}

/// WM_INPUT の中身一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Raw {
    /// マウス (RAWMOUSE)。
    Mouse {
        /// 出したもの。
        origin: Origin,
        /// usButtonFlags (下の 16 ビット) と usButtonData (上の 16 ビット)。
        buttons: u32,
        /// 横の動き。
        dx: i32,
        /// 縦の動き。
        dy: i32,
    },
    /// キーボード (RAWKEYBOARD)。
    Key {
        /// 出したもの。
        origin: Origin,
        /// 仮想キー。
        vk: Vk,
        /// 走査コード。
        scan: Scan,
        /// 押したか。
        down: bool,
    },
}

/// ボタンの usButtonFlags (RI_MOUSE_*_DOWN・RI_MOUSE_*_UP)。
///
/// # 契約
/// - 後: 左・右・中の順に 1・4・16、離したらその倍 @kani(raw_data_layout) @test(sake::guests rawmsg::the_default_host_matches_windows)
#[must_use]
pub const fn button_flags(button: Button, down: bool) -> u32 {
    let base = match button {
        Button::Left => 0x01,
        Button::Right => 0x04,
        Button::Middle => 0x10,
    };
    transition(base, down)
}

/// ホイールの usButtonFlags と、上の 16 ビットの量。
///
/// # 契約
/// - 後: 下の 16 ビットは RI_MOUSE_WHEEL、上は量 @kani(raw_data_layout) @test(sake::guests rawmsg::the_default_host_matches_windows)
#[must_use]
pub fn wheel_flags(delta: i16) -> u32 {
    wheel_word(delta, WHEEL)
}

impl Raw {
    /// 出したもの。
    ///
    /// # 契約
    /// - 後: 作ったときの出したもの @kani(raw_data_layout)
    #[must_use]
    pub const fn origin(self) -> Origin {
        match self {
            Raw::Mouse { origin, .. } | Raw::Key { origin, .. } => origin,
        }
    }

    /// RAWINPUT の語。
    ///
    /// # 契約
    /// - 後: RAWINPUTHEADER (種類・大きさ・機器・0) の後に、マウスは RAWMOUSE の 6 語、キーは RAWKEYBOARD の 4 語 (走査コードと旗、仮想キー、WM_KEYDOWN か WM_KEYUP、付け足しの値)。使わない語は 0 @kani(raw_data_layout) @test(sake::guests rawmsg::the_default_host_matches_windows)
    #[must_use]
    pub fn words(self) -> [u32; 10] {
        match self {
            Raw::Mouse { origin, buttons, dx, dy } => {
                [TYPE_MOUSE, self.size(), origin.device(MOUSE_DEVICE), 0, 0, buttons, 0, dx.cast_unsigned(), dy.cast_unsigned(), origin.extra()]
            }
            Raw::Key { origin, vk, scan, down } => {
                let flags = if down { 0 } else { BREAK } | if scan.extended { EXTENDED } else { 0 };
                let message = if down { WM_KEYDOWN } else { WM_KEYUP };
                [TYPE_KEYBOARD, self.size(), origin.device(KEYBOARD_DEVICE), 0, scan_word(scan.code, flags), upper_word(vk.0), message, origin.extra(), 0, 0]
            }
        }
    }

    /// GetRawInputBuffer の書く 64 ビットの並びの RAWINPUT (32 ビットのプログラムも WOW64 でこの並びを受ける)。
    ///
    /// # 契約
    /// - 後: 見出し (種類・大きさ・8 バイトの機器・8 バイトの wParam) の後に [`Raw::words`] の中身。大きさは [`Raw::size`] に 8 を足した値 @test(sake::guests rawbuffer::the_default_host_matches_windows) @test(buffers_keep_the_rules)
    #[must_use]
    pub fn wide_bytes(self, wparam: u64) -> Vec<u8> {
        let words = self.words();
        let [kind, size, device, ..] = words;
        let body = match self {
            Raw::Mouse { .. } => 6,
            Raw::Key { .. } => 4,
        };
        let header = [kind, size.saturating_add(8), device, 0];
        let header = header.into_iter().flat_map(u32::to_le_bytes).chain(wparam.to_le_bytes());
        header.chain(words.into_iter().skip(4).take(body).flat_map(u32::to_le_bytes)).collect()
    }

    /// RAWINPUT の大きさ (dwSize)。
    ///
    /// # 契約
    /// - 後: マウスは 40、キーは 32 @kani(raw_data_layout) @test(sake::guests rawmsg::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 40 || v == 32})]
    pub const fn size(self) -> u32 {
        match self {
            Raw::Mouse { .. } => 40,
            Raw::Key { .. } => 32,
        }
    }
}
