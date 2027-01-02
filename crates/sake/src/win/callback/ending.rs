//! スレッドとプロセスの終わりの続き。

use sake_save::Save;

/// スレッドかプロセスの終わり (FLS の後始末の後に DLL へ知らせて終える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Ending {
    /// DLL_THREAD_DETACH を知らせてスレッドをこの終了コードで終える。
    Thread(u32),
    /// DLL_PROCESS_DETACH を知らせてプロセスをこの終了コードで終える。
    Process(u32),
}

/// 知らせ終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// スレッドの開始関数 (最初のスレッドなら実行ファイルの入口) へ移る。
    Start,
    /// スレッド (DLL_THREAD_DETACH) かプロセス (DLL_PROCESS_DETACH) をこの終了コードで終わらせる。
    Exit(u32),
}
