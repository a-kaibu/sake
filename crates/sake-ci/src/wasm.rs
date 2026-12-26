//! Wasm のバイト列の節。

/// `bytes` の頭の LEB128 の数と、残り。
fn number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0_usize;
    for (at, byte) in bytes.iter().enumerate().take(5) {
        value |= usize::from(byte & 0x7F).checked_shl(u32::try_from(at).ok()?.checked_mul(7)?)?;
        if byte & 0x80 == 0 {
            return Some((value, bytes.get(at.checked_add(1)?..)?));
        }
    }
    None
}

/// 節の並びを読んで、custom の節の名前を集める。
fn named(mut rest: &[u8]) -> Option<Vec<String>> {
    let mut found = Vec::new();
    while let Some((kind, after)) = rest.split_first() {
        let (size, after) = number(after)?;
        let (body, after) = after.split_at_checked(size)?;
        if *kind == 0 {
            let (length, name) = number(body)?;
            found.push(String::from_utf8(name.get(..length)?.to_vec()).ok()?);
        }
        rest = after;
    }
    Some(found)
}

/// Wasm の module `bytes` の custom の節の名前。
///
/// # Errors
///
/// Wasm の module でない。
pub fn custom_sections(bytes: &[u8]) -> Result<Vec<String>, String> {
    bytes.strip_prefix(b"\0asm\x01\0\0\0").and_then(named).ok_or_else(|| "Wasm の module でない".to_owned())
}

/// `bytes` の中の関数の名前 (名前の節に残る Rust の v0 の記号) のうち、シェーダーを回す所 (`sake_raster::shading`) で
/// 展開されずに残った配列の `map` のもの。展開されないと、値の並び (64 バイト) を呼ぶたびに写し続ける。
///
/// # 契約
/// - 後: 当たる記号を出た順に返す。無ければ空 @test(an_array_map_left_in_the_shader_is_found)
///
/// 篩型で絞らない: どんなバイト列でも
pub fn unfolded_maps(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'_'))
        .filter_map(|word| std::str::from_utf8(word).ok())
        .filter(|word| word.starts_with("_R") && word.contains("4core5array5drain") && word.contains("11sake_raster7shading"))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_custom_sections_are_named() {
        let long = [&[0, 0x82, 0x01, 4][..], b"name", &[0; 125]].concat();
        let module = [&b"\0asm\x01\0\0\0"[..], &[1, 1, 0], &long, &[0, 2, 1, b'x']].concat();
        assert_eq!(custom_sections(&module), Ok(vec!["name".to_owned(), "x".to_owned()]));
        assert!(custom_sections(&module[..20]).is_err());
        assert!(custom_sections(b"MZ").is_err());
    }

    #[test]
    fn an_array_map_left_in_the_shader_is_found() {
        let left = "_RNvXs0_NtNtCs1_4core5array5drainQINtB5_5DrainRNtNtNtCs2_11sake_raster7shading7program4ReadE";
        let elsewhere = "_RNvXs0_NtNtCs1_4core5array5drainQINtB5_5DrainRNtNtNtCs2_11sake_raster7fixed3d5stage5StageE";
        let names = format!("\x01\x7f{left}\x05{elsewhere}\x06_RNvNtCs2_11sake_raster7shading3run6binary");
        assert_eq!(unfolded_maps(names.as_bytes()), vec![left.to_owned()]);
        assert!(unfolded_maps(b"").is_empty());
    }
}
