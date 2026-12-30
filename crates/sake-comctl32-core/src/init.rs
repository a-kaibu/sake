//! InitCommonControlsEx の決め方。

/// INITCOMMONCONTROLSEX の大きさ。
pub const SIZE: u32 = 8;

/// comctl32 5.82 が断る種類のビット (14 から 30)。
pub const REFUSED: u32 = 0x7FFF_C000;

/// 二度目の登録で最後のエラーを残す種類 (ビット 0 から 7)。
pub const EARLY: u32 = 0x0000_00FF;

/// 二度目の登録を測っていない種類 (ビット 8 から 13)。
pub const LATER: u32 = 0x0000_3F00;

/// InitCommonControlsEx の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// FALSE (最後のエラーを変えない)。
    Refuse,
    /// Windows で測っていない二度目の登録。
    Unmeasured,
    /// 登録して TRUE。`again` なら最後のエラーを ERROR_CLASS_ALREADY_EXISTS にする。
    Register {
        /// 登録した後の種類。
        registered: u32,
        /// ビット 0 から 7 の二度目の登録。
        again: bool,
    },
}

/// INITCOMMONCONTROLSEX の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 大きさ。
    pub size: u32,
    /// 種類。
    pub classes: u32,
}

/// InitCommonControlsEx の答えを、登録済みの種類 `registered` で決める。
///
/// # 契約
/// - 後: 大きさが 8 でないかビット 14 から 30 があれば `Refuse`、ビット 8 から 13 の二度目なら `Unmeasured`、他は種類を足して `Register` (ビット 0 から 7 の二度目なら `again`) @test(sake::guests commctl::the_default_host_matches_windows) @kani(comctl_init_decision)
#[must_use]
pub const fn decide(Asked { size, classes }: Asked, registered: u32) -> Decision {
    if size != SIZE || classes & REFUSED != 0 {
        return Decision::Refuse;
    }
    if registered & classes & LATER != 0 {
        return Decision::Unmeasured;
    }
    Decision::Register { registered: registered | classes, again: registered & classes & EARLY != 0 }
}

pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
