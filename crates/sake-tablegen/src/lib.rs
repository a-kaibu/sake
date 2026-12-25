//! build script が、Windows 実機の出力 (guest/ の golden) から表の Rust を作り、`OUT_DIR` に書くときの道具。
//!
//! 字句は [`Lines`] と [`table`] で組み立てる (String への書き込みは失敗しないので、誤りを返さない形で書く)。
//! `OUT_DIR` に書くのは [`write`]・[`emit`]・[`pair`] だけで、どれも整数の書き方 ([`readable`]) を通す。

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

mod cp932;
mod literal;

pub use cp932::decoded;
pub use literal::readable;

/// 表を書く関数の答え。
pub type Done = Result<(), Box<dyn Error>>;

/// 測った出力 `golden` から作れなかった理由に、その名前を付ける。
pub fn of<T>(golden: &str, made: Result<T, String>) -> Result<T, String> {
    made.map_err(|error| format!("{golden}: {error}"))
}

/// 表の Rust `code` を `OUT_DIR/<name>` に書く。
pub fn write(out: &Path, name: &str, code: &str) -> Done {
    write_bytes(out, name, readable(code).as_bytes())
}

/// `include_bytes!` で読む表 `bytes` を `OUT_DIR/<name>` に書く。
pub fn write_bytes(out: &Path, name: &str, bytes: &[u8]) -> Done {
    Ok(fs::write(out.join(name), bytes)?)
}

/// golden の中身。golden が変われば作り直すよう cargo に伝える。
pub fn read(golden: &Path) -> Result<String, Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", golden.display());
    fs::read_to_string(golden).map_err(|error| format!("{}: {error}", golden.display()).into())
}

/// UTF-8 でない golden の中身。[`read`] と同じに、変われば作り直すよう cargo に伝える。
pub fn read_bytes(golden: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", golden.display());
    fs::read(golden).map_err(|error| format!("{}: {error}", golden.display()).into())
}

/// golden `golden` を `generate` で表にして `OUT_DIR/<name>` に書く。
pub fn emit(out: &Path, golden: &Path, name: &str, generate: impl Fn(&str) -> Result<String, String>) -> Done {
    let table = generate(&read(golden)?).map_err(|error| format!("{}: {error}", golden.display()))?;
    write(out, name, &table)
}

/// guest の二つの golden `names` を `generate` で一つの表にして `OUT_DIR/<name>` に書く。
pub fn pair(guest: &Path, out: &Path, names: [&str; 2], name: &str, generate: fn(&str, &str) -> Result<String, String>) -> Done {
    let [first, second] = names.map(|golden| read(&guest.join(golden)));
    let table = generate(&first?, &second?).map_err(|error| format!("{names:?}: {error}"))?;
    write(out, name, &table)
}

/// ワークスペースの guest/ と、表を書く `OUT_DIR`。build script の始めに一度だけ求める。
pub fn places() -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let root = manifest.parent().and_then(Path::parent).ok_or("ワークスペースの根が無い")?;
    Ok((root.join("guest"), PathBuf::from(std::env::var("OUT_DIR")?)))
}

/// 作るソースへ字句を足す (String への書き込みは失敗しないので、誤りを返さない)。
pub trait Lines {
    /// `text` を足す。
    fn put(&mut self, text: std::fmt::Arguments<'_>);
    /// `text` と改行を足す。
    fn line(&mut self, text: std::fmt::Arguments<'_>);
    /// doc `doc` の行と、その項目 `code` の行を足す。
    fn item(&mut self, doc: &str, code: std::fmt::Arguments<'_>) {
        self.line(format_args!("/// {doc}"));
        self.line(code);
    }
}

impl Lines for String {
    fn put(&mut self, text: std::fmt::Arguments<'_>) {
        self.push_str(&std::fmt::format(text));
    }

    fn line(&mut self, text: std::fmt::Arguments<'_>) {
        self.put(text);
        self.push('\n');
    }
}

/// doc `doc` の付いた表 `head: [ty; N]` (`head` は `const NAME` など) の Rust。要素の字句は `items`。
#[must_use]
pub fn table(doc: &str, head: &str, ty: &str, items: &[String]) -> String {
    format!("/// {doc}\n{head}: [{ty}; {}] = [{}];\n", items.len(), items.join(", "))
}

/// 要素 `items` を一つずつの項目 `head_番号: ty` にした Rust。引き合う要素の多い表に使う: 一つの大きな配列にすると、要素を引く所ごとに
/// 配列の全体を検査し、Flux のメモリが要素の数の二乗で増える。
#[must_use]
pub fn each(doc: &str, head: &str, ty: &str, items: &[String]) -> String {
    let mut out = String::new();
    for (number, item) in items.iter().enumerate() {
        out.item(doc, format_args!("{head}_{number}: {ty} = {item};"));
    }
    out
}

/// doc `doc` の付いた表 `head: [ty; N]` の Rust。要素は `items` を Debug で書く。
#[must_use]
pub fn debug_table<T: std::fmt::Debug>(doc: &str, head: &str, ty: &str, items: &[T]) -> String {
    let listed: Vec<String> = items.iter().map(|item| format!("{item:?}")).collect();
    table(doc, head, ty, &listed)
}

/// doc `doc` の付いた `pub const name: [u32; N]` の表 (値は 8 桁の 16 進) の Rust。
#[must_use]
pub fn u32_table(doc: &str, name: &str, entries: &[u32]) -> String {
    let listed: Vec<String> = entries.iter().map(|entry| format!("{entry:#010x}")).collect();
    table(doc, &format!("pub const {name}"), "u32", &listed)
}

/// `0x` の 16 進の 32 ビット。
pub fn hex(text: &str) -> Result<u32, String> {
    let digits = text.strip_prefix("0x").ok_or_else(|| format!("16 進でない: {text}"))?;
    u32::from_str_radix(digits, 16).map_err(|error| format!("{text}: {error}"))
}

/// ゲストが呼ぶ前に置く最後のエラー (これが残れば変えない)。
pub const MARK: u32 = 1234;

/// `0x` の 16 進の 32 ビットを符号付きで。
pub fn signed(text: &str) -> Result<i32, String> {
    Ok(hex(text)?.cast_signed())
}

/// `V error=E` を値と最後のエラーへ。
pub fn value_error(text: &str) -> Result<(i32, u32), String> {
    let (value, error) = text.split_once(" error=").ok_or_else(|| format!("error の無い行: {text}"))?;
    Ok((signed(value)?, hex(error)?))
}

/// `name=VALUE` の欄の値 (行は空白で分けた欄の並び)。
pub fn field(line: &str, name: &str) -> Result<u32, String> {
    let found = line.split(' ').find_map(|part| part.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')));
    hex(found.ok_or_else(|| format!("{name} の無い行: {line}"))?)
}

/// 行の `name=` の後の、`,` で区切った語。
pub fn words(line: &str, name: &str) -> Result<Vec<u32>, String> {
    let start = line.find(&format!(" {name}=")).ok_or_else(|| format!("{name}= が無い: {line}"))?;
    let rest = line.get(start.saturating_add(name.len()).saturating_add(2)..).unwrap_or("");
    let value = rest.split(' ').next().unwrap_or("");
    commas(value)
}

/// `,` で区切った 16 進の語。
pub fn commas(text: &str) -> Result<Vec<u32>, String> {
    text.split(',').map(hex).collect()
}

/// 書かれなかった語の印。
pub const UNTOUCHED: u32 = 0xCCCC_CCCC;

/// 名前 `prefix` の後ろの残りの行。
pub fn after<'a>(golden: &'a str, prefix: &'a str) -> impl Iterator<Item = &'a str> {
    golden.lines().filter_map(move |line| line.strip_prefix(prefix))
}

/// 番号 (16 進) と `mark` で始まる行 `line` の、番号が `next` のときの残り。
pub fn numbered(line: &str, mark: char, next: usize) -> Result<&str, String> {
    let (index, rest) = line.split_once(mark).ok_or_else(|| format!("{mark:?} の無い状態の行: {line}"))?;
    if usize::try_from(hex(index)?).ok() == Some(next) { Ok(rest) } else { Err(format!("番号の順に並ばない状態の行: {line}")) }
}

/// 表 `tables` (説明、前置き、行の型、行) を `out` へ続けて書く。
pub fn put_tables<'a>(out: &mut String, tables: impl IntoIterator<Item = (&'a str, &'a str, String, Vec<String>)>) -> Result<(), String> {
    for (doc, head, ty, items) in tables {
        if items.is_empty() {
            return Err(format!("{doc} の行が無い"));
        }
        out.put(format_args!("{}", table(doc, head, &ty, &items)));
    }
    Ok(())
}

/// 測った出力の数 `text`。
pub fn number<T: std::str::FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("数でない: {text}"))
}

/// `\uXXXX` を戻した文字列。
pub fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("\\u") {
        out.push_str(rest.get(..at).ok_or("切れ目")?);
        let hex = rest.get(at.saturating_add(2)..at.saturating_add(6)).ok_or_else(|| format!("短い \\u: {text}"))?;
        let unit = u32::from_str_radix(hex, 16).map_err(|error| format!("{text}: {error}"))?;
        out.push(char::from_u32(unit).ok_or_else(|| format!("文字でない \\u{hex}"))?);
        rest = rest.get(at.saturating_add(6)..).ok_or("切れ目")?;
    }
    out.push_str(rest);
    Ok(out)
}
