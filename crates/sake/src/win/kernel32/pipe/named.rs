//! 名前付きのパイプを作ることと開くこと (kernel32 の CreateNamedPipeA と、パイプの名前の CreateFileA)。
//!
//! 引数・名前・同じ名前の二つ目以降の答えは Windows 実機 guest/npname.golden、つながりは guest/npstate.golden。

/// 待つ時間を決めずに作ったパイプの空きを待つミリ秒。
pub const DEFAULT_PATIENCE: u32 = 50;
