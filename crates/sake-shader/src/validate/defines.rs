//! 整数と真偽の定数の定義の検査。

use sake_save::Save;

use super::registers::{File, Target};
use super::{Fault, Step};

/// def の決めた整数と真偽の定数の番号の集まり。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Defines {
    /// 整数の定数 i#。
    integers: u32,
    /// 真偽の定数 b#。
    booleans: u32,
}

impl Defines {
    /// まだ定義の無い集まり。
    ///
    /// # 契約
    /// - 後: 何も決めていない @test(sake::guests d3d9flow::the_default_host_matches_windows)
    pub(super) const fn new() -> Defines {
        Defines { integers: 0, booleans: 0 }
    }

    /// 整数の定数の定義 (defi) を覚える。
    ///
    /// # 契約
    /// - 後: 番号が範囲の外か二度目ならその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Step)]
    pub(super) fn define_integer(&mut self, word: u32) -> Step {
        let Some(Target { register, mask: 15, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Integer {
            return Step::Unmeasured;
        }
        if register.index > 15 {
            return Step::fault(Fault::new(0x3DC, format!("Invalid constant integer (i#) register num: {}. Max allowed is 15.", register.index)));
        }
        if self.integers >> register.index & 1 != 0 {
            return Step::fault(Fault::new(0x257, format!("i{} already def'd in the shader. ", register.index)));
        }
        self.integers |= 1 << register.index;
        Step::fits(true)
    }

    /// 真偽の定数の定義 (defb) を覚える。
    ///
    /// # 契約
    /// - 後: 番号が範囲の外か、値が 0 と 1 でないか、二度目ならその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Step)]
    pub(super) fn define_boolean(&mut self, word: u32, value: u32) -> Step {
        let Some(Target { register, mask: 15, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Boolean {
            return Step::Unmeasured;
        }
        if register.index > 15 {
            return Step::fault(Fault::new(0x3F1, format!("Invalid constant bool (b#) register num: {}. Max allowed is 15.", register.index)));
        }
        let wrong = if value > 1 {
            vec![Fault::new(0x3E8, format!("b{} must only be defined as true (0x00000001) or false (0x00000000). ", register.index))]
        } else {
            Vec::new()
        };
        let twice = if self.booleans >> register.index & 1 == 0 {
            Vec::new()
        } else {
            vec![Fault::new(0x258, format!("b{} already def'd in the shader. ", register.index))]
        };
        self.booleans |= 1 << register.index;
        Step::gather(vec![wrong, twice])
    }
}
