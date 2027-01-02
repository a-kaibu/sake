//! アプリの PE と windows-sys のソースを読んで、一覧を作る。アプリは読むだけで動かさない。

use std::collections::BTreeSet;
use std::path::Path;

use sake_pe::{Feature, Image, PeError, Symbol, Width};
use sake_progress_core::apps::{self, Names};
use sake_progress_core::scan;

use crate::apis::exported;
use crate::tree::files;

/// 一つの PE の import (DLL の名前は ".dll" を外した小文字)。
fn imported<A: Width>(file: &[u8]) -> Result<Vec<(String, String)>, PeError> {
    let image: Image<A> = match sake_pe::parse(file) {
        Ok(image) => image,
        Err(PeError::Unsupported(Feature::Dll)) => sake_pe::parse_dll(file)?,
        Err(error) => return Err(error),
    };
    Ok(image
        .imports
        .iter()
        .map(|one| {
            let module = one.module.to_ascii_lowercase();
            let dll = module.strip_suffix(".dll").map_or(module.as_str(), |stem| stem).to_owned();
            let name = match &one.symbol {
                Symbol::Name(name) => name.clone(),
                Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
            };
            (dll, name)
        })
        .collect())
}

/// `directory` の下の PE を全て読み、Windows の DLL の関数を `out` に書く。アプリに同梱の DLL の関数は数えない。
pub(crate) fn imports(root: &Path, directory: &Path, out: &Path) -> Result<(), String> {
    let exports = exported(root)?;
    let documented = apps::names(&crate::read(&root.join("docs/documented-exports.tsv"))?)?;
    let mut programs = Vec::new();
    let mut shipped = BTreeSet::new();
    for path in files(directory)? {
        let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        if !bytes.starts_with(b"MZ") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            shipped.insert(stem.to_ascii_lowercase());
        }
        let read = |bytes: &[u8]| imported::<u32>(bytes).or_else(|first| imported::<u64>(bytes).map_err(|_| first));
        match read(&bytes).or_else(|first| scan::without_exports(&bytes).map_or_else(|| Err(first), |copy| read(&copy))) {
            Ok(found) => programs.push((bytes, found)),
            // 16 ビットの部品やリソースだけのファイルは読めない形なので、数えずに名前を出す。
            Err(error) => println!("読まない: {} ({error:?})", path.display()),
        }
    }
    let mut found = Names::new();
    let mut add = |dll: &str, name: &str| {
        // Windows の DLL (実機の記録か公開の一覧にあるもの) だけを数える。同梱の DLL、再頒布の実行時、ドライバは除く。
        let windows = exports.contains_key(dll) || (documented.contains_key(dll) && !matches!(dll.rsplit_once('.'), Some((_, "exe" | "sys"))));
        if windows && !shipped.contains(dll) {
            found.entry(dll.to_owned()).or_default().insert(name.to_owned());
        }
    };
    for (bytes, imports) in &programs {
        for (dll, name) in imports {
            add(scan::home(dll, name, &exports), name);
        }
        // .NET のアセンブリ (mscoree だけを import する) の中の名前は、呼ばない P/Invoke の宣言が多いので見ない。
        if imports.iter().any(|(dll, _)| dll == "mscoree") {
            continue;
        }
        let words = scan::mentioned(bytes);
        let referenced: BTreeSet<&str> = exports.keys().map(String::as_str).filter(|dll| imports.iter().any(|(from, _)| from == dll) || words.contains(*dll)).collect();
        let own: BTreeSet<&str> = imports.iter().map(|(_, name)| name.as_str()).collect();
        for name in scan::strings(bytes).iter().filter(|name| !own.contains(name.as_str())) {
            if let Some(dll) = scan::preferred(name, &exports, |dll| referenced.contains(dll)) {
                add(dll, name);
            }
        }
    }
    let about = "このアプリが使う Windows の DLL の関数 (import 表と、中に書かれた名前)。sake-progress imports が作る。";
    crate::write(out, &apps::write_names(about, &found))
}

/// windows-sys のソースの下の全ての宣言を `out` に書く。実機の記録 (guest/exports*.golden) に無い DLL の宣言も含む。
pub(crate) fn documented(sources: &Path, out: &Path) -> Result<(), String> {
    let mut found = Names::new();
    for path in files(sources)?.into_iter().filter(|path| path.extension().is_some_and(|extension| extension == "rs")) {
        apps::documented(&crate::read(&path)?, &mut found);
    }
    let about = "公開の説明がある関数 (windows-sys 0.61.2 = Microsoft の win32metadata の宣言)。CRT の DLL は含まない。sake-progress documented が作る。";
    crate::write(out, &apps::write_names(about, &found))
}
