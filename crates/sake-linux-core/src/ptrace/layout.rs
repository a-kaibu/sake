//! 追われるプロセスの CPU の形で変わること: 番号の意味、`struct user` の欄、命令の接頭辞。

/// AUDIT_ARCH_I386。
const AUDIT_ARCH_I386: u32 = 0x4000_0003;
/// AUDIT_ARCH_X86_64。
const AUDIT_ARCH_X86_64: u32 = 0xC000_003E;
/// AUDIT_ARCH_AARCH64。
const AUDIT_ARCH_AARCH64: u32 = 0xC000_00B7;

/// 追われるプロセスの CPU の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// 32 ビットの x86。
    I386,
    /// x86-64。
    X64,
    /// Arm64。
    Arm64,
}

impl Layout {
    /// AUDIT_ARCH の番号。
    ///
    /// # 契約
    /// - 後: 形の番号 @test(ptrace_behaves_like_linux)
    #[must_use]
    pub const fn architecture(self) -> u32 {
        match self {
            Layout::I386 => AUDIT_ARCH_I386,
            Layout::X64 => AUDIT_ARCH_X86_64,
            Layout::Arm64 => AUDIT_ARCH_AARCH64,
        }
    }

    /// 命令の並び `code` の始めの命令が、フラグを丸ごと積み戻す (popf・iret) か。一命令ごとの実行で立てた TF は、その命令の後は
    /// プログラム自身のものになる (Linux の `is_setting_trap_flag`)。
    ///
    /// # 契約
    /// - 後: x86 で接頭辞 (x86-64 は REX も) を飛ばした先の命令が popf (0x9D) か iret (0xCF) のときだけ真。Arm64 は常に偽 @test(sake-linux-core ptrace::tests::only_popf_and_iret_load_the_trap_flag)
    #[must_use]
    pub fn loads_flags(self, code: &[u8]) -> bool {
        if self == Layout::Arm64 {
            return false;
        }
        let prefix = |byte: u8| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3) || (self == Layout::X64 && matches!(byte, 0x40..=0x4F));
        let opcode = code.iter().find(|byte| !prefix(**byte));
        matches!(opcode, Some(0x9D | 0xCF))
    }
}
