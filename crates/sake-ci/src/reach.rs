//! PR の CI は 5 分で終える。終わらないジョブと試験は PR で走らせず、main の毎時の run が前に確かめた所からの変更をまとめて確かめる。

use std::collections::BTreeMap;

use crate::suite::NODE;

/// 一つで 5 分を超えるジョブ。
pub const ON_MAIN: [&str; 3] = ["trials", "stages", "sake-windows"];

/// 検査を走らせる run がどこまで確かめるか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// PR の run: 5 分で終わる分。
    Pull,
    /// main の run と手元: 選んだもの全て。
    Main,
}

impl Reach {
    /// GitHub の知らせの名前 `event` の run。
    #[must_use]
    pub fn of(event: &str) -> Self {
        if event == "pull_request" { Reach::Pull } else { Reach::Main }
    }

    /// 変えた関数を通るゲストを、標本にせず全て走らせる数の上限。ゲストは作り終えた実行ファイルで動き、361 本で 1 分 (4 コア)。窓の作成のように
    /// 多くのゲストが通る関数は、壊れ方がゲストごとに違い、標本では落とす (PR 1667 は rich20 と ctltwo を壊したまま緑で、8 本の標本はどちらも
    /// 含まなかった)。PR は標本に入らない分を main に任せる。
    #[must_use]
    pub const fn swept(self) -> usize {
        match self {
            Reach::Pull => 150,
            Reach::Main => 500,
        }
    }

    /// 一つの runner で走らせる試験の数。sake を最適化しない試験は、四つの CPU で一本に 0.5 秒から 1 秒かかる。どの組も初めの 9 分ほどを同じ
    /// ビルドに使うので、二組ずつ走らせる main は組を大きくする (700 本ずつの 17 組は runner を 5 時間使い、終わるまで 3 時間半かかった。
    /// run 53286745489)。
    #[must_use]
    pub const fn tests_per_job(self) -> usize {
        match self {
            Reach::Pull => 700,
            Reach::Main => 1400,
        }
    }

    /// 試験の実行ファイル `binary` をこの run で走らせるか。Node で Wasm を動かす試験は、release の wasm のビルドから 5 分を超える。
    #[must_use]
    pub fn runs(self, binary: &str) -> bool {
        self == Reach::Main || binary.split_once("::").map_or(binary, |(package, _)| package) != NODE
    }

    /// ジョブの要否 `planned` から、この run で走らせないジョブを外す。
    pub fn leave(self, planned: &mut BTreeMap<&'static str, String>) {
        if self == Reach::Pull {
            for name in ON_MAIN {
                planned.insert(name, "false".to_owned());
            }
            // 照合のために trials のジョブが走る PR でも、体験版は動かさない。
            for list in ["chosen-trials", "chosen-stages"] {
                planned.insert(list, String::new());
            }
        }
    }
}

#[cfg(test)]
mod tests;
