//! 本物の macOS 26 が答えを出した Mac の実行ファイル (crates/sake-macho/tests/macos) と、それを元に作るプログラム。

/// 実行ファイルの列。`case 名前`、`file 大きさ`、`at 位置 十六進` の行からなる。
const FILES: &str = include_str!("../../sake-macho/tests/macos/loads.txt");
/// macOS 26.7.3 の答え。`run ` で始まる行が、[`files`] の順に並ぶ。
const ANSWERS: &str = include_str!("../../sake-macho/tests/macos/answers.txt");

/// 一番ふつうの実行ファイルの名前と、その中のコードと始めのレジスタ (LC_UNIXTHREAD) の位置。
const PLAIN: &str = "plain";
const CODE: usize = 0x1000;
const REGISTERS: usize = 264;

/// 十六進の並びを読む。
///
/// # Errors
/// 十六進でないか、`file` をはみ出せばその理由。
fn put(file: &mut [u8], at: usize, hex: &str) -> Result<(), String> {
    for (step, digits) in hex.as_bytes().chunks(2).enumerate() {
        let byte = std::str::from_utf8(digits).ok().and_then(|digits| u8::from_str_radix(digits, 16).ok()).ok_or_else(|| format!("十六進でない: {hex}"))?;
        *at.checked_add(step).and_then(|at| file.get_mut(at)).ok_or_else(|| format!("{at} がファイルの外"))? = byte;
    }
    Ok(())
}

/// 記録された全ての実行ファイルの、名前・中身・macOS の答え。
///
/// # Errors
/// 記録の形が崩れていれば、その理由。
pub fn files() -> Result<Vec<(&'static str, Vec<u8>, &'static str)>, String> {
    recorded(FILES, ANSWERS)
}

/// macOS 26 が答えを出した、動的リンクの実行ファイルの名前・中身・答え (crates/sake-mac/tests/macos、kikizake の組
/// dynamic)。
///
/// # Errors
/// 記録の形が崩れていれば、その理由。
pub fn dynamic_files() -> Result<Vec<(&'static str, Vec<u8>, &'static str)>, String> {
    recorded(include_str!("../../sake-mac/tests/macos/dynamic.txt"), include_str!("../../sake-mac/tests/macos/dynamic.answers.txt"))
}

/// 組 dynamic の場合の名前と、その標準入力 (`input <回数> <十六進>` の行のある場合だけ)。
///
/// # Errors
/// 記録の形が崩れていれば、その理由。
pub fn dynamic_inputs() -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    let mut name = "";
    let mut all = Vec::new();
    for line in include_str!("../../sake-mac/tests/macos/dynamic.txt").lines() {
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        let bad = || format!("読めない行: {line}");
        match *words.as_slice() {
            ["case", case] => name = case,
            ["input", _] => all.push((name, Vec::new())),
            ["input", times, hex] => {
                let mut once = vec![0; hex.len().div_euclid(2)];
                put(&mut once, 0, hex)?;
                all.push((name, once.repeat(times.parse().map_err(|_| bad())?)));
            }
            _ => {}
        }
    }
    Ok(all)
}

/// 実行ファイルの列 `files` と、その答え `answers` を読む。
fn recorded(files: &'static str, answers: &'static str) -> Result<Vec<(&'static str, Vec<u8>, &'static str)>, String> {
    let mut answers = answers.lines().filter_map(|line| line.strip_prefix("run "));
    let mut all = Vec::new();
    for line in files.lines() {
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        if let ["case", name] = *words.as_slice() {
            all.push((name, Vec::new(), answers.next().ok_or("答えが足りない")?));
            continue;
        }
        let bad = || format!("読めない行: {line}");
        match *words.as_slice() {
            ["file", size] => all.last_mut().ok_or_else(bad)?.1 = vec![0; size.parse().map_err(|_| bad())?],
            ["at", at, hex] => put(&mut all.last_mut().ok_or_else(bad)?.1, at.parse().map_err(|_| bad())?, hex)?,
            // (標準入力は [`dynamic_inputs`] が読む)
            ["run" | "end"] | ["input", ..] | [] => {}
            [first, ..] if first.starts_with('#') => {}
            _ => return Err(bad()),
        }
    }
    if answers.next().is_some() {
        return Err("答えが余る".to_owned());
    }
    Ok(all)
}

/// 一番ふつうの実行ファイルのコードを `code` に、始めのレジスタを `registers` に替えたもの。レジスタの番号は
/// x86_THREAD_STATE64 の順 (rax rbx rcx rdx rdi rsi rbp rsp r8 … r15 rip rflags)。
///
/// # Errors
/// コードかレジスタがファイルに入らなければ、その理由。
pub fn program(code: &[u8], registers: &[(usize, u64)]) -> Result<Vec<u8>, String> {
    let (_, mut file, _) = files()?.into_iter().find(|file| file.0 == PLAIN).ok_or("元の実行ファイルが無い")?;
    let place = |file: &mut Vec<u8>, at: usize, bytes: &[u8]| {
        let end = at.checked_add(bytes.len());
        end.and_then(|end| file.get_mut(at..end)).map(|room| room.copy_from_slice(bytes)).ok_or_else(|| format!("{at} がファイルの外"))
    };
    place(&mut file, CODE, code)?;
    for (index, value) in registers {
        place(&mut file, index.saturating_mul(8).saturating_add(REGISTERS), &value.to_le_bytes())?;
    }
    Ok(file)
}

/// 32 KiB のスタックへ頁をまたぐ番地で書き、読んで整数と倍精度で足し合わせるループを二度回し、和の 32 バイトを標準出力へ書いて
/// 終了コード 0 で終わるプログラム。一度めは誤差の無い計算だけで、その終わりの割り算が初めて不正確の印を立てる。
///
/// # Errors
/// 元の実行ファイルに入らなければ、その理由。
pub fn float_loop() -> Result<Vec<u8>, String> {
    const LOOP: [u8; 143] = [
        0x48, 0x81, 0xEC, 0x10, 0x80, 0x00, 0x00, 0x41, 0xBD, 0x02, 0x00, 0x00, 0x00, 0x41, 0xBC, 0x04, 0x00, 0x00, 0x00, 0x31,
        0xC9, 0x8D, 0x04, 0x49, 0x44, 0x01, 0xE0, 0x89, 0x44, 0x8C, 0x01, 0xFF, 0xC1, 0x81, 0xF9, 0x00, 0x20, 0x00, 0x00, 0x75,
        0xEC, 0x31, 0xC9, 0xF3, 0x0F, 0x6F, 0x4C, 0x8C, 0x01, 0x66, 0x0F, 0xFE, 0xC1, 0xF3, 0x0F, 0xE6, 0xD1, 0x66, 0x0F, 0x58,
        0xDA, 0xF2, 0x0F, 0x59, 0xD2, 0xF2, 0x0F, 0x58, 0xDA, 0x83, 0xC1, 0x04, 0x81, 0xF9, 0x00, 0x20, 0x00, 0x00, 0x75, 0xDB,
        0x41, 0xFF, 0xCC, 0x75, 0xBE, 0xB8, 0x03, 0x00, 0x00, 0x00, 0xF2, 0x0F, 0x2A, 0xE8, 0xF2, 0x0F, 0x5E, 0xDD, 0x41, 0xFF,
        0xCD, 0x75, 0xA6, 0xF3, 0x0F, 0x7F, 0x04, 0x24, 0x66, 0x0F, 0x11, 0x5C, 0x24, 0x10, 0xBF, 0x01, 0x00, 0x00, 0x00, 0x48,
        0x89, 0xE6, 0xBA, 0x20, 0x00, 0x00, 0x00, 0xB8, 0x04, 0x00, 0x00, 0x02, 0x0F, 0x05, 0x31, 0xFF, 0xB8, 0x01, 0x00, 0x00,
        0x02, 0x0F, 0x05,
    ];
    program(&LOOP, &[])
}

/// 動的リンクの実行ファイルの置かれる番地 (ずらす前)。
const BASE: u64 = 0x1_0000_0000;
/// コードと、書き換える欄の、ファイルの中の位置 (番地は [`BASE`] にこれを足したもの)。
pub const DYNAMIC_CODE: u64 = 0x800;
/// 書き換える欄の始まり。欄は 8 バイトずつ並ぶ。
pub const DYNAMIC_SLOTS: u64 = PAGE;
const PAGE: u64 = 0x1000;

/// 動的リンカが番地を書く欄。
#[derive(Clone, Copy, Debug)]
pub enum Slot<'a> {
    /// libSystem の名前の番地。
    Import(&'a str),
    /// このファイルの、先頭からこの距離の番地。
    Own(u64),
}

/// ロードコマンド。
fn command(out: &mut Vec<u8>, id: u32, body: &[u8]) -> Result<(), String> {
    let size = u32::try_from(body.len().next_multiple_of(8).saturating_add(8)).map_err(|error| error.to_string())?;
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(body);
    out.resize(out.len().next_multiple_of(8), 0);
    Ok(())
}

/// `LC_SEGMENT_64`。`address`・大きさ・ファイルの中の位置・ファイルのバイト数、上限と初めの権限、旗。
fn segment(out: &mut Vec<u8>, [address, size, offset, bytes]: [u64; 4], rights: u32, flags: u32) -> Result<(), String> {
    let mut body = vec![0; 16];
    for value in [address, size, offset, bytes] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    for value in [rights, rights, 0, flags] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    command(out, 0x19, &body)
}

/// 書き換えの表 (`dyld_chained_fixups_header` と、その指すもの)。欄は一つの鎖。
fn fixups(slots: &[Slot<'_>]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut names = vec![0];
    let mut imports = Vec::new();
    let mut words = Vec::new();
    let mut count = 0_u32;
    for (number, slot) in slots.iter().enumerate() {
        // (次の欄までは 4 バイト単位で 2)
        let next: u64 = if number.saturating_add(1) == slots.len() { 0 } else { 2 << 51 };
        let word = match slot {
            Slot::Own(offset) => *offset,
            Slot::Import(name) => {
                let at = u32::try_from(names.len()).map_err(|error| error.to_string())?;
                names.extend_from_slice(name.as_bytes());
                names.push(0);
                // 一つめのライブラリ
                imports.extend_from_slice(&(1 | at << 9).to_le_bytes());
                let import = u64::from(count);
                count = count.saturating_add(1);
                1 << 63 | import
            }
        };
        words.extend_from_slice(&(word | next).to_le_bytes());
    }
    // 見出し 28 バイトと詰め物、セグメント四つの表、データのセグメントの欄、取り込みの表、名前
    let (starts, fields) = (32_u32, 24_u32);
    let table = starts.saturating_add(fields).saturating_add(24);
    let strings = table.saturating_add(u32::try_from(imports.len()).map_err(|error| error.to_string())?);
    let mut blob = Vec::new();
    for value in [0, starts, table, strings, count, 1, 0, 0, 4, 0, 0, fields, 0, 0, 24] {
        blob.extend_from_slice(&u32::to_le_bytes(value));
    }
    blob.truncate(usize::try_from(starts.saturating_add(fields)).map_err(|error| error.to_string())?);
    blob.extend_from_slice(&24_u32.to_le_bytes());
    // 頁の大きさと、番地を距離で書く形
    blob.extend_from_slice(&0x0006_1000_u32.to_le_bytes());
    blob.extend_from_slice(&DYNAMIC_SLOTS.to_le_bytes());
    blob.extend_from_slice(&0_u32.to_le_bytes());
    // 一頁で、初めの欄は頁の先頭
    blob.extend_from_slice(&1_u32.to_le_bytes());
    blob.extend_from_slice(&imports);
    blob.extend_from_slice(&names);
    Ok((blob, words))
}

/// `main` が `code` で、`slots` の欄を持つ動的リンクの実行ファイル (chained fixups と `LC_MAIN`、libSystem を読み込む)。
/// 欄は読み書きできる頁にあり、動的リンカが書いた後で読むだけになる (`__DATA_CONST`)。
///
/// # Errors
/// コードか欄が頁に入らなければ、その理由。
pub fn dynamic(code: &[u8], slots: &[Slot<'_>]) -> Result<Vec<u8>, String> {
    let (blob, words) = fixups(slots)?;
    let size = u64::try_from(blob.len()).map_err(|error| error.to_string())?;
    let linkedit = DYNAMIC_SLOTS.saturating_add(PAGE);
    let mut commands = Vec::new();
    segment(&mut commands, [0, BASE, 0, 0], 0, 0)?;
    segment(&mut commands, [BASE, PAGE, 0, PAGE], 5, 0)?;
    segment(&mut commands, [BASE.saturating_add(DYNAMIC_SLOTS), PAGE, DYNAMIC_SLOTS, PAGE], 3, 0x10)?;
    segment(&mut commands, [BASE.saturating_add(linkedit), PAGE, linkedit, size], 1, 0)?;
    command(&mut commands, 0xE, b"\x0c\0\0\0/usr/lib/dyld\0")?;
    command(&mut commands, 0xC, b"\x18\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0/usr/lib/libSystem.B.dylib\0")?;
    let mut main = DYNAMIC_CODE.to_le_bytes().to_vec();
    main.extend_from_slice(&0_u64.to_le_bytes());
    command(&mut commands, 0x8000_0028, &main)?;
    let mut table = u32::try_from(linkedit).map_err(|error| error.to_string())?.to_le_bytes().to_vec();
    table.extend_from_slice(&u32::try_from(size).map_err(|error| error.to_string())?.to_le_bytes());
    command(&mut commands, 0x8000_0034, &table)?;
    let length = u32::try_from(commands.len()).map_err(|error| error.to_string())?;
    let mut file = Vec::new();
    // MH_EXECUTE、コマンド八つ、MH_DYLDLINK と MH_PIE
    for value in [0xFEED_FACF, 0x0100_0007, 3, 2, 8, length, 0x20_0004, 0] {
        file.extend_from_slice(&u32::to_le_bytes(value));
    }
    file.extend_from_slice(&commands);
    let mut place = |at: u64, bytes: &[u8], room: u64| {
        let at = usize::try_from(at).map_err(|error| error.to_string())?;
        if file.len() > at || u64::try_from(bytes.len()).map_err(|error| error.to_string())? > room {
            return Err(format!("{at} に入らない"));
        }
        file.resize(at, 0);
        file.extend_from_slice(bytes);
        Ok(())
    };
    place(DYNAMIC_CODE, code, DYNAMIC_SLOTS.saturating_sub(DYNAMIC_CODE))?;
    place(DYNAMIC_SLOTS, &words, PAGE)?;
    place(linkedit, &blob, PAGE)?;
    file.resize(file.len().next_multiple_of(0x1000), 0);
    Ok(file)
}
