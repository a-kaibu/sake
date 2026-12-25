//! 記録のファイル (`*.MOO.gz`) のディレクトリ。

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sake_guestbuild::tool::{Pinned, made};

/// 本物の 80386EX の実モードの記録 (公有。580 MB あるので、このリポジトリには入れない)。
const RECORDED: Pinned = Pinned { url: "https://github.com/SingleStepTests/80386", revision: "459d49fbe6280e9ed46fee887b58dacd9cb880ab", paths: "/v1_ex_real_mode/" };
/// 標本は、この数ごとに一つの記録。
const EVERY: usize = 25;

/// 記録のうち比べるのに要る塊だけを写したディレクトリ (`full` なら全ての記録、でなければ標本)。無ければ取り寄せて target/sst に作る。
///
/// # Errors
/// 取り寄せか、読み書きの失敗。
pub fn place(full: bool) -> Result<PathBuf, String> {
    let sst = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/sst");
    let (name, every) = if full { ("full", 1) } else { ("sample", EVERY) };
    let place = sst.join(name);
    made(&place, &format!("{} {every}", RECORDED.revision), || {
        let source = sst.join("src");
        RECORDED.fetch(&source)?;
        slim(&source.join("v1_ex_real_mode"), &place, every).map(drop)
    })?;
    Ok(place)
}

/// ファイルの名前の終わり。
const SUFFIX: &str = ".MOO.gz";

/// 記録のファイルの名前 (終わりを除く) と場所。
///
/// # Errors
/// ディレクトリを読めなければ、その理由。
pub fn files(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let entries = std::fs::read_dir(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.map_err(|why| format!("{}: {why}", dir.display()))?.path();
        if let Some(name) = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_suffix(SUFFIX)) {
            files.push((name.to_owned(), path.clone()));
        }
    }
    files.sort();
    Ok(files)
}

/// ファイルを伸長する。
///
/// # Errors
/// 読めなければ、その理由。
pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|why| format!("{}: {why}", path.display()))?;
    let mut raw = Vec::new();
    flate2::read::MultiGzDecoder::new(file).read_to_end(&mut raw).map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(raw)
}

/// 全てのファイルに `work` を、CPU の数だけのスレッドで当てる。`start` はスレッドごとの作業の場を作る。
///
/// # Errors
/// `work` が返した失敗の全て (ファイルの名前の順)。
pub fn each<S>(files: &[(String, PathBuf)], start: impl Fn() -> S + Sync, work: impl Fn(&mut S, &str, &Path) -> Result<(), String> + Sync) -> Result<(), String> {
    let waiting = Mutex::new(files.iter());
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                let mut place = start();
                loop {
                    let next = waiting.lock().map_or(None, |mut waiting| waiting.next());
                    let Some((name, path)) = next else { break };
                    if let Err(why) = work(&mut place, name, path)
                        && let Ok(mut failed) = failed.lock()
                    {
                        failed.push(why);
                    }
                }
            });
        }
    });
    let mut failed = failed.into_inner().map_err(|why| why.to_string())?;
    failed.sort();
    if failed.is_empty() { Ok(()) } else { Err(failed.join("\n")) }
}

/// `from` の記録を [`crate::moo::slim`] で間引いて `to` へ書き、ファイルの数を返す。
///
/// # Errors
/// 読み書きの失敗か、形式に合わないファイル。
fn slim(from: &Path, to: &Path, every: usize) -> Result<usize, String> {
    let files = files(from)?;
    std::fs::create_dir_all(to).map_err(|why| format!("{}: {why}", to.display()))?;
    each(&files, || (), |(), name, path| {
        let kept = crate::moo::slim(&read(path)?, every).ok_or_else(|| format!("{name}: 形式に合わない"))?;
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let packed = out.write_all(&kept).and_then(|()| out.finish());
        packed.and_then(|bytes| std::fs::write(to.join(format!("{name}{SUFFIX}")), bytes)).map_err(|why| format!("{name}: {why}"))
    })?;
    Ok(files.len())
}
