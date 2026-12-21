//! 名前つきのカーネルオブジェクトの名前の表は一つ (構造レビュー 86fb192 P1-3)。
//!
//! Windows ではイベントと mutex が一つの名前空間を共有し、別の種類の名前で作ると ERROR_INVALID_HANDLE になる。
//! 種類ごとに名前の表を持つとこれを表せないので、名前からカーネルオブジェクト (kome の `ObjectId`、
//! mutex の `MutexKey`、種類つきの `Shared`) への表を持つのは `win/kernel32/objects.rs` だけにする。
//! 名前のバイトは `ObjectName` の外から読めないので、型でもほとんど防げる。ここは名前を自分で読んで
//! 表を作り直す形を見る。振る舞いは試験 `sake::namedmutex` が Windows 実機の結果と比べる。

use crate::{Repo, Report, Rule};

/// 名前空間を持つファイル。
const OBJECTS_RS: &str = "crates/sake/src/win/kernel32/objects.rs";
/// カーネルオブジェクトを指す型。
const KERNEL_OBJECTS: [&str; 3] = ["ObjectId", "MutexKey", "Shared"];

/// 名前からカーネルオブジェクトへの表は `win/kernel32/objects.rs` だけが持つ。
fn kernel_names(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if path == OBJECTS_RS {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            let Some((_, value)) = code.split_once("BTreeMap<Vec<u8>,") else { continue };
            if KERNEL_OBJECTS.iter().any(|kind| value.contains(kind)) {
                report.add(path, at.saturating_add(1), "名前からカーネルオブジェクトへの表を win/kernel32/objects.rs の外で持っている (イベントと mutex は一つの名前空間を共有する)");
            }
        }
    }
}

/// 規則 kernel-names と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "kernel-names",
    kind: crate::Kind::Structure,
    about: "名前つきのカーネルオブジェクトの名前の表は win/kernel32/objects.rs の一つだけ (種類ごとの表ではイベントと mutex の名前空間の共有を表せない)",
    check: kernel_names,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/kernel32/mutex.rs", |text| text.replacen("    pub(in crate::win) table: BTreeMap<MutexKey, Mutex>,\n", "    pub(in crate::win) table: BTreeMap<MutexKey, Mutex>,\n    names: BTreeMap<Vec<u8>, MutexKey>,\n", 1)),
        |repo| repo.edit("crates/sake/src/win/api.rs", |text| format!("{text}\nstruct EventNames {{ names: std::collections::BTreeMap<Vec<u8>, kome::ObjectId> }}\n")),
    ],
};
