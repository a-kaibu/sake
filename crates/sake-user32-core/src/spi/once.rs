//! プロセスで一度だけ起きる、最後のエラーを 0 にする準備。

/// プロセスで一度だけの準備の状態 (Windows 実機: プロセスで最初の GetSystemMetrics と、プロセスで最初の SM_CXSIZE などの
/// 番号が最後のエラーを 0 にする。スレッドごとではない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Once {
    /// まだ起きていない (前に呼んだ user32 の関数は、測った前置きの関数だけ)。
    #[default]
    Pending,
    /// 起きた。
    Done,
    /// まだ起きていないが、測っていない user32 の関数を先に呼んだ (それが準備を済ませたかは測っていない)。
    Unknown,
}

/// SystemParametersInfo が GetSystemMetrics と共にする準備。
pub trait Preparation {
    /// プロセスで最初の呼び出しの準備の状態。
    fn called(&self) -> Once;
    /// 最初の SM_CXSIZE と SPI_GETNONCLIENTMETRICS の準備の状態。
    fn sized(&self) -> Once;
    /// 準備を済ませる (`sized` なら最初の SM_CXSIZE の準備も)。
    fn done(&mut self, sized: bool);
}
