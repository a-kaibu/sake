//! VN Mirror Archive (<https://a-kaibu.github.io/mirror/>) の目録。
//!
//! 目録 `manifest.json` (約 500 MB) を前から一度だけ読み ([`index`])、落とせるファイル (`download_url`
//! があるもの。動画は除く) を作品名・ブランド名と合わせた行 ([`Entry`]) にする。行は TSV
//! ([`write_index`]・[`read_index`]) で置き場に残し、探す ([`find`]) ときはそれを読む。
//! 目録の読み方は値を一つずつ読む小さな JSON の読み手で、`manufacturers`・`products`・`files` の
//! 配列の要素だけを一つずつ組み立てて捨てるので、目録の全体を手元に持たない。
//!
//! ダウンロードと展開は I/O なので sake-prof のコマンドの側 (src/fetch.rs) にある。ここは読み書きの
//! 規則だけで、試験は小さな目録で行う。

use core::fmt::Write as _;
use std::collections::BTreeMap;
use std::io::BufRead;

/// 目録の場所。
pub const MANIFEST_URL: &str = "https://a-kaibu.github.io/mirror/manifest.json";

/// 落とせるファイルの行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 中身の SHA-256 (小文字の 16 進 64 字)。
    pub sha256: String,
    /// バイト数。
    pub size: u64,
    /// 種類 (`trial`・`full`・`patch`・`other`)。
    pub kind: String,
    /// 元のファイル名。
    pub filename: String,
    /// 作品名。
    pub title: String,
    /// ブランド名。
    pub maker: String,
    /// ダウンロードの URL。
    pub url: String,
}

/// ファイルの展開の仕方 (ファイル名の拡張子で決める)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Archive {
    /// ZIP (`unzip`。名前は CP932 として読む)。
    Zip,
    /// LZH・RAR・7z・CAB・自己展開の EXE・分けた書庫 (`7z`)。
    SevenZip,
    /// 書庫でない (そのまま置く)。
    Plain,
}

impl Archive {
    /// ファイル名 `filename` の展開の仕方。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 拡張子 (大文字小文字を区別しない) が zip なら Zip、lzh・lha・rar・7z・cab・exe・数字だけなら SevenZip、他は Plain @test(archives_are_chosen_by_extension)
    #[must_use]
    pub fn of(filename: &str) -> Archive {
        let extension = filename.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
        match extension.as_str() {
            "zip" => Archive::Zip,
            "lzh" | "lha" | "rar" | "7z" | "cab" | "exe" => Archive::SevenZip,
            digits if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) => Archive::SevenZip,
            _ => Archive::Plain,
        }
    }
}

/// 目録の JSON の値 (要素一つ分だけ組み立てる)。
#[derive(Debug)]
enum Value {
    Null,
    Bool,
    Number(String),
    Text(String),
    List,
    Object(Vec<(String, Value)>),
}

impl Value {
    /// 物の欄 `key` の文 (無いか文でなければ空)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 物で `key` の値が文ならその文、他は空 @test(the_manifest_is_indexed_with_titles_and_makers)
    fn text(&self, key: &str) -> String {
        match self.field(key) {
            Some(Value::Text(text)) => text.clone(),
            Some(Value::Null | Value::Bool | Value::Number(_) | Value::List | Value::Object(_)) | None => String::new(),
        }
    }

    /// 物の欄 `key` の値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 物なら `key` の最初の値、他は `None` @test(the_manifest_is_indexed_with_titles_and_makers)
    fn field(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(fields) => fields.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            Value::Null | Value::Bool | Value::Number(_) | Value::Text(_) | Value::List => None,
        }
    }
}

/// JSON を前から一字ずつ読むもの。
struct Reader<R> {
    input: R,
    /// 読んだバイト数 (誤りの位置)。
    offset: u64,
}

impl<R: BufRead> Reader<R> {
    /// 次のバイトを見る (進めない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 読めなければ理由
    /// - 後: 次のバイト。終わりなら `None`
    fn peek(&mut self) -> Result<Option<u8>, String> {
        let buffer = self.input.fill_buf().map_err(|error| format!("目録を読めない: {error}"))?;
        Ok(buffer.first().copied())
    }

    /// 次のバイトを読む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 読めないか終わりなら理由
    /// - 後: 次のバイト (一つ進める)
    fn byte(&mut self) -> Result<u8, String> {
        let byte = self.peek()?.ok_or_else(|| format!("目録が {} バイト目で途切れた", self.offset))?;
        self.input.consume(1);
        self.offset = self.offset.saturating_add(1);
        Ok(byte)
    }

    /// 空白を飛ばして次のバイトを見る。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 読めないか終わりなら理由
    /// - 後: 空白でない次のバイト (進めない)
    fn next(&mut self) -> Result<u8, String> {
        loop {
            match self.peek()? {
                Some(b' ' | b'\t' | b'\n' | b'\r') => {
                    self.byte()?;
                }
                Some(byte) => return Ok(byte),
                None => return Err(format!("目録が {} バイト目で途切れた", self.offset)),
            }
        }
    }

    /// 空白を飛ばして `expected` を読む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 違うバイトなら位置と理由
    /// - 後: 一つ進める
    fn expect(&mut self, expected: u8) -> Result<(), String> {
        let byte = self.next()?;
        if byte != expected {
            return Err(format!("目録の {} バイト目: {:?} のはずが {:?}", self.offset, char::from(expected), char::from(byte)));
        }
        self.byte().map(|_| ())
    }

    /// 4 桁の 16 進 (`\u` の後)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 16 進でなければ理由
    /// - 後: その値
    fn hex4(&mut self) -> Result<u32, String> {
        let mut value = 0u32;
        for _ in 0..4 {
            let digit = char::from(self.byte()?).to_digit(16).ok_or_else(|| format!("目録の {} バイト目: \\u の後が 16 進でない", self.offset))?;
            value = value.wrapping_mul(16).wrapping_add(digit);
        }
        Ok(value)
    }

    /// 文を読む (引用符から引用符まで、逃がしを戻す)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 文でない、知らない逃がし、UTF-8 でない、対にならない代理なら理由
    /// - 後: 逃がしを戻した文 @test(the_manifest_is_indexed_with_titles_and_makers)
    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut bytes = Vec::new();
        loop {
            match self.byte()? {
                b'"' => break,
                b'\\' => {
                    let c = match self.byte()? {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let high = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&high) {
                                if self.byte()? != b'\\' || self.byte()? != b'u' {
                                    return Err(format!("目録の {} バイト目: 対にならない代理", self.offset));
                                }
                                let low = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return Err(format!("目録の {} バイト目: 対にならない代理", self.offset));
                                }
                                0x10000u32.wrapping_add(high.wrapping_sub(0xD800).wrapping_shl(10)).wrapping_add(low.wrapping_sub(0xDC00))
                            } else {
                                high
                            };
                            char::from_u32(code).ok_or_else(|| format!("目録の {} バイト目: 文字でない \\u", self.offset))?
                        }
                        other => return Err(format!("目録の {} バイト目: 知らない逃がし {:?}", self.offset, char::from(other))),
                    };
                    let mut buffer = [0u8; 4];
                    bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                }
                byte => bytes.push(byte),
            }
        }
        String::from_utf8(bytes).map_err(|_| format!("目録の {} バイト目: 文が UTF-8 でない", self.offset))
    }

    /// 文字の並び (`true`・`false`・`null`・数) を読む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 並びが空なら理由
    /// - 後: 区切り (`,`・`]`・`}`・空白) の前までの並び
    fn word(&mut self) -> Result<String, String> {
        let mut word = String::new();
        while let Some(byte) = self.peek()? {
            if matches!(byte, b',' | b']' | b'}' | b' ' | b'\t' | b'\n' | b'\r') {
                break;
            }
            word.push(char::from(self.byte()?));
        }
        if word.is_empty() {
            return Err(format!("目録の {} バイト目: 値が無い", self.offset));
        }
        Ok(word)
    }

    /// 配列の要素ごとに `each` を呼ぶ (`[` から `]` まで)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 配列の形でないか `each` が拒めば理由
    /// - 後: 要素ごとに順に `each` を呼んだ
    fn list(&mut self, mut each: impl FnMut(&mut Self) -> Result<(), String>) -> Result<(), String> {
        self.expect(b'[')?;
        if self.next()? == b']' {
            return self.byte().map(|_| ());
        }
        loop {
            each(self)?;
            match self.next()? {
                b',' => {
                    self.byte()?;
                }
                b']' => return self.byte().map(|_| ()),
                other => return Err(format!("目録の {} バイト目: 配列の中に {:?}", self.offset, char::from(other))),
            }
        }
    }

    /// 物の欄ごとに `each` を呼ぶ (`{` から `}` まで)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 物の形でないか `each` が拒めば理由
    /// - 後: 欄ごとに名前を渡して順に `each` を呼んだ (`each` が値を読む)
    fn object(&mut self, mut each: impl FnMut(&mut Self, String) -> Result<(), String>) -> Result<(), String> {
        self.expect(b'{')?;
        if self.next()? == b'}' {
            return self.byte().map(|_| ());
        }
        loop {
            let key = self.string()?;
            self.expect(b':')?;
            each(self, key)?;
            match self.next()? {
                b',' => {
                    self.byte()?;
                }
                b'}' => return self.byte().map(|_| ()),
                other => return Err(format!("目録の {} バイト目: 物の中に {:?}", self.offset, char::from(other))),
            }
        }
    }

    /// 値を一つ読む。配列の中身は読み飛ばす (物の欄は持つ)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: JSON の形でなければ理由
    /// - 後: 読んだ値 (配列は中身を持たない [`Value::List`])
    fn value(&mut self) -> Result<Value, String> {
        match self.next()? {
            b'{' => {
                let mut fields = Vec::new();
                self.object(|reader, key| {
                    fields.push((key, reader.value()?));
                    Ok(())
                })?;
                Ok(Value::Object(fields))
            }
            b'[' => {
                self.list(|reader| reader.value().map(|_| ()))?;
                Ok(Value::List)
            }
            b'"' => self.string().map(Value::Text),
            _ => {
                let word = self.word()?;
                match word.as_str() {
                    "null" => Ok(Value::Null),
                    "true" | "false" => Ok(Value::Bool),
                    number if number.parse::<f64>().is_ok() => Ok(Value::Number(word)),
                    _ => Err(format!("目録の {} バイト目: 知らない値 {word}", self.offset)),
                }
            }
        }
    }
}

/// ファイルの欄を読んだもの (作品名をまだ合わせていない)。
struct File {
    product: String,
    entry: Entry,
}

/// 目録 `input` (manifest.json) を読み、落とせるファイル (動画を除く) の行を作品名とブランド名と合わせて返す。
///
/// # Errors
///
/// 読めないか、JSON の形でないか、`schema_version` が 1 でない。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない、JSON の形でない、`schema_version` が 1 でなければ理由 @test(the_manifest_is_indexed_with_titles_and_makers)
/// - 後: `download_url` があって種類が `movie` でないファイルの行 (目録の順。同じ SHA-256 は最初の一つ)。作品・ブランドが無ければ名前は空 @test(the_manifest_is_indexed_with_titles_and_makers)
pub fn index(input: impl BufRead) -> Result<Vec<Entry>, String> {
    let mut reader = Reader { input, offset: 0 };
    let mut makers = BTreeMap::new();
    let mut products = BTreeMap::new();
    let mut files = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut schema = None;
    reader.object(|reader, key| match key.as_str() {
        "schema_version" => {
            schema = Some(reader.word()?);
            Ok(())
        }
        "manufacturers" => reader.list(|reader| {
            let maker = reader.value()?;
            makers.insert(maker.text("id"), maker.text("name"));
            Ok(())
        }),
        "products" => reader.list(|reader| {
            let product = reader.value()?;
            products.insert(product.text("id"), (product.text("title"), product.text("manufacturer_id")));
            Ok(())
        }),
        "files" => reader.list(|reader| {
            let file = reader.value()?;
            let url = file.text("download_url");
            let kind = file.text("kind");
            if url.is_empty() || kind == "movie" || !seen.insert(file.text("sha256")) {
                return Ok(());
            }
            let size = match file.field("size") {
                Some(Value::Number(number)) => number.parse::<u64>().map_err(|error| format!("ファイル {} の大きさ {number}: {error}", file.text("sha256")))?,
                Some(Value::Null | Value::Bool | Value::Text(_) | Value::List | Value::Object(_)) | None => 0,
            };
            files.push(File { product: file.text("product_id"), entry: Entry { sha256: file.text("sha256"), size, kind, filename: file.text("filename"), title: String::new(), maker: String::new(), url } });
            Ok(())
        }),
        _ => reader.value().map(|_| ()),
    })?;
    if schema.as_deref() != Some("1") {
        return Err(format!("目録の schema_version が 1 でない ({})", schema.unwrap_or_else(|| "無い".to_owned())));
    }
    Ok(files
        .into_iter()
        .map(|file| {
            let mut entry = file.entry;
            if let Some((title, maker)) = products.get(&file.product) {
                entry.title.clone_from(title);
                entry.maker = makers.get(maker).cloned().unwrap_or_default();
            }
            entry
        })
        .collect())
}

/// TSV の欄に置ける文にする (タブと改行を空白に、前後の空白を落とす)。
///
/// # 契約
/// - 前: なし
/// - 後: タブ・改行・復帰を空白にして前後を切った文 @test(the_index_is_read_back_as_written)
fn cell(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ").trim().to_owned()
}

/// 索引の TSV の見出し。
const HEADER: &str = "sake-mirror 1";

/// 行を TSV にする (一行目は見出し、各行は SHA-256・大きさ・種類・ファイル名・作品名・ブランド名・URL)。
///
/// # 契約
/// - 前: なし
/// - 後: [`read_index`] で同じ行 (欄のタブと改行は空白) に戻る TSV @test(the_index_is_read_back_as_written)
#[must_use]
pub fn write_index(entries: &[Entry]) -> String {
    let mut out = format!("{HEADER}\n");
    for entry in entries {
        let _ = writeln!(out, "{}\t{}\t{}\t{}\t{}\t{}\t{}", cell(&entry.sha256), entry.size, cell(&entry.kind), cell(&entry.filename), cell(&entry.title), cell(&entry.maker), cell(&entry.url));
    }
    out
}

/// TSV の索引を読む。
///
/// # Errors
///
/// 見出しが違うか、欄の数か大きさが読めない行。
///
/// # 契約
/// - 前: なし
/// - 拒む: 見出しが違う、欄が 7 つでない、大きさが数でなければ行の番号と理由 @test(the_index_is_read_back_as_written)
/// - 後: 書いた順の行 @test(the_index_is_read_back_as_written)
pub fn read_index(text: &str) -> Result<Vec<Entry>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err(format!("索引の見出しが {HEADER} でない"));
    }
    lines
        .enumerate()
        .map(|(number, line)| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [sha256, size, kind, filename, title, maker, url] = fields.as_slice() else {
                return Err(format!("索引の {} 行目: 欄が 7 つでない", number.saturating_add(2)));
            };
            let size = size.parse::<u64>().map_err(|error| format!("索引の {} 行目: 大きさ {size}: {error}", number.saturating_add(2)))?;
            Ok(Entry { sha256: (*sha256).to_owned(), size, kind: (*kind).to_owned(), filename: (*filename).to_owned(), title: (*title).to_owned(), maker: (*maker).to_owned(), url: (*url).to_owned() })
        })
        .collect()
}

/// 語 `query` に当たる行。8 字以上の 16 進だけなら SHA-256 の頭で、他は作品名・ブランド名・ファイル名に
/// 含むかで (英字の大小を区別しない) 探す。
///
/// # 契約
/// - 前: なし
/// - 後: 当たる行 (索引の順)。空の語は何にも当たらない @test(entries_are_found_by_name_or_hash)
#[must_use]
pub fn find<'e>(entries: &'e [Entry], query: &str) -> Vec<&'e Entry> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let hash = query.len() >= 8 && query.bytes().all(|byte| byte.is_ascii_hexdigit());
    entries
        .iter()
        .filter(|entry| if hash { entry.sha256.starts_with(&query) } else { [&entry.title, &entry.maker, &entry.filename].iter().any(|text| text.to_lowercase().contains(&query)) })
        .collect()
}

/// 行を一行の文にする (`SHA-256 の頭 大きさ 種類 ブランド / 作品 (ファイル名)`)。
///
/// # 契約
/// - 前: なし
/// - 後: SHA-256 の頭 12 字・MiB・種類・ブランド・作品・ファイル名を含む一行 @test(entries_are_found_by_name_or_hash)
#[must_use]
pub fn line(entry: &Entry) -> String {
    let head = entry.sha256.get(..12).unwrap_or(&entry.sha256);
    let tenths = entry.size.saturating_mul(10) / 1_048_576;
    format!("{head} {:>5}.{} MiB {:<6} {} / {} ({})", tenths / 10, tenths % 10, cell(&entry.kind), cell(&entry.maker), cell(&entry.title), cell(&entry.filename))
}
