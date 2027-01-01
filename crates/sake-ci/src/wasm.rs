//! Wasm のバイト列の節。

/// `bytes` の頭の LEB128 の数と、残り。
fn number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0_usize;
    for (at, byte) in bytes.iter().enumerate().take(5) {
        // 節の長さと要素数は u32。5 バイト目は下位 4 ビットだけを使える。
        if at == 4 && byte & 0xF0 != 0 {
            return None;
        }
        value |= usize::from(byte & 0x7F).checked_shl(u32::try_from(at).ok()?.checked_mul(7)?)?;
        if byte & 0x80 == 0 {
            return Some((value, bytes.get(at.checked_add(1)?..)?));
        }
    }
    None
}

/// 節の種類・本体と、その後の残り。
fn section(rest: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&kind, after) = rest.split_first()?;
    let (size, after) = number(after)?;
    let (body, after) = after.split_at_checked(size)?;
    Some((kind, body, after))
}

/// 節の並びを読んで、custom の節の名前を集める。
fn named(mut rest: &[u8]) -> Option<Vec<String>> {
    let mut found = Vec::new();
    while !rest.is_empty() {
        let (kind, body, after) = section(rest)?;
        if kind == 0 {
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

/// 節の本体のサイズ (0 は custom、10 は code、11 は data)、関数の本体の数とバイト数。
#[derive(Debug, PartialEq, Eq)]
struct Sizes {
    payload: [usize; 256],
    bodies: usize,
    body_bytes: usize,
}

/// code 節の要素数・各本体の長さを読み、本体の長さの合計を得る (命令の検証ではない)。
fn code_sizes(body: &[u8]) -> Option<(usize, usize)> {
    let (count, mut rest) = number(body)?;
    let mut bytes = 0usize;
    for _ in 0..count {
        let (size, after) = number(rest)?;
        let (_, after) = after.split_at_checked(size)?;
        bytes = bytes.checked_add(size)?;
        rest = after;
    }
    rest.is_empty().then_some((count, bytes))
}

/// module の節の枠と code 節の本体の数・長さを読む。型や命令は検証しない。
fn sizes(bytes: &[u8]) -> Option<Sizes> {
    let mut rest = bytes.strip_prefix(b"\0asm\x01\0\0\0")?;
    let mut result = Sizes { payload: [0; 256], bodies: 0, body_bytes: 0 };
    let mut code_seen = false;
    while !rest.is_empty() {
        let (kind, body, after) = section(rest)?;
        let slot = result.payload.get_mut(usize::from(kind))?;
        *slot = slot.checked_add(body.len())?;
        if kind == 10 {
            if code_seen {
                return None;
            }
            code_seen = true;
            (result.bodies, result.body_bytes) = code_sizes(body)?;
        }
        rest = after;
    }
    Some(result)
}

/// module 全体のバイト数、節の種類ごとの本体のバイト数 (番号順)、code 節の関数本体の数とバイト数。
///
/// # Errors
/// module または節の枠、code 節の本体の数・長さを読めない。
pub fn size_report(bytes: &[u8]) -> Result<String, String> {
    let measured = sizes(bytes).ok_or_else(|| "Wasm の節・関数本体の長さを読めない".to_owned())?;
    let payloads = measured.payload.iter().enumerate().filter(|(_, size)| **size != 0)
        .map(|(kind, size)| format!("{kind}:{size}")).collect::<Vec<_>>().join(",");
    Ok(format!("bytes={} section_payloads=[{payloads}] code_bodies={} code_body_bytes={}", bytes.len(), measured.bodies, measured.body_bytes))
}

/// brotli の圧縮の強さと窓 (2 の冪)。配る大きさの上限はこの設定で数えるので、変えるときは上限も測り直す。強さ 11 は約 3 分かかる。
const QUALITY: i32 = 9;
const WINDOW_BITS: i32 = 22;

/// `bytes` を brotli で圧縮したバイト数。ブラウザが受け取る量。
///
/// # Errors
///
/// 圧縮の失敗。
pub fn compressed_size(bytes: &[u8]) -> Result<usize, String> {
    let params = brotli::enc::BrotliEncoderParams { quality: QUALITY, lgwin: WINDOW_BITS, size_hint: bytes.len(), ..Default::default() };
    let mut compressed = Vec::new();
    brotli::BrotliCompress(&mut &*bytes, &mut compressed, &params).map_err(|error| format!("brotli で圧縮できない: {error}"))?;
    Ok(compressed.len())
}

/// 画素ごとに走る道で、呼び出しが残ってはいけないものの入っている場所。
const HOT: [&str; 5] = [
    "11sake_raster7shading",
    "11sake_raster7fixed3d7texture4sums",
    "7Texture8weighted",
    "11sake_raster7fixed3d5color4byte",
    "11sake_raster7fixed3d5stage8argument",
];

/// そのうち、配列の `map` が呼び出しになって残ると遅いもの。
const MAPPED: [&str; 4] = ["11sake_raster7shading7texture", "7Texture8weighted", "11sake_raster7fixed3d5color4byte", "11sake_raster7fixed3d5stage8argument"];

/// 画素を描く所で展開されずに残った関数の、`bytes` の中の名前 (名前の節に残る Rust の v0 の記号)。
///
/// 対象は、シェーダーを回す所 (`sake_raster::shading`) と固定機能のテクスチャの和 (`fixed3d::texture::sums`) の配列の `map` と、
/// 8 ビットの色を整数で混ぜる `across` (記号の型が `l` = `i32`)、一つの段の標本 `Sheet::sample` の中のクロージャ、テクスチャの標本 (`shading::texture`) の配列の `map` の中身 `try_map`。展開されないと、画素ごとに呼び出して値の並びを写し続ける。
///
/// # 契約
/// - 後: 当たる記号を出た順に返す。無ければ空 @test(an_array_map_left_in_the_shader_is_found) @test(a_texel_mix_left_in_the_shader_is_found)
pub fn unfolded_calls(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'_'))
        .filter_map(|word| std::str::from_utf8(word).ok())
        .filter(|word| word.starts_with("_R") && HOT.iter().any(|hot| word.contains(hot)))
        .filter(|word| word.contains("4core5array5drain") || word.contains("7texture6mixing6acrossl") || (word.starts_with("_RNC") && word.contains("5Sheet6sample")) || (word.contains("7try_map") && MAPPED.iter().any(|mapped| word.contains(mapped))))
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
    fn the_compressed_size_is_what_a_browser_downloads() {
        let repeated = b"sake".repeat(4096);
        let compressed = compressed_size(&repeated).unwrap();
        assert!(compressed < 64, "{compressed}");
    }

    #[test]
    fn section_and_code_payload_sizes_are_separate() {
        let module = [&b"\0asm\x01\0\0\0"[..], &[0, 2, 1, b'x'], &[10, 7, 2, 2, 0, 0x0b, 2, 0, 0x0b], &[11, 1, 0], &[0, 2, 1, b'y']].concat();
        let measured = sizes(&module).unwrap();
        assert_eq!((measured.payload[0], measured.payload[10], measured.payload[11]), (4, 7, 1));
        assert_eq!((measured.bodies, measured.body_bytes), (2, 4));
        assert_eq!(measured.payload.iter().sum::<usize>(), 12);
        assert_eq!(custom_sections(&module), Ok(vec!["x".to_owned(), "y".to_owned()]));
        assert_eq!(size_report(&module).unwrap(), "bytes=28 section_payloads=[0:4,10:7,11:1] code_bodies=2 code_body_bytes=4");
    }

    #[test]
    fn malformed_section_or_body_sizes_are_refused() {
        for rest in [
            &[0, 0x80][..], // 節の長さを読めない
            &[0, 0x80, 0x80, 0x80, 0x80, 0x10], // u32 に収まらない
            &[11, 2, 0], // 節が途中で終わる
            &[10, 3, 2, 1, 0], // 二つ目の本体が無い
            &[10, 3, 1, 2, 0], // 本体が途中で終わる
            &[10, 2, 0, 0], // 本体の後に余りがある
            &[10, 1, 0, 10, 1, 0], // code 節が二つある
        ] {
            let module = [&b"\0asm\x01\0\0\0"[..], rest].concat();
            assert!(size_report(&module).is_err());
        }
        assert!(size_report(b"MZ").is_err());
        assert_eq!(sizes(b"\0asm\x01\0\0\0").unwrap().bodies, 0);
    }

    #[test]
    fn an_array_map_left_in_the_shader_is_found() {
        let left = "_RNvXs0_NtNtCs1_4core5array5drainQINtB5_5DrainRNtNtNtCs2_11sake_raster7shading7program4ReadE";
        let elsewhere = "_RNvXs0_NtNtCs1_4core5array5drainQINtB5_5DrainRNtNtNtCs2_11sake_raster7fixed3d5stage5StageE";
        let names = format!("\x01\x7f{left}\x05{elsewhere}\x06_RNvNtCs2_11sake_raster7shading3run6binary");
        assert_eq!(unfolded_calls(names.as_bytes()), vec![left.to_owned()]);
        assert!(unfolded_calls(b"").is_empty());
        let sums = "_RNvXs0_NtNtCs1_4core5array5drainQINtB5_5DrainNCNvMs_NtNtNtCs2_11sake_raster7fixed3d7texture4sumsNtB2_8Weighted5mixed0";
        assert_eq!(unfolded_calls(format!("\x01{sums}").as_bytes()), vec![sums.to_owned()]);
    }

    #[test]
    fn a_texel_mix_left_in_the_shader_is_found() {
        let left = "_RINvNtNtNtCs1_11sake_raster7shading7texture6mixing6acrosslEB8_";
        let elsewhere = "_RINvNtNtNtCs1_11sake_raster7shading7texture6mixing6acrossfEB8_";
        let names = format!("\x01\x7f{left}\x05{elsewhere}");
        assert_eq!(unfolded_calls(names.as_bytes()), vec![left.to_owned()]);
        let down = "_RNCINvMNtNtNtCs1_11sake_raster7shading7texture5sheetNtB5_5Sheet6samplelE0Bb_";
        assert_eq!(unfolded_calls(format!("\x01{down}").as_bytes()), vec![down.to_owned()]);
        let mapped = "_RINvMsm_NtCs1_4core5arrayAlj4_7try_mapfNCINvMs_NtNtCs1_11sake_raster7shading7textureNtB5_7Texture5bytesE0EB2_";
        let bytes = "_RINvMsm_NtCs1_4core5arrayAfj4_7try_mapfNCINvMs_NtNtCs1_11sake_raster7fixed3d5color4byteE0EB2_";
        let arguments = "_RINvMsm_NtCs1_4core5arrayAINtNtB8_6option6OptionNtNtNtNtCs1_11sake_raster7fixed3d5stage8argument8ArgumentEj3_7try_mapE0EB2_";
        let weighted = "_RINvMsm_NtCs1_4core5arrayATllmEj4_7try_mapNCNvMNtNtCs1_11sake_raster7fixed3d7textureNtB3_7Texture8weighted0EB2_";
        for mapped in [mapped, bytes, arguments, weighted] {
            assert_eq!(unfolded_calls(format!("\x01{mapped}").as_bytes()), vec![mapped.to_owned()]);
        }
    }
}
