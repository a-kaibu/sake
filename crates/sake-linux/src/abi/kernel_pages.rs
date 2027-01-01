//! カーネルが実行を始めるときにプロセスに置くページ (vDSO と、それが読むデータ)。

use super::Abi;

/// カーネルがプロセスに置くページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelPages {
    /// データのページのバイト数。
    pub data: u64,
    /// 命令のページのバイト数。
    pub code: u64,
    /// 命令のページの先頭の命令 (シグナルの関数から戻る呼び出し)。
    pub entry: &'static [u8],
}

impl Abi {
    /// カーネルがプロセスに置くページ。戻る関数を必ず指定させる CPU は `None`。
    ///
    /// # 契約
    /// - 後: Arm64 は 4 ページのデータと 2 ページの命令で、命令の先頭は `mov x8, #139` (rt_sigreturn) と `svc #0`
    ///   @test(only_arm64_places_kernel_pages)
    #[must_use]
    pub const fn kernel_pages(self) -> Option<KernelPages> {
        match self {
            Abi::Arm64 => Some(KernelPages { data: 0x4000, code: 0x2000, entry: &[0x68, 0x11, 0x80, 0xD2, 0x01, 0x00, 0x00, 0xD4] }),
            Abi::I386 | Abi::X64 => None,
        }
    }
}
