//! 旗の欄の取り出し。

#[cfg(kani)]
mod proofs;

/// waveOutOpen の旗の知らせ方の欄 (CALLBACK_TYPEMASK)。
const CALLBACK_TYPE: u32 = 0x0007_0000;
/// MCI の旗の MCI_WAIT。
pub const WAIT: u32 = 0x0000_0002;

/// waveOutOpen の知らせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallbackKind {
    /// 知らせない。
    Nothing,
    /// ウィンドウへ投函する。
    Window,
    /// スレッドへ投函する。
    Thread,
    /// 手続きを呼ぶ。
    Function,
    /// イベントを立てる。
    Event,
}

/// waveOutOpen の旗 `flags` の知らせ方。知らせ方の欄が CALLBACK_WINDOW・THREAD・FUNCTION・EVENT でなければ知らせない
/// (guest/waveopen.golden)。
///
/// # 契約
/// - 後: 知らせ方の欄だけで決まる @kani(winmm_flag_fields)
#[must_use]
pub const fn callback_kind(flags: u32) -> CallbackKind {
    match flags & CALLBACK_TYPE {
        0x0001_0000 => CallbackKind::Window,
        0x0002_0000 => CallbackKind::Thread,
        0x0003_0000 => CallbackKind::Function,
        0x0005_0000 => CallbackKind::Event,
        _ => CallbackKind::Nothing,
    }
}

/// waveOutOpen が受けない指定のビット (guest/waveopen.golden)。
const UNACCEPTED: u32 = 0x0000_7E00;

/// 旗 `flags` に waveOutOpen が受けないビットがある。
///
/// # 契約
/// - 後: 受けないビットのどれかがあるときだけ true @kani(winmm_flag_fields)
#[must_use]
pub const fn unaccepted(flags: u32) -> bool {
    flags & UNACCEPTED != 0
}

/// MCI の命令の旗の、待ち方の他。
///
/// # 契約
/// - 後: MCI_WAIT だけを下ろした旗 @kani(winmm_flag_fields)
#[must_use]
pub const fn without_wait(flags: u32) -> u32 {
    flags & !WAIT
}
