//! 負債の数。上限は architecture.toml の crate ごとの数で、今の数と同じ (余りがあれば下げる決まり)。

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// 上限の表の一つの crate。
#[derive(Clone, Debug, Default, Deserialize)]
struct Component {
    #[serde(default)]
    dependencies: Vec<String>,
    #[serde(default)]
    host_io: Vec<String>,
    #[serde(default)]
    test_only: bool,
    #[serde(default)]
    executable: bool,
    #[serde(default)]
    calculations: usize,
    #[serde(default)]
    unexplained: usize,
    #[serde(default)]
    unproven: usize,
    #[serde(default)]
    swappable: usize,
    #[serde(default)]
    trusted: usize,
}

/// architecture.toml。
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Architecture {
    component: BTreeMap<String, Component>,
}

/// 上限の合計。表に行の無い crate は 0 (0 になった行は消す決まり)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Ceilings {
    /// ゲストとやり取りする crate に残る計算。
    pub calculations: usize,
    /// 理由を書かずに代わりの値を選ぶ所 (失敗を隠しうる所)。
    pub unexplained: usize,
    /// 性質の試験も証明も無い pub fn。
    pub unproven: usize,
    /// 同じ基本の型の引数を二つ以上取る pub fn。
    pub swappable: usize,
    /// Flux の検査を外した所。
    pub trusted: usize,
}

/// crate の、製品の中での置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// sake に依存しない: 状態を引数で受け取る。
    Pure,
    /// sake か、sake に依存する crate: ゲストの状態に触る。
    Shell,
    /// 試験と開発の道具。製品でないので数えない。
    Tool,
}

impl Architecture {
    /// architecture.toml を読む。
    ///
    /// # Errors
    /// TOML として読めないとき。
    pub fn read(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// 上限の合計。
    #[must_use]
    pub fn ceilings(&self) -> Ceilings {
        let total = |count: fn(&Component) -> usize| self.component.values().map(count).fold(0, usize::saturating_add);
        Ceilings {
            calculations: total(|one| one.calculations),
            unexplained: total(|one| one.unexplained),
            unproven: total(|one| one.unproven),
            swappable: total(|one| one.swappable),
            trusted: total(|one| one.trusted),
        }
    }

    /// `name` の crate の置き場。
    #[must_use]
    pub fn side(&self, name: &str) -> Side {
        match self.component.get(name) {
            None => Side::Tool,
            Some(one) if one.test_only || (one.executable && name != "sake-cli") => Side::Tool,
            Some(_) if self.reaches(name, "sake") => Side::Shell,
            Some(_) => Side::Pure,
        }
    }

    /// `name` の crate の `file` (crate の中の相対パス) が、ホストに触ってよいファイルか。
    #[must_use]
    pub fn touches_host(&self, name: &str, file: &str) -> bool {
        self.component.get(name).is_some_and(|one| one.host_io.iter().any(|allowed| allowed == file))
    }

    fn reaches(&self, from: &str, to: &str) -> bool {
        let mut seen = BTreeSet::new();
        let mut waiting = vec![from];
        while let Some(name) = waiting.pop() {
            if name == to {
                return true;
            }
            if seen.insert(name) {
                waiting.extend(self.component.get(name).into_iter().flat_map(|one| one.dependencies.iter().map(String::as_str)));
            }
        }
        false
    }
}
