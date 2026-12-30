//! mmio の関数がシェルに頼むことと、その済み方。

use sake_winapi::error::WinError;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::Ask;

/// kernel32 の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    /// CreateFileA。
    CreateFile,
    /// GetFileAttributesA。
    GetFileAttributes,
    /// DeleteFileA。
    DeleteFile,
    /// GetFullPathNameA。
    GetFullPathName,
    /// ReadFile。
    ReadFile,
    /// WriteFile。
    WriteFile,
    /// SetFilePointer。
    SetFilePointer,
    /// CloseHandle。
    CloseHandle,
}

impl Kernel {
    /// 関数の名前。
    ///
    /// # 契約
    /// - 後: kernel32 の書き出す名前 @test(prop_kernel_names_are_the_exported_names)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Kernel::CreateFile => "CreateFileA",
            Kernel::GetFileAttributes => "GetFileAttributesA",
            Kernel::DeleteFile => "DeleteFileA",
            Kernel::GetFullPathName => "GetFullPathNameA",
            Kernel::ReadFile => "ReadFile",
            Kernel::WriteFile => "WriteFile",
            Kernel::SetFilePointer => "SetFilePointer",
            Kernel::CloseHandle => "CloseHandle",
        }
    }
}

/// プロセスのヒープへの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// この大きさを取る。
    Take(u32),
    /// `at` のブロックを `size` バイトにする。
    Resize {
        /// 番地。
        at: u32,
        /// 新しい大きさ。
        size: u32,
    },
    /// 放す。
    Free(u32),
}

/// シェルに頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 呼び手の手続きを呼ぶ。
    Procedure(Invoke),
    /// kernel32 の関数を呼ぶ。
    Kernel {
        /// 関数。
        function: Kernel,
        /// 引数。
        args: Vec<Argument>,
    },
    /// winmm の中の 'MEM ' か 'DOS ' の手続きの番地。
    Gate {
        /// 'MEM ' の手続きか。
        memory: bool,
    },
    /// プロセスのヒープ。
    Heap(Block),
    /// 最後のエラーを変える。
    Error(WinError),
    /// 名前のファイルを探す。無ければ最後のエラーを無い訳にする。
    Search(Vec<u8>),
}

/// [`Reach`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reached {
    /// 呼んだ関数の戻り。
    Returned(Returned),
    /// 手続きの番地。
    Gate(u32),
    /// 取ったか伸ばしたブロック (取れなければ 0)。
    Block(u32),
    /// ブロックを放せたか。
    Freed(bool),
    /// 最後のエラーを変えた。
    Set,
    /// 見つけた完全な名前か、無い訳。
    Found(Result<Vec<u8>, WinError>),
}

impl Ask for Reach {
    type Reply = Reached;
}
