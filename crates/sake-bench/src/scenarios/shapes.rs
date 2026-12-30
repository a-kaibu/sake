//! ファイルを置かないシナリオの作り方。

use super::{Engine, Exe, Scenario};

/// シナリオ `name` の、ファイルを置かず全てを一度に運ぶ形。
///
/// # 契約
/// - 後: 名前 `name`、実行ファイル `exe`、実行器 `engine` の、ファイルも転送の区切りも無いシナリオ @test(the_scenarios_of_shard_0_exit)
pub(super) const fn plain(name: &'static str, exe: &'static [u8], engine: Engine) -> Scenario {
    Scenario { name, exe: Exe::Built(exe), files: &[], engine, chunk: None }
}

/// 組み立てる実行ファイル `exe` を、ファイルを置かず一度に `chunk` バイトまで運ぶホストで動かすシナリオ。
///
/// # 契約
/// - 後: 名前 `name`、組み立てる実行ファイル `exe`、実行器 `engine`、転送の区切り `chunk` のシナリオ @test(the_scenarios_of_shard_0_exit)
pub(super) const fn made(name: &'static str, exe: fn() -> Vec<u8>, engine: Engine, chunk: Option<u32>) -> Scenario {
    Scenario { name, exe: Exe::Made(exe), files: &[], engine, chunk }
}
