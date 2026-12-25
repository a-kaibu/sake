//! 字と結合する記号を一つの字に合成する表 (crates/sake-dwrite-core/src/compositions.rs) を、Unicode の正準分解 (guest/ucd/Compositions.txt) から作る。

/// 16 進の符号位置。基本多言語面の外は表の語に入らない。
fn unit(text: &str) -> Result<u16, String> {
    u16::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"))
}

/// Compositions.txt の中身 `source` の表: 字・記号・合成した字の 2 バイトずつ (little endian) の組が、字と記号の順に並ぶ。
///
/// # Errors
/// 行が `字;記号;合成した字` の書き方と違うか、字と記号の順でないか、行が無い。
pub fn generate(source: &str) -> Result<Vec<u8>, String> {
    let (mut bytes, mut before) = (Vec::new(), None);
    for line in source.lines() {
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(';').collect();
        let [base, mark, made] = fields.as_slice() else { return Err(format!("書き方の違う行: {line}")) };
        let key = (unit(base)?, unit(mark)?);
        if before.is_some_and(|before| before >= key) {
            return Err(format!("字と記号の順でない: {line}"));
        }
        before = Some(key);
        for half in [key.0, key.1, unit(made)?] {
            bytes.extend(half.to_le_bytes());
        }
    }
    if bytes.is_empty() {
        return Err("行が無い".to_owned());
    }
    Ok(bytes)
}
