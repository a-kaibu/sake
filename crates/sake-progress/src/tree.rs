//! 作業の木のソースを読む。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sake_progress_core::debt::{Architecture, Side};
use sake_progress_core::history::Sample;
use sake_progress_core::lines;
use sake_progress_core::page::{Count, Refusal};

use crate::read;

/// 根の木から数えたもの。
pub(crate) struct Tree {
    pub(crate) sample: Sample,
    pub(crate) refusals: Vec<Refusal>,
}

/// `directory` の下の全てのファイル (名前の順)。ビルドの出力と隠しディレクトリは入らない。
pub(crate) fn files(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let mut waiting = vec![directory.to_owned()];
    let mut found = Vec::new();
    let failed = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
    while let Some(at) = waiting.pop() {
        for entry in std::fs::read_dir(&at).map_err(|error| failed(&at, error))? {
            let entry = entry.map_err(|error| failed(&at, error))?;
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            if name.starts_with('.') || name == "target" {
                continue;
            }
            if entry.file_type().map_err(|error| failed(&path, error))?.is_dir() {
                waiting.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// `path` の、`root` からの道筋の部分。
fn parts<'a>(root: &Path, path: &'a Path) -> Vec<&'a str> {
    path.strip_prefix(root).map_or_else(|_| Vec::new(), |rest| rest.iter().filter_map(|part| part.to_str()).collect())
}

/// 試験か証明のファイルか。
fn is_test(inside: &[&str]) -> bool {
    inside.iter().any(|part| matches!(*part, "tests" | "tests.rs" | "proofs.rs" | "benches"))
}

pub(crate) fn count(root: &Path, at: &str, commit: &str) -> Result<Tree, String> {
    let architecture = Architecture::read(&read(&root.join("architecture.toml"))?).map_err(|error| format!("architecture.toml: {error}"))?;
    let mut sample = Sample { at: at.to_owned(), commit: commit.to_owned(), ceilings: architecture.ceilings(), ..Sample::default() };
    let table = root.join("crates/sake/src/win/win64/apis.tsv");
    sample.wide_rows = read(&table)?.lines().filter(|line| !line.is_empty()).count();
    let mut refusals: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for path in files(root)? {
        let inside = parts(root, &path);
        if !path.extension().is_some_and(|extension| extension == "rs" || extension == "mjs") {
            continue;
        }
        let source = read(&path)?;
        if source.lines().count() > lines::LONG {
            sample.long_files = sample.long_files.saturating_add(1);
        }
        let ["crates", name, "src", rest @ ..] = inside.as_slice() else { continue };
        let side = architecture.side(name);
        if side == Side::Tool || is_test(rest) || path.extension().is_some_and(|extension| extension != "rs") {
            continue;
        }
        let (kinds, places) = (lines::refusal_kinds(&source), lines::refusing_places(&source));
        if kinds > 0 || places > 0 {
            let one = refusals.entry((*name).to_owned()).or_default();
            *one = (one.0.saturating_add(kinds), one.1.saturating_add(places));
            sample.refusals = sample.refusals.saturating_add(kinds);
            sample.refusing_places = sample.refusing_places.saturating_add(places);
        }
        let product = lines::product(&source).map_err(|error| format!("{}: {error}", path.display()))?;
        let into = if architecture.touches_host(name, &format!("src/{}", rest.join("/"))) {
            &mut sample.host
        } else if side == Side::Shell {
            &mut sample.shell
        } else {
            &mut sample.pure
        };
        *into = into.saturating_add(product);
    }
    let refusals = refusals.into_iter().map(|(name, (kinds, places))| Refusal { name, kinds, places }).collect();
    Ok(Tree { sample, refusals })
}

/// 体験版が届いた段。
pub(crate) fn trials(root: &Path) -> Result<Vec<Count>, String> {
    let rows = |text: &str| text.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).map(str::to_owned).collect::<Vec<_>>();
    let all = rows(&read(&root.join("docs/trials.tsv"))?).len();
    let stages = rows(&read(&root.join("docs/trial-stages.tsv"))?);
    let title = stages.iter().filter(|line| line.split_whitespace().nth(1) == Some("title")).count();
    Ok(vec![
        Count { what: "タイトル画面まで届いた".to_owned(), have: title, of: Some(stages.len()) },
        Count { what: "画面で合否を見ている".to_owned(), have: stages.len(), of: Some(all) },
    ])
}
