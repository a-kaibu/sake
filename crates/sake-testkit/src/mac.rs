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
    let mut answers = ANSWERS.lines().filter_map(|line| line.strip_prefix("run "));
    let mut all = Vec::new();
    for line in FILES.lines() {
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        if let ["case", name] = *words.as_slice() {
            all.push((name, Vec::new(), answers.next().ok_or("答えが足りない")?));
            continue;
        }
        let bad = || format!("読めない行: {line}");
        match *words.as_slice() {
            ["file", size] => all.last_mut().ok_or_else(bad)?.1 = vec![0; size.parse().map_err(|_| bad())?],
            ["at", at, hex] => put(&mut all.last_mut().ok_or_else(bad)?.1, at.parse().map_err(|_| bad())?, hex)?,
            ["run" | "end"] | [] => {}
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
