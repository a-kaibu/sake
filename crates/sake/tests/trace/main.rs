//! 記録と再生: 偽のホストの様々な振る舞いで記録した実行が、テキストを通しても同じに再生
//! されること、記録の改変・実行ファイルの違い・設定の違いを再生が見つけること、縮めた記録が
//! 同じ終わり方で再生されることを確かめる。実ホストの記録は sake-cli の試験がコマンドとして確かめる。

#[cfg(test)]
mod tools;
#[cfg(test)]
mod replays;
#[cfg(test)]
mod differences;
#[cfg(test)]
mod minimized;
#[cfg(test)]
mod identity;
