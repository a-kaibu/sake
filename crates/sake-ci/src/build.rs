//! ビルドの途中結果 (target/) を、次の run へ引き継ぐ。時刻の決め方は [`sake_ci::times`]。

use std::fs::{self, FileTimes};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sake_ci::times::{self, Times};
use sake_guestbuild::fonts::FOLDER as FONTS;
use sake_guestbuild::tool::{at, read, remove, tell, walk, write};

use crate::git;

const TARGET: &str = "target";
/// ソースの一覧。
const LIST: &str = "target/source-times.txt";
/// 一から作ったときの target/ の大きさ (バイト)。
const FIRST: &str = "target/first-size.txt";
/// main の run の戻した途中結果が、一から作ったときのこの割合 (百分率) を超えたら、一から作り直す: 依存や設定が変わるたびに、二度と使わない前の
/// 写しが残る。置き場は全部で 10 GB で、超えると他のジョブの途中結果が消える。
const GROWN: u64 = 150;

/// 途中結果を引き継ぐビルドの設定。増分ビルドは使わない: 途中データ (incremental/) が引き継ぐものの大半 (圧縮して 3.3 GB のうち
/// 2.8 GB) を占め、戻すだけで試験のジョブが 100 秒かかった。使わないと sake を変えた PR の作り直しは 12 秒から 40 秒になるが、戻す
/// 時間の方が大きく減る (2026-12-27 に 4 コアで測った)。行番号の情報は、一つ直すたびに全ての試験の実行ファイルにリンクし直すので入れない (試験の失敗の場所は panic の文に
/// 出る)。crate の中の LTO は、変えていない所の機械語まで作り直すので使わない。
const SETTINGS: &str = "CARGO_INCREMENTAL=0\nCARGO_PROFILE_DEV_DEBUG=0\nCARGO_PROFILE_TEST_DEBUG=0\nCARGO_PROFILE_TEST_LTO=off\n";

/// 時刻を書き換えるために `path` を開く。
#[cfg(windows)]
fn open(path: &Path) -> std::io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    // FILE_WRITE_ATTRIBUTES で開く。ディレクトリも開けるように FILE_FLAG_BACKUP_SEMANTICS を付ける。
    fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(path)
}

/// 時刻を書き換えるために `path` を開く。
#[cfg(not(windows))]
fn open(path: &Path) -> std::io::Result<fs::File> {
    fs::File::open(path)
}

/// `folder` の下のファイルの大きさ (バイト)。
fn size(folder: &Path) -> Result<u64, String> {
    walk(folder)?.iter().filter(|path| !path.is_dir()).map(|path| Ok(path.symlink_metadata().map_err(at(path))?.len())).sum()
}

/// 戻した途中結果が育ち過ぎたか。
fn grown() -> Result<bool, String> {
    let first = Path::new(FIRST);
    if !first.is_file() {
        return Ok(false);
    }
    let first: u64 = read(first)?.trim().parse().map_err(|error| format!("{FIRST}: {error}"))?;
    let now = size(Path::new(TARGET))?;
    println!("途中結果 {} MB (一から作ったとき {} MB)", now / 1_000_000, first / 1_000_000);
    Ok(now.saturating_mul(100) > first.saturating_mul(GROWN))
}

/// 途中結果を戻した後、ビルドの前に: ソースの時刻を、今の中身を初めて見た時刻にし、ビルドの設定を後の段へ渡す。
///
/// 配る設定のまま作る (`shipped`) ジョブには、増分ビルドの設定を渡さない: 機械語の分け方と LTO を変えるので、変えた crate を丸ごと作り直す。
/// `keeps` は、この run が途中結果を残すか。
pub fn fresh(shipped: bool, keeps: bool) -> Result<bool, String> {
    if keeps && grown()? {
        println!("途中結果が育ち過ぎたので、一から作る");
        remove(Path::new(TARGET))?;
    }
    let list = Path::new(LIST);
    let before = if list.is_file() { times::read(&read(list)?).ok_or_else(|| format!("{LIST} を読めない"))? } else { Times::new() };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?.as_secs();
    let (seen, changed) = times::seen(&before, &git::hashes()?, now);
    // ディレクトリの時刻は、中身を書き換えると変わるので、ファイルの後に。
    for (path, seen) in seen.iter().rev() {
        let path = Path::new(path);
        let when = UNIX_EPOCH.checked_add(Duration::from_secs(seen.at)).ok_or_else(|| format!("{LIST} の時刻が大きすぎる: {}", seen.at))?;
        open(path).and_then(|file| file.set_times(FileTimes::new().set_accessed(when).set_modified(when))).map_err(at(path))?;
    }
    fs::create_dir_all(TARGET).map_err(at(Path::new(TARGET)))?;
    write(list, &times::written(&seen))?;
    println!("{}", if before.is_empty() { "引き継ぐ途中結果が無いので、全てを作る".to_owned() } else { format!("途中結果から変わったファイル {} 個", changed.len()) });
    let me = std::env::current_exe().map_err(|error| error.to_string())?;
    tell("GITHUB_ENV", &format!("{}RUSTC_WRAPPER={}\n", if shipped { "" } else { SETTINGS }, me.display()))?;
    Ok(true)
}

/// 途中結果を残す前に: 試験の実行ファイル (sake の試験の約 300 本で 4 GB) を消す。無い実行ファイルは cargo がリンクし直すだけで、一つ 1 秒もかからない。
/// `host` なら、機械の外の目標 (wasm32) の途中結果も消す: Node の試験を選んだ run だけが使い、全ての PR が 740 MB を戻していた。
pub fn trim(host: bool) -> Result<bool, String> {
    let target = Path::new(TARGET);
    forget_fonts(Path::new(FONTS))?;
    let folders = |dir: &Path| -> Result<Vec<std::path::PathBuf>, String> {
        let entries = fs::read_dir(dir).map_err(at(dir))?.collect::<Result<Vec<_>, _>>().map_err(at(dir))?;
        Ok(entries.into_iter().map(|entry| entry.path()).filter(|path| path.is_dir()).collect())
    };
    let name = |path: &Path| path.file_name().and_then(|name| name.to_str()).unwrap_or("").to_owned();
    for folder in folders(target)? {
        if host && (name(&folder).starts_with("wasm32-") || name(&folder) == "release") {
            remove(&folder)?;
        }
    }
    // cargo は、作ったものを build/<crate>/<hash>/out に、何を作ったかを隣の fingerprint に置く。--target を付けると、その名前の下にも。
    let mut builds = Vec::new();
    for folder in folders(target)? {
        builds.extend(folders(&folder)?.into_iter().filter(|inner| name(inner) != "build").map(|inner| inner.join("build")));
        builds.push(folder.join("build"));
    }
    for build in builds.iter().filter(|build| build.is_dir()) {
        for unit in folders(build)?.iter().map(|package| folders(package)).collect::<Result<Vec<_>, _>>()?.concat() {
            let (about, out) = (unit.join("fingerprint"), unit.join("out"));
            let test = about.is_dir() && walk(&about)?.iter().any(|path| name(path).starts_with("test-"));
            if test && out.is_dir() {
                for made in walk(&out)?.iter().filter(|path| path.is_file() && path.extension().is_none_or(|kind| kind != "d")) {
                    fs::remove_file(made).map_err(at(made))?;
                }
            }
        }
    }
    // 前の設定で残った増分ビルドの途中データは、戻すたびに付いて回るので消す。
    // (target/<profile>/incremental と、--target を付けた target/<triple>/<profile>/incremental)
    let mut kept = folders(target)?;
    for folder in folders(target)? {
        kept.extend(folders(&folder)?);
    }
    for incremental in kept.iter().filter(|path| name(path) == "incremental" && path.is_dir()) {
        remove(incremental)?;
    }
    if !Path::new(FIRST).is_file() {
        write(Path::new(FIRST), &format!("{}\n", size(target)?))?;
    }
    Ok(true)
}

/// 機械のフォントは Microsoft のファイルで、公開のリポジトリの actions の cache は fork の PR からも読めるので、残さない (使う run が
/// `sake-ci fonts` で配布元から取り直す)。
fn forget_fonts(fonts: &Path) -> Result<(), String> {
    if fonts.is_dir() {
        remove(fonts)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    #[test]
    fn nothing_kept_for_the_next_run_holds_microsoft_fonts() {
        assert!(Path::new(super::FONTS).starts_with(super::TARGET), "cache に残すのは target/ の全て");
        let fonts = std::env::temp_dir().join(format!("sake-ci-fonts-{}", std::process::id()));
        fs::create_dir_all(&fonts).unwrap();
        fs::write(fonts.join("msgothic.ttc"), "font").unwrap();
        super::forget_fonts(&fonts).unwrap();
        assert!(!fonts.exists());
        super::forget_fonts(&fonts).unwrap();
        let keep = include_str!("../../../.github/actions/keep/action.yml");
        let (before, _) = keep.split_once("actions/cache/save").unwrap();
        assert!(before.contains("sake-ci trim"), "残す前に消す");
    }
}
