//! `personality` (personality(2)): 呼んだスレッドの振る舞いの旗の判断。
//!
//! sake は番地を乱さないので、`PER_LINUX` と `ADDR_NO_RANDOMIZE` はどう組んでも動きが同じ。32 ビットの CPU と x86-64 では
//! `PER_LINUX32` も同じ。Arm64 は 32 ビットのプログラムを動かさないので、`PER_LINUX32` を EINVAL で断る。他の旗は、uname の
//! 答えや番地の割り当てを変えるので、受け付けない。

/// 旗を変えずに、今の値だけを尋ねる値。
const ASK: u32 = u32::MAX;
/// 振る舞いの種類を表す下の 8 ビット (`PER_MASK`)。
const KIND: u32 = 0x00ff;
/// 32 ビットのプログラムの振る舞い (`PER_LINUX32`)。
const THIRTY_TWO: u32 = 0x0008;
/// 番地を乱さない旗 (`ADDR_NO_RANDOMIZE`)。
const UNSHUFFLED: u32 = 0x0004_0000;

/// 機械が 32 ビットの振る舞い (`PER_LINUX32`) を置けるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThirtyTwo {
    /// 置ける。
    Available,
    /// 32 ビットのプログラムを動かさない機械なので置けない。
    Absent,
}

/// `personality` の判断。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 呼んだ後の旗。
    Kept(Persona),
    /// この機械では置けないので EINVAL で断り、旗は変えない。
    Refused,
    /// 動きの変わる旗を含む。
    Beyond,
}

/// スレッドの持つ振る舞いの旗。始めは `PER_LINUX` で、写したスレッドと実行し直したプログラムに引き継ぐ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Persona(u32);

impl Persona {
    /// `personality(asked)` を呼んだ後の旗。呼び出しの答えは、呼ぶ前の [`Persona::value`]。
    ///
    /// # 契約
    /// - 後: 尋ねるだけなら同じ旗。下の 8 ビットが `PER_LINUX32` で機械が置けなければ [`Asked::Refused`]。他は、受け付ける旗なら
    ///   `asked`、動きの変わる旗を含めば [`Asked::Beyond`] @test(sake-linux-core persona::tests::only_flags_without_effect_are_kept)
    #[must_use]
    pub const fn asked(self, asked: u32, thirty_two: ThirtyTwo) -> Asked {
        match asked {
            ASK => Asked::Kept(self),
            flags if flags & KIND == THIRTY_TWO && matches!(thirty_two, ThirtyTwo::Absent) => Asked::Refused,
            flags if flags & !(THIRTY_TWO | UNSHUFFLED) == 0 => Asked::Kept(Persona(flags)),
            _ => Asked::Beyond,
        }
    }

    /// 旗の値。
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests;
