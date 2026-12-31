//! 流れの命令の語。

/// 分岐の始まり if。
pub(super) const IF: u32 = 0x28;
/// 分岐の終わり endif。
pub(super) const ENDIF: u32 = 0x2B;
/// 繰り返しの始まり loop。
pub(super) const LOOP: u32 = 0x1B;
/// 呼び出し call。
pub(super) const CALL: u32 = 0x19;
/// 呼び出し先からの戻り ret。
pub(super) const RET: u32 = 0x1C;
/// 繰り返しの終わり endloop。
pub(super) const ENDLOOP: u32 = 0x1D;
/// 呼び出し先の始まり label。
pub(super) const LABEL: u32 = 0x1E;
/// 繰り返しの番号 aL の語。
pub(super) const LOOP_COUNTER: u32 = 0xF0E4_0800;
