//! `personality` (personality(2)): 呼んだスレッドの振る舞いの旗の判断。
//!
//! sake は番地を乱さない 32 ビットと Arm64 の機械なので、`PER_LINUX`・`PER_LINUX32` と `ADDR_NO_RANDOMIZE` はどう組んでも
//! 動きが同じ。他の旗は、uname の答えや番地の割り当てを変えるので、受け付けない。

/// 旗を変えずに、今の値だけを尋ねる値。
const ASK: u32 = u32::MAX;
/// 32 ビットのプログラムの振る舞い (`PER_LINUX32`)。
const THIRTY_TWO: u32 = 0x0008;
/// 番地を乱さない旗 (`ADDR_NO_RANDOMIZE`)。
const UNSHUFFLED: u32 = 0x0004_0000;

/// スレッドの持つ振る舞いの旗。始めは `PER_LINUX` で、写したスレッドと実行し直したプログラムに引き継ぐ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Persona(u32);

impl Persona {
    /// `personality(asked)` を呼んだ後の旗。呼び出しの答えは、呼ぶ前の [`Persona::value`]。
    ///
    /// # 契約
    /// - 後: 尋ねるだけなら同じ旗、受け付ける旗なら `asked`、動きの変わる旗を含めば `None` @test(sake-linux-core persona::tests::only_flags_without_effect_are_kept)
    #[must_use]
    pub const fn asked(self, asked: u32) -> Option<Persona> {
        match asked {
            ASK => Some(self),
            flags if flags & !(THIRTY_TWO | UNSHUFFLED) == 0 => Some(Persona(flags)),
            _ => None,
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
