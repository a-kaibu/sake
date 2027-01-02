//! ゲストの DLL (ゲストのメモリに像を置く DLL) の読み込みと解放の決まり。像を置くのも初期化の関数を呼ぶのも `sake`。

pub mod finding;
pub mod known;
pub mod loading;
pub mod modules;
pub mod spelling;
