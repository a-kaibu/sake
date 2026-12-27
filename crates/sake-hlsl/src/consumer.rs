//! 翻訳した容器を使う相手。

/// 容器を使う相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    /// ゲスト。容器は Windows の翻訳器と同じバイトでなければならず、そうできないソースは断る。
    Guest,
    /// sake の命令の読み手。実行した答えが正しければ、命令の並びは Windows と違ってよい。
    Machine,
}
