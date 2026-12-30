//! 公開の接続 (sake::session)。
//!
//! - 区切り: どの長さで区切って進めても、待たずに返して呼び出し側が時計を進めても、
//!   [`run`] と同じ実行になる (終わり方、命令の数、時刻、標準出力、画面と音を混ぜた出力の順)。参照実行器でも
//!   翻訳した実行 (wasmi) でも同じ。0 命令の区切りは命令を実行せずに返す (完走の試験とは分ける)。
//! - 開始: [`sake_windows::run_program`] と同じプログラム (DLL・実行名・引数) を渡せる。
//! - 背圧: 出力が上限まで溜まると実行は進まず、取り出すと進む。入力は上限と時刻の順を拒む。
//! - 入力: 接続から渡した入力は、ホストが届けた同じ列と同じ実行になる。
//! - 停止: 止めると Cancelled で終わり、止めた時点の状態を返す。終わった実行は進められない
//!   (`advance` が `Session` を受け取る。コンパイルで落ちることは doc の試験で確かめる)。

#[cfg(test)]
#[path = "../common/dlls.rs"]
mod dlls;

#[cfg(test)]
#[path = "../common/gui_events.rs"]
mod gui_events;

#[cfg(test)]
mod tools;
#[cfg(test)]
mod limits;
#[cfg(test)]
mod runs;
