//! `sake prof fetch`: VN Mirror Archive の体験版を置き場へ落とし、SHA-256 と大きさを確かめて展開する。
//!
//! 置き場 (`--cache`、無ければ `SAKE_MIRROR_CACHE`、`XDG_CACHE_HOME/sake-mirror`、`HOME/.cache/sake-mirror`
//! の順) の中身:
//!
//! | 所 | 中身 |
//! | --- | --- |
//! | `index.tsv` | 目録の索引 ([`crate::mirror::write_index`])。`--refresh` で目録を取り直す |
//! | `files/<sha256>.<拡張子>` | 確かめたファイル (途中は `.part`、続きから取る) |
//! | `games/<sha256>/` | 展開した中身 (終えたら `.sake-done` を置く) |
//!
//! 目録とファイルは curl で取る (プロキシと証明書は curl の設定のまま)。ZIP は unzip (名前は CP932)、
//! 他の書庫は 7z (7zz・7za) で展開する。展開した名前は全て UTF-8 にする (ホストの記憶域は UTF-8 の名前で
//! ゲストの名前と照らす。UTF-8 でない名前は CP932 として読み直す)。

use std::fs::File;
use std::io::{BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::mirror::{Archive, Entry, MANIFEST_URL, index, read_index, write_index};
use sha2::{Digest, Sha256};

/// 展開を終えた印のファイル。
const DONE: &str = ".sake-done";

/// 置き場の場所。
///
/// # 契約
/// - 後: `chosen`、無ければ環境変数 SAKE_MIRROR_CACHE・XDG_CACHE_HOME/sake-mirror・HOME/.cache/sake-mirror の最初にあるもの、どれも無ければ ./sake-mirror
pub fn cache_dir(chosen: Option<PathBuf>) -> PathBuf {
    let env = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    chosen
        .or_else(|| env("SAKE_MIRROR_CACHE"))
        .or_else(|| env("XDG_CACHE_HOME").map(|dir| dir.join("sake-mirror")))
        .or_else(|| env("HOME").map(|dir| dir.join(".cache").join("sake-mirror")))
        .unwrap_or_else(|| PathBuf::from("sake-mirror"))
}

/// 外のコマンドを動かし、成功を確かめる。
///
/// # 契約
/// - 拒む: 起こせないか失敗すれば、コマンドの名前と理由
/// - 後: コマンドが成功した
/// - 変える: 外のファイル
fn run(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let status = command.status().map_err(|error| format!("{name} を起こせない: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("{name} が失敗した ({status})")) }
}

/// 索引を読む (無いか `refresh` なら目録を取って作る)。
///
/// # 契約
/// - 拒む: 目録を取れない・読めない、索引を読み書きできなければ理由
/// - 後: 落とせるファイルの行
/// - 変える: 外のファイル (置き場の index.tsv)
/// - 失敗: 変えうる 外のファイル — 置き場のディレクトリだけ作ることがある
pub fn entries(cache: &Path, refresh: bool) -> Result<Vec<Entry>, String> {
    let path = cache.join("index.tsv");
    if !refresh && path.is_file() {
        let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        return read_index(&text).map_err(|error| format!("{}: {error}", path.display()));
    }
    std::fs::create_dir_all(cache).map_err(|error| format!("{}: {error}", cache.display()))?;
    eprintln!("sake prof: 目録 {MANIFEST_URL} を読む");
    let mut child = Command::new("curl").args(["-sSfL", "--retry", "3", MANIFEST_URL]).stdout(Stdio::piped()).spawn().map_err(|error| format!("curl を起こせない: {error}"))?;
    let read = match child.stdout.take() {
        Some(stdout) => index(BufReader::with_capacity(1 << 20, stdout)),
        None => Err("curl の出力を読めない".to_owned()),
    };
    let status = child.wait().map_err(|error| format!("curl を待てない: {error}"))?;
    if !status.success() {
        return Err(format!("目録を取れない (curl {status})"));
    }
    let entries = read?;
    let temporary = cache.join("index.tsv.part");
    std::fs::write(&temporary, write_index(&entries)).map_err(|error| format!("{}: {error}", temporary.display()))?;
    std::fs::rename(&temporary, &path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(entries)
}

/// ファイルの SHA-256 (小文字の 16 進) と大きさ。
///
/// # 契約
/// - 拒む: 読めなければ理由
/// - 後: 中身の SHA-256 と バイト数
fn digest(path: &Path) -> Result<(String, u64), String> {
    let mut file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer).map_err(|error| format!("{}: {error}", path.display()))?;
        let Some(chunk) = buffer.get(..read).filter(|chunk| !chunk.is_empty()) else { break };
        hasher.update(chunk);
        size = size.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
    }
    let hex: String = hasher.finalize().iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text });
    Ok((hex, size))
}

/// ファイルを落とし、SHA-256 と大きさを確かめる (確かめたものがあればそれを使う)。
///
/// # 契約
/// - 拒む: 取れない、SHA-256 か大きさが目録と違えば理由 (違う中身は消す)
/// - 後: 確かめたファイルの場所
/// - 変える: 外のファイル (置き場の files/)
/// - 失敗: 変えうる 外のファイル — 途中の `.part` が残り、次は続きから取る
pub fn download(cache: &Path, entry: &Entry) -> Result<PathBuf, String> {
    let files = cache.join("files");
    std::fs::create_dir_all(&files).map_err(|error| format!("{}: {error}", files.display()))?;
    let extension = entry.filename.rsplit_once('.').map_or_else(|| "bin".to_owned(), |(_, extension)| extension.to_ascii_lowercase());
    let path = files.join(format!("{}.{extension}", entry.sha256));
    if path.is_file() {
        return Ok(path);
    }
    let part = files.join(format!("{}.part", entry.sha256));
    eprintln!("sake prof: {} ({} バイト) を落とす", entry.filename, entry.size);
    run(Command::new("curl").args(["-sSfL", "--retry", "3", "-C", "-", "-o"]).arg(&part).arg(&entry.url))?;
    let (hash, size) = digest(&part)?;
    if hash != entry.sha256 || size != entry.size {
        std::fs::remove_file(&part).map_err(|error| format!("{}: {error}", part.display()))?;
        return Err(format!("{} が目録と違う (SHA-256 {hash}、{size} バイト。目録は {}、{} バイト)", entry.filename, entry.sha256, entry.size));
    }
    std::fs::rename(&part, &path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// 7z の名前 (7z・7zz・7za の最初に動くもの)。
///
/// # 契約
/// - 後: `-h` で起こせた最初の名前。どれも無ければ `None`
fn seven_zip() -> Option<&'static str> {
    ["7z", "7zz", "7za"].into_iter().find(|name| Command::new(name).arg("-h").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok())
}

/// 落としたファイルを置き場の games/ へ展開する (展開を終えていればそれを使う)。
///
/// # 契約
/// - 前: `file` は `entry` の確かめたファイル
/// - 拒む: 展開の道具が無いか失敗すれば理由
/// - 後: 展開したディレクトリ (書庫でなければファイルを写したもの)
/// - 変える: 外のファイル (置き場の games/)
/// - 失敗: 変えうる 外のファイル — 展開の途中の中身が残り、次は初めから展開し直す
pub fn extract(cache: &Path, entry: &Entry, file: &Path) -> Result<PathBuf, String> {
    let dir = cache.join("games").join(&entry.sha256);
    if dir.join(DONE).is_file() {
        return Ok(dir);
    }
    std::fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    match Archive::of(&entry.filename) {
        // unzip は地域の設定が UTF-8 でなければ、CP932 から直した名前を `#Uxxxx` に崩す。
        Archive::Zip => run(Command::new("unzip").env("LC_ALL", "C.UTF-8").args(["-q", "-o", "-O", "CP932"]).arg(file).arg("-d").arg(&dir))?,
        Archive::SevenZip => {
            let tool = seven_zip().ok_or_else(|| format!("{} の展開に 7z (7zz・7za) が要る。落としたファイルは {}", entry.filename, file.display()))?;
            run(Command::new(tool).args(["x", "-y", "-bso0", "-bsp0"]).arg(format!("-o{}", dir.display())).arg(file))?;
        }
        Archive::Plain => {
            let name = Path::new(&entry.filename).file_name().map_or_else(|| PathBuf::from("file"), PathBuf::from);
            std::fs::copy(file, dir.join(name)).map_err(|error| format!("{}: {error}", dir.display()))?;
        }
    }
    utf8_names(&dir)?;
    std::fs::write(dir.join(DONE), &entry.sha256).map_err(|error| format!("{}: {error}", dir.display()))?;
    Ok(dir)
}

/// 名前のバイト列を UTF-8 の名前にする: UTF-8 ならそのまま、そうでなければ CP932 として読む。
///
/// # 契約
/// - 拒む: UTF-8 でも CP932 でもない列なら `None` @test(names_become_utf8_from_cp932)
/// - 後: UTF-8 の列ならその文字列、他は CP932 (Windows 実機の表) で読んだ文字列 @test(names_become_utf8_from_cp932)
#[must_use]
pub fn utf8_name(bytes: &[u8]) -> Option<String> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Some(text.to_owned());
    }
    let units = sake::win::kernel32::codepage::cp932::decode(bytes, sake::win::kernel32::codepage::cp932::Invalid::Fail).ok()?;
    // CP932 の表の文字は基本多言語面のサロゲートでない文字なので、名前はいつも文字列になる。
    sake::text::Wtf8::from_units(&units).as_str().map(str::to_owned)
}

/// unzip が地域の設定で表せない文字を崩した `#U` と 16 進 4 桁の並びを含む。
///
/// # 契約
/// - 後: `#U` の後に 16 進の数字が 4 つ続く所があれば真 @test(names_become_utf8_from_cp932)
fn mangled(name: &str) -> bool {
    name.as_bytes().windows(6).any(|run| run.starts_with(b"#U") && run.get(2..).is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit)))
}

/// `dir` の下 (深さを問わない) の UTF-8 でない名前を、CP932 として読んだ UTF-8 の名前に付け替える。
///
/// # 契約
/// - 拒む: 読めないディレクトリ、UTF-8 でも CP932 でもない名前、unzip が `#Uxxxx` に崩した名前、付け替えられない名前があれば理由 @test(names_become_utf8_from_cp932)
/// - 後: `dir` の下の全ての名前が UTF-8 @test(names_become_utf8_from_cp932)
/// - 変える: 外のファイル (名前)
/// - 失敗: 変えうる 外のファイル — 途中までの名前は付け替えたまま
pub fn utf8_names(dir: &Path) -> Result<(), String> {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let read = std::fs::read_dir(&current).map_err(|error| format!("{}: {error}", current.display()))?;
        for item in read {
            let item = item.map_err(|error| format!("{}: {error}", current.display()))?;
            let name = item.file_name();
            let path = match name.to_str() {
                Some(text) if mangled(text) => return Err(format!("{}: 展開の道具が名前を `#Uxxxx` に崩した (unzip を UTF-8 の地域の設定で動かす)", item.path().display())),
                Some(_) => item.path(),
                None => {
                    let fixed = utf8_name(name.as_encoded_bytes()).ok_or_else(|| format!("{}: UTF-8 でも CP932 でもない名前", item.path().display()))?;
                    let target = current.join(fixed);
                    std::fs::rename(item.path(), &target).map_err(|error| format!("{}: {error}", target.display()))?;
                    target
                }
            };
            if path.is_dir() {
                pending.push(path);
            }
        }
    }
    Ok(())
}

/// ディレクトリの下の実行ファイル (拡張子 exe) を大きい順に。
///
/// # 契約
/// - 後: `dir` の下 (深さを問わない) の拡張子が exe (大小を区別しない) のファイルと大きさ、大きい順
pub fn executables(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(read) = std::fs::read_dir(&current) else { continue };
        for item in read.flatten() {
            let path = item.path();
            match item.file_type() {
                Ok(kind) if kind.is_dir() => pending.push(path),
                Ok(kind) if kind.is_file() && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("exe")) => {
                    found.push((path, item.metadata().map_or(0, |meta| meta.len())));
                }
                Ok(_) | Err(_) => {}
            }
        }
    }
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    found
}

#[cfg(all(test, unix))]
mod tests {
    /// 展開した書庫の CP932 の名前は UTF-8 に付け替わり、UTF-8 の名前はそのまま、どちらでもない名前は拒む。
    #[test]
    fn names_become_utf8_from_cp932() {
        use std::os::unix::ffi::OsStrExt as _;
        use super::{utf8_name, utf8_names};
        // 「体験版」「ゲーム」の CP932 の列。
        let trial = b"\x91\xcc\x8c\xb1\x94\xc5";
        let game = b"\x83\x51\x81\x5b\x83\x80.exe";
        assert_eq!(utf8_name(trial).as_deref(), Some("体験版"));
        assert_eq!(utf8_name("体験版".as_bytes()).as_deref(), Some("体験版"));
        // 先頭のバイトだけで終わる列は CP932 でも読めない。
        assert_eq!(utf8_name(b"\x81"), None);
        let scratch = sake_harness::Scratch::new("utf8-names").unwrap();
        let dir = scratch.join(std::ffi::OsStr::from_bytes(trial));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join(std::ffi::OsStr::from_bytes(game)), b"MZ").unwrap();
        std::fs::write(scratch.join("そのまま.txt"), b"").unwrap();
        utf8_names(scratch.path()).unwrap();
        assert_eq!(std::fs::read(scratch.join("体験版").join("ゲーム.exe")).unwrap(), b"MZ");
        assert!(scratch.join("そのまま.txt").is_file());
        std::fs::write(scratch.join(std::ffi::OsStr::from_bytes(b"\x81")), b"").unwrap();
        assert!(utf8_names(scratch.path()).unwrap_err().contains("UTF-8 でも CP932 でもない"));
        // C の地域の設定の unzip が崩した名前も拒む (展開し直させる)。
        let mangled = sake_harness::Scratch::new("utf8-mangled").unwrap();
        std::fs::write(mangled.join("#U4f53#U9a13.exe"), b"").unwrap();
        assert!(utf8_names(mangled.path()).unwrap_err().contains("#Uxxxx"));
    }
}
