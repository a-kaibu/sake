//! IDirectSoundBuffer::Play の引数の受け方。Windows 実機 guest/dsoundrandom.golden の matrix。

#[cfg(test)]
mod tests;

/// DSBPLAY_LOOPING。
const LOOPING: u32 = 1;
/// DSBPLAY_LOCHARDWARE。
const HARDWARE: u32 = 2;
/// DSBPLAY_ の定義のある旗の全部 (0x3F まで)。
const KNOWN: u32 = 0x3F;

/// バッファの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buffer {
    /// 一次バッファ。
    Primary,
    /// DSBCAPS_LOCDEFER を持つ二次バッファ: 鳴らす時に場所と声の取り方を選べる。
    Deferred,
    /// 他の二次バッファ。
    Plain,
}

/// 鳴らし始めない答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// E_INVALIDARG。
    InvalidArgument,
    /// DSERR_INVALIDCALL。
    InvalidCall,
    /// Windows で測っていない組。
    Unmeasured,
}

/// Play の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 予約の引数。
    pub reserved: u32,
    /// 優先度。
    pub priority: u32,
    /// 旗 (DSBPLAY)。
    pub flags: u32,
}

/// 引数の答え: 鳴らすなら繰り返すか。
///
/// # 契約
/// - 拒む: `reserved` が 0 でなければ E_INVALIDARG。一次バッファは優先度 0 の DSBPLAY_LOOPING だけ。LOCDEFER の無い二次バッファは
///   優先度 0 の 0 か DSBPLAY_LOOPING だけ。LOCDEFER のあるバッファは定義のない旗が E_INVALIDARG、DSBPLAY_LOCHARDWARE が
///   DSERR_INVALIDCALL で、両方は `Unmeasured`
/// - 後: 繰り返すのは DSBPLAY_LOOPING が立つ時 (Windows 実機 guest/dsoundrandom.golden) @kani(dsound_play)
pub const fn looping(buffer: Buffer, asked: Asked) -> Result<bool, Refusal> {
    let Asked { reserved, priority, flags } = asked;
    if reserved != 0 {
        return Err(Refusal::InvalidArgument);
    }
    let accepted = match buffer {
        Buffer::Primary => priority == 0 && flags == LOOPING,
        Buffer::Plain => priority == 0 && flags <= LOOPING,
        Buffer::Deferred => match (flags & !KNOWN != 0, flags & HARDWARE != 0) {
            (true, true) => return Err(Refusal::Unmeasured),
            (false, true) => return Err(Refusal::InvalidCall),
            (unknown, false) => !unknown,
        },
    };
    if accepted { Ok(flags & LOOPING != 0) } else { Err(Refusal::InvalidArgument) }
}
