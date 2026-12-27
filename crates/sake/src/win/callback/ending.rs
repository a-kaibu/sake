//! スレッドとプロセスの終わりの続き。

use sake_save::Save;

/// FLS の後始末の関数の呼び出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct FlsCleanup {
    /// 後始末の関数 (`FlsAlloc` に渡したもの)。
    #[save(1)]
    pub function: u32,
    /// 渡す値 (スレッドがその番号に置いた 0 でない値)。
    #[save(2)]
    pub value: u64,
}

/// FLS の後始末を呼び終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum FlsDone {
    /// 関数 (`FlsFree`) の結果としてこの値を返す。
    #[save(1)]
    Return(#[save(1)] u32),
    /// 眠っているファイバー (記録の番地) を消す続き (`DeleteFiber`)。
    #[save(2)]
    Fiber(#[save(1)] u32),
    /// スレッドかプロセスの終わりの続き。
    #[save(3)]
    End(#[save(1)] Ending),
}

/// スレッドかプロセスの終わり (FLS の後始末の後に DLL へ知らせて終える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Ending {
    /// DLL_THREAD_DETACH を知らせてスレッドをこの終了コードで終える。
    #[save(1)]
    Thread(#[save(1)] u32),
    /// DLL_PROCESS_DETACH を知らせてプロセスをこの終了コードで終える。
    #[save(2)]
    Process(#[save(1)] u32),
}

/// 知らせ終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// スレッドの開始関数 (最初のスレッドなら実行ファイルの入口) へ移る。
    #[save(1)]
    Start,
    /// スレッド (DLL_THREAD_DETACH) かプロセス (DLL_PROCESS_DETACH) をこの終了コードで終わらせる。
    #[save(2)]
    Exit(#[save(1)] u32),
}
