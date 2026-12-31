//! 変えたコードから、PR で走らせる kikizake の照合のスイートを選ぶ。

use std::collections::BTreeSet;

use crate::recorded::{SUITES, Suite};

/// runner のモジュールの組と、そのモジュールの呼ぶ sake の crate。
const COVERED: [(&[&str], &[&str]); 5] = [
    (&["gdi", "gdiline", "gdixform", "gdirgn", "gdipath"], &["sake-gdi32", "sake-gdi32-core"]),
    (&["ddraw", "d3d7"], &["sake-ddraw", "sake-ddraw-core"]),
    (&["d3d9", "d3d9draw", "d3d8draw"], &["sake-d3d9", "sake-d3d9-core"]),
    (&["opengl"], &["sake-opengl32", "sake-gl", "sake-glsl"]),
    (&["wic", "wicimage"], &["sake-windowscodecs", "sake-windowscodecs-core", "sake-image"]),
];

/// スイートの照合の対象の crate。`gdi` は他の組のスイートでは結果を読む道具なので、他の組があればそちらだけを見る。
fn crates(suite: &Suite) -> Vec<&'static str> {
    let groups: Vec<_> = COVERED.iter().filter(|(modules, _)| suite.modules.iter().any(|module| modules.contains(module))).collect();
    let specific = groups.len() > 1;
    groups.iter().filter(|(modules, _)| !(specific && modules.contains(&"gdi"))).flat_map(|(_, crates)| crates.iter().copied()).collect()
}

/// 変えた道 `paths` が触る照合のスイート。全ての crate の下地 (sake-raster など) は毎朝の run が照らす。
#[must_use]
pub fn suites<'a>(paths: impl Iterator<Item = &'a str>) -> BTreeSet<&'static str> {
    let changed: BTreeSet<&str> = paths.filter_map(|path| path.strip_prefix("crates/")?.split_once("/src/").map(|(name, _)| name)).collect();
    SUITES.iter().filter(|suite| crates(suite).iter().any(|name| changed.contains(name))).map(|suite| suite.name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_suite_is_covered_by_a_crate() {
        for suite in &SUITES {
            assert!(!crates(suite).is_empty(), "{} に照合の対象の crate が無い (COVERED に足す)", suite.name);
        }
        let manifest = include_str!("../../../Cargo.toml");
        for name in COVERED.iter().flat_map(|(_, crates)| crates.iter()) {
            assert!(manifest.lines().any(|line| line.split('=').next().is_some_and(|key| key.trim() == *name)), "{name} が無い");
        }
    }

    #[test]
    fn a_change_picks_the_suites_of_its_crate() {
        assert_eq!(suites(["crates/sake-opengl32/src/lib.rs"].into_iter()).into_iter().collect::<Vec<_>>(), ["opengl"]);
        let gdi = suites(["crates/sake-gdi32-core/src/a.rs"].into_iter());
        assert!(gdi.contains("lines") && !gdi.contains("opengl") && !gdi.contains("wic"));
        assert!(suites(["crates/sake-opengl32/tests/a.rs", "crates/sake-raster/src/a.rs", "docs/perf.md"].into_iter()).is_empty());
    }
}
