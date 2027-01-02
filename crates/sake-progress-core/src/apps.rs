//! 実際のアプリが使う関数。アプリごとの一覧 (docs/app-imports) と、公開の説明がある関数の一覧 (docs/documented-exports.tsv) を数える。

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

/// DLL の名前 (".dll" を外した小文字) ごとの関数の名前。
pub type Names = BTreeMap<String, BTreeSet<String>>;

/// `DLL<TAB>名前` の行を読む (`#` で始まる行は説明)。
///
/// # Errors
/// 二つの欄の無い行。黙って捨てると分母が小さくなるので誤りにする。
pub fn names(text: &str) -> Result<Names, String> {
    let mut found = Names::new();
    for line in text.lines().filter(|line| !line.starts_with('#') && !line.is_empty()) {
        let (dll, name) = line.split_once('\t').ok_or_else(|| format!("欄が足りない行: {line:?}"))?;
        found.entry(dll.to_owned()).or_default().insert(name.to_owned());
    }
    Ok(found)
}

/// [`names`] の読む形に書く。`about` は一行目の説明。
#[must_use]
pub fn write_names(about: &str, found: &Names) -> String {
    let lines = found.iter().flat_map(|(dll, names)| names.iter().map(move |name| format!("{dll}\t{name}\n")));
    std::iter::once(format!("# {about}\n")).chain(lines).collect()
}

/// `windows_link::link!("x.dll" "system" "本当の名前" fn 別名(...)` の並ぶソース (windows-sys) の、DLL と公開の名前を足す。
pub fn documented(source: &str, into: &mut Names) {
    for declaration in source.split("windows_link::link!(\"").skip(1) {
        let mut words = declaration.split('"');
        let (Some(file), Some(_), Some(_), Some(after)) = (words.next(), words.next(), words.next(), words.next()) else { continue };
        let real = if after.trim_start().starts_with("fn ") { after.trim_start().get(3..).and_then(|rest| rest.split('(').next()) } else { words.next() };
        let file = file.to_ascii_lowercase();
        let dll = file.strip_suffix(".dll").map_or(file.as_str(), |stem| stem);
        if let Some(name) = real.filter(|name| !name.starts_with('#')) {
            into.entry(dll.to_owned()).or_default().insert(name.trim().to_owned());
        }
    }
}

/// アプリが使うのに、まだ無い関数。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Missing {
    /// DLL の名前。
    pub dll: String,
    /// 関数の名前。
    pub name: String,
    /// 使うアプリ (体験版は短い番号)。
    pub apps: Vec<String>,
}

/// 実際のアプリが使う関数の数。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Used {
    /// 数えたアプリ。
    pub apps: usize,
    /// (アプリ, 関数) の組のうち、sake にある数。多くのアプリが使う関数ほど重い。
    pub weighted_have: usize,
    /// (アプリ, 関数) の組の数。
    pub weighted_of: usize,
    /// 使われる関数のうち、sake にある数。
    pub have: usize,
    /// 使われる関数の数。
    pub of: usize,
    /// 公開の説明がある関数のうち、sake にある数。
    pub documented_have: usize,
    /// 公開の説明がある関数の数。
    pub documented_of: usize,
    /// まだ無い関数。使うアプリの多い順。
    pub missing: Vec<Missing>,
}

/// アプリの一覧 `apps` (名前と、使う関数) を、sake の持つ関数 `ours` と照らす。
#[must_use]
pub fn used(apps: &[(String, Names)], ours: &Names) -> Used {
    let mut users: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for (app, functions) in apps {
        for (dll, names) in functions {
            for name in names {
                users.entry((dll, name)).or_default().push(app);
            }
        }
    }
    let mut out = Used { apps: apps.len(), of: users.len(), ..Used::default() };
    for ((dll, name), by) in users {
        out.weighted_of = out.weighted_of.saturating_add(by.len());
        if ours.get(dll).is_some_and(|names| names.contains(name)) {
            out.have = out.have.saturating_add(1);
            out.weighted_have = out.weighted_have.saturating_add(by.len());
        } else {
            out.missing.push(Missing { dll: dll.to_owned(), name: name.to_owned(), apps: by.into_iter().map(str::to_owned).collect() });
        }
    }
    out.missing.sort_by_key(|one| std::cmp::Reverse(one.apps.len()));
    out
}

/// アプリの組の、重み付けした数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Share {
    /// 数えたアプリ。
    pub apps: usize,
    /// (アプリ, 関数) の組のうち、sake にある数。
    pub have: usize,
    /// (アプリ, 関数) の組の数。
    pub of: usize,
}

/// 直してきたアプリと、手を入れていないアプリ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Groups {
    /// 動かすために直してきたアプリ。
    pub fixed: Share,
    /// 一覧に足した時に手を入れていなかったアプリ。
    pub unseen: Share,
}

/// `apps` だけを [`used`] と同じ数え方で数える。
#[must_use]
pub fn share_of(apps: &[(String, Names)], ours: &Names) -> Share {
    let counted = used(apps, ours);
    Share { apps: counted.apps, have: counted.weighted_have, of: counted.weighted_of }
}

/// `listed` の DLL のうち、公開の説明がある関数を sake がいくつ持つか (持つ数, 分母)。
#[must_use]
pub fn covered<'a>(listed: impl Iterator<Item = &'a String>, documented: &Names, ours: &Names) -> (usize, usize) {
    listed.filter_map(|dll| Some((documented.get(dll)?, ours.get(dll)))).fold((0, 0), |(have, of), (public, ours)| {
        let here = ours.map_or(0, |ours| public.intersection(ours).count());
        (have.saturating_add(here), of.saturating_add(public.len()))
    })
}
