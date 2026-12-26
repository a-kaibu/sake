//! SendNotifyMessageA・SendNotifyMessageW が同じスレッドのウィンドウへ知らせずに断る番号
//! (CI の Windows 実機 guest/wideclass.golden の sweep: 0 から 0x3FF を lParam 0 で測った。A と W は同じ)。
//!
//! PostMessage の決まりとは違う: ポインタを渡すメッセージは ERROR_MESSAGE_SYNC_ONLY の他に、最後のエラーを
//! 変えずに断るものと、別の値で断るものがある。

#[cfg(test)]
mod tests;

/// ERROR_MESSAGE_SYNC_ONLY で断る番号の範囲。
const SYNC_ONLY: [(u32, u32); 43] = [(0x001, 0x001), (0x00C, 0x00E), (0x014, 0x014), (0x01A, 0x01B), (0x027, 0x027), (0x031, 0x031), (0x059, 0x059), (0x085, 0x085), (0x087, 0x087), (0x090, 0x090), (0x0B0, 0x0B0), (0x0B2, 0x0B2), (0x0C2, 0x0C2), (0x0CB, 0x0CB), (0x0E3, 0x0E3), (0x108, 0x108), (0x10A, 0x10A), (0x110, 0x110), (0x132, 0x138), (0x140, 0x140), (0x143, 0x143), (0x149, 0x14A), (0x14C, 0x14D), (0x152, 0x152), (0x158, 0x158), (0x180, 0x181), (0x18A, 0x18A), (0x18C, 0x18C), (0x18F, 0x18F), (0x191, 0x192), (0x196, 0x196), (0x1A2, 0x1A2), (0x1AA, 0x1AD), (0x1B2, 0x1B2), (0x1EB, 0x1EB), (0x210, 0x210), (0x229, 0x229), (0x281, 0x281), (0x283, 0x283), (0x288, 0x288), (0x2E1, 0x2E3), (0x2E5, 0x2E5), (0x2FA, 0x2FA)];
/// 最後のエラーを変えずに断る番号の範囲。
const SILENT: [(u32, u32); 44] = [(0x024, 0x024), (0x02B, 0x02D), (0x038, 0x03A), (0x03C, 0x03C), (0x046, 0x047), (0x049, 0x04A), (0x053, 0x053), (0x05A, 0x05A), (0x070, 0x070), (0x07C, 0x07D), (0x081, 0x081), (0x083, 0x083), (0x08B, 0x08C), (0x091, 0x095), (0x0B3, 0x0B4), (0x0C4, 0x0C4), (0x0E9, 0x0EB), (0x11B, 0x11B), (0x124, 0x124), (0x164, 0x164), (0x213, 0x214), (0x216, 0x216), (0x220, 0x220), (0x22A, 0x22B), (0x22D, 0x22F), (0x238, 0x23D), (0x250, 0x250), (0x2C8, 0x2C9), (0x2E0, 0x2E0), (0x2E4, 0x2E4), (0x2E6, 0x2E6), (0x2FB, 0x2FB), (0x309, 0x309), (0x30B, 0x30B), (0x314, 0x314), (0x324, 0x325), (0x329, 0x329), (0x32C, 0x32F), (0x33F, 0x33F), (0x343, 0x343), (0x345, 0x345), (0x347, 0x347), (0x3E2, 0x3E3), (0x3E5, 0x3E8)];
/// 他の最後のエラーで断る番号の範囲と値。
const OTHER: [((u32, u32), Refusal); 12] = [((0x119, 0x119), Refusal::InvalidParameter), ((0x240, 0x24C), Refusal::InvalidParameter), ((0x24E, 0x24F), Refusal::InvalidParameter), ((0x251, 0x257), Refusal::InvalidParameter), ((0x30C, 0x30C), Refusal::InvalidParameter), ((0x11A, 0x11A), Refusal::InvalidAddress), ((0x24D, 0x24D), Refusal::InvalidAddress), ((0x11C, 0x11C), Refusal::AccessDenied), ((0x341, 0x342), Refusal::AccessDenied), ((0x344, 0x344), Refusal::AccessDenied), ((0x346, 0x346), Refusal::AccessDenied), ((0x3E0, 0x3E0), Refusal::InvalidWindowHandle)];
/// 断る最後のエラーの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// ERROR_MESSAGE_SYNC_ONLY。
    SyncOnly,
    /// ERROR_INVALID_PARAMETER。
    InvalidParameter,
    /// ERROR_INVALID_ADDRESS。
    InvalidAddress,
    /// ERROR_ACCESS_DENIED。
    AccessDenied,
    /// ERROR_INVALID_WINDOW_HANDLE。
    InvalidWindowHandle,
}

/// 知らせの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notify {
    /// 手続きへ知らせる。
    Sends,
    /// 知らせずに、この最後のエラーで FALSE。
    Fails(Refusal),
    /// 知らせずに、最後のエラーを変えずに FALSE。
    FailsSilently,
    /// NULL でない lParam の答えは測っていない。
    Unmeasured,
}

/// SendMessageTimeout の知っている旗 (SMTO_BLOCK・SMTO_ABORTIFHUNG・SMTO_NOTIMEOUTIFNOTHUNG)。
const TIMEOUT_FLAGS: u32 = 0x1 | 0x2 | 0x8;

/// SendMessageTimeout の旗が知っているものだけか。
#[must_use]
pub const fn timeout_flags_known(flags: u32) -> bool {
    flags & !TIMEOUT_FLAGS == 0
}

/// 番号 `number` が範囲の一つに入るか。
const fn within(number: u32, (first, last): (u32, u32)) -> bool {
    first <= number && number <= last
}

/// 番号と lParam の知らせの答え。`null` は lParam が 0 か。
#[must_use]
pub fn notify(number: u32, null: bool) -> Notify {
    // ERROR_MESSAGE_SYNC_ONLY は lParam の指す文字があっても同じ (guest/wideclass.golden の notify.text)。
    for range in SYNC_ONLY {
        if within(number, range) {
            return Notify::Fails(Refusal::SyncOnly);
        }
    }
    let mut refused = None;
    for range in SILENT {
        if within(number, range) {
            refused = Some(Notify::FailsSilently);
        }
    }
    for (range, error) in OTHER {
        if within(number, range) {
            refused = Some(Notify::Fails(error));
        }
    }
    match refused {
        None => Notify::Sends,
        Some(answer) if null => answer,
        Some(_) => Notify::Unmeasured,
    }
}
