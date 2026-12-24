//! 体験版の一覧 (docs/trials.tsv) と、インストーラーで入れる体験版の置き方 (docs/trial-installs.tsv)。

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

/// 注釈と空の行を除いた、タブ区切りの行。
pub(crate) fn lines(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).map(|line| line.split('\t').collect())
}

/// 一つの体験版。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trial {
    /// 目録の SHA-256 の頭。体験版の名前として使う。
    pub sha: String,
    /// ゲストの既定の ANSI コードページ。
    pub codepage: String,
    /// 継続ベンチの命令の上限。
    pub steps: NonZeroU64,
    /// エンジン。
    pub engine: String,
    /// 年。
    pub year: String,
    /// 展開した中の実行ファイル。
    pub exe: String,
    /// 置き場の層のダイジェスト。まだ置いていなければ `None`。
    pub layer: Option<String>,
    /// 参照実行器と翻訳した実行を比べる、頭の命令の数。
    pub cross: NonZeroU64,
    /// ゲストから見える画面の大きさ (`幅x高さ`)。
    pub screen: String,
    /// ブランドと作品。
    pub about: String,
}

/// 一覧を読む。
///
/// # Errors
///
/// 欄が 10 でないか、命令の数が 1 以上でないか、`cross` が `steps` より多い。
pub fn trials(text: &str) -> Result<Vec<Trial>, String> {
    lines(text)
        .map(|fields| {
            let [sha, codepage, steps, engine, year, exe, layer, cross, screen, about] = fields[..] else {
                return Err(format!("体験版の一覧の、欄が 10 でない行: {}", fields.join("\t")));
            };
            let count = |name: &str, text: &str| text.parse().map_err(|_| format!("{sha} の {name} が 1 以上の命令の数でない: {text}"));
            let (steps, cross): (NonZeroU64, NonZeroU64) = (count("steps", steps)?, count("cross", cross)?);
            if cross > steps {
                return Err(format!("{sha} の cross ({cross}) が steps ({steps}) より多い"));
            }
            let own = str::to_owned;
            Ok(Trial { sha: own(sha), codepage: own(codepage), steps, engine: own(engine), year: own(year), exe: own(exe), layer: (layer != "-").then(|| own(layer)), cross, screen: own(screen), about: own(about) })
        })
        .collect()
}

/// `SAMPLE` の選ぶ、軽い体験版の数。照らし方だけを変えたときに、仕掛けが動くことを確かめる。
const SAMPLED: usize = 2;

/// `names` (sha か、全てを選ぶ `ALL` か、一番軽い二つを選ぶ `SAMPLE`) の選ぶ体験版を、長くかかるものから。長いものが最後に残ると、他の CPU が
/// 空いたまま待つ。`cost` は体験版の重さ。
///
/// # Errors
///
/// 一覧に無い名前。
pub fn chosen<'a>(trials: &'a [Trial], names: &[&str], cost: impl Fn(&Trial) -> u64) -> Result<Vec<&'a Trial>, String> {
    let known = |name: &&&str| ["ALL", "SAMPLE"].contains(*name) || trials.iter().any(|trial| trial.sha == **name);
    if let Some(unknown) = names.iter().find(|name| !known(name)) {
        return Err(format!("docs/trials.tsv に無い体験版: {unknown}"));
    }
    let mut found: Vec<&Trial> = trials.iter().collect();
    found.sort_by_key(|trial| std::cmp::Reverse(cost(trial)));
    let light: Vec<&str> = found.iter().rev().take(SAMPLED).map(|trial| trial.sha.as_str()).collect();
    found.retain(|trial| names.iter().any(|name| *name == "ALL" || *name == trial.sha || (*name == "SAMPLE" && light.contains(&trial.sha.as_str()))));
    Ok(found)
}

/// インストーラーで入れる体験版ごとの、入れた後に残るファイル (書庫の中の `/` 区切りの道筋)。
///
/// # Errors
///
/// 欄が 2 つでないか、道筋が書庫の外を指すか、同じファイルが二度ある。
pub fn installs(text: &str) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for fields in lines(text) {
        let [sha, name] = fields[..] else { return Err(format!("置き方の、欄が 2 つでない行: {}", fields.join("\t"))) };
        if sha.is_empty() || name.split('/').any(|part| part.is_empty() || part == "..") {
            return Err(format!("{sha} の {name} が書庫の中の道筋でない"));
        }
        if !found.entry(sha.to_owned()).or_default().insert(name.to_owned()) {
            return Err(format!("{sha} の {name} が二度ある"));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{chosen, installs, trials};

    const ROW: &str = "abc\t932\t100\tTest\t2006\tgame.exe\tsha256:00\t50\t1280x720\tテスト\n";

    #[test]
    fn a_row_is_read_and_a_broken_one_is_refused() {
        let read = trials(&format!("# 注釈\n\n{ROW}")).unwrap();
        assert_eq!((read[0].sha.as_str(), read[0].steps.get(), read[0].cross.get(), read[0].layer.as_deref()), ("abc", 100, 50, Some("sha256:00")));
        assert_eq!(trials(&ROW.replace("sha256:00", "-")).unwrap()[0].layer, None);
        for (from, to, why) in [("\tテスト", "", "欄が 10 でない"), ("\t100", "\t0", "steps が 1 以上"), ("\t50", "\tx", "cross が 1 以上"), ("\t50", "\t101", "より多い")] {
            assert!(trials(&ROW.replace(from, to)).unwrap_err().contains(why), "{to}");
        }
    }

    #[test]
    fn the_chosen_trials_run_longest_first() {
        let table: String = ["a", "b", "c"].map(|sha| ROW.replace("abc", sha)).concat();
        let all = trials(&table).unwrap();
        let cost = |trial: &super::Trial| if trial.sha == "b" { 9 } else { u64::from(trial.sha == "a") };
        for (names, wanted) in [(&["ALL"][..], "bac"), (&["SAMPLE"], "ac"), (&["SAMPLE", "b"], "bac"), (&["c"], "c"), (&[], "")] {
            assert_eq!(chosen(&all, names, cost).unwrap().iter().map(|trial| trial.sha.as_str()).collect::<String>(), wanted, "{names:?}");
        }
        assert!(chosen(&all, &["a", "gone"], cost).unwrap_err().contains("gone"));
    }

    #[test]
    fn an_installed_file_stays_inside_its_archive() {
        assert_eq!(installs("# x\nabc\ta/b.exe\nabc\tc\n").unwrap()["abc"].len(), 2);
        for text in ["abc\n", "abc\t/a\n", "abc\ta/../b\n", "abc\ta\nabc\ta\n", "\ta\n"] {
            assert!(installs(text).is_err(), "{text:?}");
        }
    }
}
