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

    /// `byte` が x86 の接頭辞 (x86-64 は REX も) か。
    const fn prefixes(self, byte: u8) -> bool {
        match byte {
            0x26 | 0x2E | 0x36 | 0x3E | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3 => true,
            0x40..=0x4F => matches!(self, Layout::X64),
            _ => false,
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
        let opcode = code.iter().find(|byte| !self.prefixes(**byte));
        matches!(opcode, Some(0x9D | 0xCF))
    }

    /// `struct user` の位置 `offset` のデバッグレジスタの番号 (`u_debugreg` の 8 語)。その外か、x86 でなければ `None`。
    ///
    /// # 契約
    /// - 後: i386 は 252 から 4 バイトごと、x86-64 は 848 から 8 バイトごと @test(sake-linux-core ptrace::hardware::tests::debug_registers_are_in_struct_user)
    #[must_use]
    pub const fn debug_register(self, offset: u64) -> Option<u64> {
        let (first, word) = match self {
            Layout::I386 => (252, 4),
            Layout::X64 => (848, 8),
            Layout::Arm64 => return None,
        };
        let Some(within) = offset.checked_sub(first) else { return None };
        let Some(index) = within.checked_div(word) else { return None };
        if index < 8 { Some(index) } else { None }
    }

    /// ブレークポイントと監視点の番地の上限。
    ///
    /// # 契約
    /// - 後: x86-64 は利用者の番地の終わり、他は 64 ビットの数の終わり @test(sake-linux-core ptrace::hardware::tests::debug_registers_are_in_struct_user)
    #[must_use]
    pub const fn breakpoint_limit(self) -> u64 {
        match self {
            Layout::X64 => 0x7FFF_FFFF_F000,
            Layout::I386 | Layout::Arm64 => u64::MAX,
        }
    }

    /// 命令の並び `code` の始めの命令が、繰り返しの接頭辞のある文字列命令か。一回ごとに命令の先頭へ戻る。
    ///
    /// # 契約
    /// - 後: 接頭辞に 0xF2 か 0xF3 があり、命令コードが ins・outs・movs・cmps・stos・lods・scas のときだけ真 @test(sake-linux-core ptrace::hardware::tests::only_repeated_string_instructions_repeat)
    #[must_use]
    pub fn repeats(self, code: &[u8]) -> bool {
        let mut rest = code.iter().skip_while(|byte| self.prefixes(**byte));
        let prefixes = code.len().saturating_sub(rest.clone().count());
        self != Layout::Arm64 && code.iter().take(prefixes).any(|byte| matches!(byte, 0xF2 | 0xF3)) && matches!(rest.next(), Some(0x6C..=0x6F | 0xA4..=0xA7 | 0xAA..=0xAF))
    }

}
