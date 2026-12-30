//! 部品から実行ファイルを組み立てる。

use super::*;

const fn align(value: u32, to: u32) -> u32 {
    value.div_ceil(to).saturating_mul(to)
}

fn put(out: &mut Vec<u8>, at: u32, bytes: &[u8]) {
    let at = usize::clamped(at);
    let end = at.saturating_add(bytes.len());
    if out.len() < end {
        out.resize(end, 0);
    }
    if let Some(target) = out.get_mut(at..end) {
        target.copy_from_slice(bytes);
    }
}

fn len32(len: usize) -> u32 {
    u32::clamped(len)
}

/// `C:\written.txt` を作り、確保した `size` バイトを一度の WriteFile で書いて閉じる実行ファイル (大きな
/// 書き込みをホストが少しずつ終える場合の試験と、性能契約の copy-once)。
#[must_use]
pub fn writer(size: u32) -> Vec<u8> {
    let call = Call::kernel32;
    program(
        &[
            call("CreateFileA", &[Arg::Name(Name::Written), Arg::Value(0x4000_0000), Arg::Value(0), Arg::Value(0), Arg::Value(2), Arg::Value(0x80), Arg::Value(0)]),
            call("VirtualAlloc", &[Arg::Value(0), Arg::Value(size), Arg::Value(0x3000), Arg::Value(4)]),
            call("WriteFile", &[Arg::Result(0), Arg::Result(1), Arg::Value(size), Arg::Data(0), Arg::Value(0)]),
            call("CloseHandle", &[Arg::Result(0)]),
        ],
        &[],
    )
}

/// 機械語 `code` に続けて `calls` を (`times` があればその回数だけ繰り返して) 行う実行ファイル。繰り返すなら、
/// 初めの `once` 個の呼び出しは繰り返しの前に一度だけ行う。
pub(super) fn build(code: &[u8], calls: &[Call], data: &[u8], times: Option<core::num::NonZeroU32>, once: usize, section: CodeSection) -> Vec<u8> {
    let (prologue, data) = (code, data.get(..DATA_MAX.min(data.len())).unwrap_or(&[]));
    // import する関数 (DLL と名前)。同じ DLL の関数は一つの記述子に並べる。
    let mut imports: Vec<(Dll, &str)> = Vec::new();
    for import in calls.iter().map(|call| (call.dll, call.function)).chain([(Dll::Kernel32, "ExitProcess")]) {
        if !imports.contains(&import) {
            imports.push(import);
        }
    }
    let mut dlls: Vec<Dll> = Vec::new();
    for (dll, _) in &imports {
        if !dlls.contains(dll) {
            dlls.push(*dll);
        }
    }
    let functions = |dll: Dll| imports.iter().filter(move |(owner, _)| *owner == dll).map(|(_, name)| *name);
    // DLL ごとの名前の表とアドレスの表の大きさ (終わりの 0 を含む)。
    let table_len = |dll: Dll| len32(functions(dll).count()).saturating_add(1).saturating_mul(4);
    let tables_len = dlls.iter().fold(0u32, |len, &dll| len.saturating_add(table_len(dll)));

    // コードの大きさ: 引数ごとに push imm32 (5) か push [imm32] (6)、呼び出しごとに
    // call [imm32] (6) と mov [imm32], eax (5)、終わりの push eax (1) と call [imm32] (6)。
    let arg_len = |arg: &Arg| if matches!(arg, Arg::Result(_)) { 6u32 } else { 5 };
    // 繰り返すなら mov edi, imm32 (5)、dec edi (1)、jnz rel32 (6)。
    let looping = if times.is_some() { 12u32 } else { 0 };
    let code_len = calls.iter().fold(len32(prologue.len()).saturating_add(7).saturating_add(looping), |len, call| call.args.iter().fold(len.saturating_add(11), |len, arg| len.saturating_add(arg_len(arg))));
    let idata_rva = align(CODE_RVA.saturating_add(code_len), ALIGN);
    // import の表: 記述子 (DLL ごとに一つと終わりの 0)、名前の表、アドレスの表、関数の名前、DLL の名前。
    let lookups = idata_rva.saturating_add(len32(dlls.len()).saturating_add(1).saturating_mul(20));
    let iats = lookups.saturating_add(tables_len);
    let mut hints = iats.saturating_add(tables_len);
    let mut idata = Vec::new();
    // 関数ごとのアドレスの表の欄 (呼び出しが `call [欄]` で使う)。
    let mut slots: Vec<((Dll, &str), u32)> = Vec::new();
    let (mut lookup, mut iat) = (lookups, iats);
    for (index, &dll) in dlls.iter().enumerate() {
        let descriptor_at = len32(index).saturating_mul(20);
        let mut offset = 0u32;
        for name in functions(dll) {
            put(&mut idata, hints.saturating_sub(idata_rva).saturating_add(2), name.as_bytes());
            put(&mut idata, lookup.saturating_sub(idata_rva).saturating_add(offset), &hints.to_le_bytes());
            put(&mut idata, iat.saturating_sub(idata_rva).saturating_add(offset), &hints.to_le_bytes());
            slots.push(((dll, name), iat.saturating_add(offset)));
            hints = align(hints.saturating_add(3).saturating_add(len32(name.len())), 2);
            offset = offset.saturating_add(4);
        }
        put(&mut idata, descriptor_at, &[lookup, 0, 0, 0, iat].map(u32::to_le_bytes).concat());
        lookup = lookup.saturating_add(table_len(dll));
        iat = iat.saturating_add(table_len(dll));
    }
    let mut end = hints;
    for (index, &dll) in dlls.iter().enumerate() {
        put(&mut idata, len32(index).saturating_mul(20).saturating_add(12), &end.to_le_bytes());
        put(&mut idata, end.saturating_sub(idata_rva), dll.file());
        end = end.saturating_add(len32(dll.file().len()));
    }
    let idata_len = end.saturating_sub(idata_rva);
    let data_rva = align(idata_rva.saturating_add(idata_len), ALIGN);
    let results_rva = data_rva.saturating_add(len32(DATA_MAX));
    let names_rva = results_rva.saturating_add(len32(calls.len()).saturating_mul(4));
    let mut names_area = Vec::new();
    let mut name_at = Vec::new();
    for name in Name::ALL {
        name_at.push((name, names_rva.saturating_add(len32(names_area.len()))));
        names_area.extend_from_slice(name.path());
    }
    let data_span = names_rva.saturating_add(len32(names_area.len())).saturating_sub(data_rva);
    let size = align(data_rva.saturating_add(data_span), ALIGN);
    let mut data_section = data.to_vec();
    data_section.resize(DATA_MAX, 0);
    data_section.resize(usize::clamped(names_rva.saturating_sub(data_rva)), 0);
    data_section.extend_from_slice(&names_area);

    let slot = |dll: Dll, name: &str| BASE.saturating_add(slots.iter().find(|(import, _)| *import == (dll, name)).map_or(0, |(_, at)| *at));
    let result = |index: usize| BASE.saturating_add(results_rva).saturating_add(len32(index).saturating_mul(4));
    let mut code = prologue.to_vec();
    let mut start = code.len();
    for (index, call) in calls.iter().enumerate() {
        if index == once.min(calls.len()) {
            start = mark_loop(&mut code, times);
        }
        for arg in call.args.iter().rev() {
            let value = match *arg {
                Arg::Value(value) => value,
                Arg::Data(offset) => BASE.saturating_add(data_rva).saturating_add(offset),
                Arg::Name(name) => BASE.saturating_add(name_at.iter().find(|(known, _)| *known == name).map_or(0, |(_, at)| *at)),
                Arg::Result(earlier) => {
                    // 行っていない呼び出しは、この呼び出しの (まだ 0 の) 欄を読む。
                    code.extend_from_slice(&[0xFF, 0x35]);
                    code.extend_from_slice(&result(earlier.min(index)).to_le_bytes());
                    continue;
                }
            };
            code.push(0x68);
            code.extend_from_slice(&value.to_le_bytes());
        }
        code.extend_from_slice(&[0xFF, 0x15]);
        code.extend_from_slice(&slot(call.dll, call.function).to_le_bytes());
        code.push(0xA3);
        code.extend_from_slice(&result(index).to_le_bytes());
    }
    if once >= calls.len() {
        start = mark_loop(&mut code, times);
    }
    if times.is_some() {
        code.extend_from_slice(&[0x4F, 0x0F, 0x85]);
        let back = len32(code.len()).saturating_add(4).saturating_sub(len32(start));
        code.extend_from_slice(&0u32.wrapping_sub(back).to_le_bytes());
    }
    code.extend_from_slice(&[0x50, 0xFF, 0x15]);
    code.extend_from_slice(&slot(Dll::Kernel32, "ExitProcess").to_le_bytes());

    // データ領域は内容の長さによらず DATA_MAX バイトで、結果の表と名前の表が続く。
    let sections: [Section<'_>; 3] = [
        (b".text\0\0\0", CODE_RVA, &code, len32(code.len()), section.characteristics()),
        (b".idata\0\0", idata_rva, &idata, idata_len, 0xC000_0040),
        (b".data\0\0\0", data_rva, &data_section, data_span, 0xC000_0040),
    ];
    assemble(&sections, idata_rva, idata_len, size)
}

/// 繰り返すなら回数を EDI に置く `mov edi, imm32` を足す。繰り返しの頭 (その後の位置) を返す。
fn mark_loop(code: &mut Vec<u8>, times: Option<core::num::NonZeroU32>) -> usize {
    if let Some(times) = times {
        code.push(0xBF);
        code.extend_from_slice(&times.get().to_le_bytes());
    }
    code.len()
}

/// ヘッダとセクションを並べた実行ファイル。
fn assemble(sections: &[Section<'_>; 3], idata_rva: u32, idata_len: u32, size: u32) -> Vec<u8> {
    let mut file = Vec::new();
    put(&mut file, 0, b"MZ");
    put(&mut file, 0x3C, &0x40u32.to_le_bytes());
    put(&mut file, 0x40, b"PE\0\0");
    // COFF: i386、セクション 3、オプションヘッダ 224 バイト、実行ファイル・再配置の情報なし。
    let coff = [0x014Cu16.to_le_bytes(), 3u16.to_le_bytes()].concat();
    put(&mut file, 0x44, &coff);
    put(&mut file, 0x54, &[224u16.to_le_bytes(), 0x0103u16.to_le_bytes()].concat());
    let optional = 0x58u32;
    let field = |file: &mut Vec<u8>, offset: u32, value: u32| put(file, optional.saturating_add(offset), &value.to_le_bytes());
    put(&mut file, optional, &0x010Bu16.to_le_bytes());
    field(&mut file, 16, CODE_RVA);
    field(&mut file, 28, BASE);
    field(&mut file, 32, ALIGN);
    field(&mut file, 36, FILE_ALIGN);
    put(&mut file, optional.saturating_add(40), &4u16.to_le_bytes());
    put(&mut file, optional.saturating_add(48), &4u16.to_le_bytes());
    field(&mut file, 56, size);
    field(&mut file, 60, FILE_ALIGN);
    // コンソールのサブシステム。
    put(&mut file, optional.saturating_add(68), &3u16.to_le_bytes());
    field(&mut file, 72, 0x0010_0000);
    field(&mut file, 76, 0x1000);
    field(&mut file, 80, 0x0010_0000);
    field(&mut file, 84, 0x1000);
    field(&mut file, 92, 16);
    field(&mut file, 96 + 8, idata_rva);
    field(&mut file, 96 + 12, idata_len);
    let mut raw = FILE_ALIGN;
    for (index, (name, rva, contents, span, characteristics)) in sections.iter().enumerate() {
        let at = optional.saturating_add(224).saturating_add(len32(index).saturating_mul(40));
        let raw_size = align(len32(contents.len()), FILE_ALIGN);
        put(&mut file, at, *name);
        put(&mut file, at.saturating_add(8), &[*span, *rva, raw_size, if raw_size == 0 { 0 } else { raw }].map(u32::to_le_bytes).concat());
        put(&mut file, at.saturating_add(36), &characteristics.to_le_bytes());
        put(&mut file, raw, contents);
        raw = raw.saturating_add(raw_size);
    }
    file.resize(usize::clamped(raw), 0);
    file
}

/// 関数の表の一行 (名前と引数の数)。
pub type Signature = (&'static str, u8);

/// 任意のバイト列を、`functions` の関数の呼び出しの列とデータに読む (fuzz の入力)。
///
/// 先頭の 1 バイトがデータの長さ (0 から 255)、続いてデータ、残りは呼び出しの列である。呼び出しは関数の
/// 番号の 1 バイトと、引数ごとに種類の 1 バイトと値の 4 バイトからなる。種類の下位 3 ビットは
/// 即値・データの中の位置・小さな値 (0 から 15)・よく使う特別な値 (疑似ハンドル、`INFINITE`、
/// 無効なハンドル)・前の呼び出しのどれかの結果 (値で選ぶ)・名前の表のファイル名 (値で選ぶ)・
/// 直前の呼び出しの結果 (6 と 7。作ったハンドルを続けて使い、閉じる列が多く出る) を選ぶ。
/// 最初の呼び出しの「前の呼び出しの結果」は 0 になる。足りないバイトは 0 と読む。
#[must_use]
pub fn from_bytes(bytes: &[u8], functions: &[Signature]) -> (Vec<Call>, Vec<u8>) {
    const SPECIAL: [u32; 6] = [0xFFFF_FFFF, 0xFFFF_FFFE, 0xFFFF_FFF5, 0xFFFF_FFF4, 0xFFFF_FFF6, 0x8000_0000];
    let mut rest = bytes.iter().copied();
    let mut byte = || rest.next();
    let len = usize::from(byte().unwrap_or(0));
    let data: Vec<u8> = (0..len).map_while(|_| byte()).collect();
    let mut calls = Vec::new();
    while let Some(index) = byte() {
        let Some(&(function, count)) = functions.get(usize::from(index).checked_rem(functions.len()).unwrap_or(0)) else { break };
        let mut args = Vec::new();
        for _ in 0..count {
            let kind = byte().unwrap_or(0);
            let value = u32::from_le_bytes([byte().unwrap_or(0), byte().unwrap_or(0), byte().unwrap_or(0), byte().unwrap_or(0)]);
            let pick = |len: usize| usize::clamped(value).checked_rem(len).unwrap_or(0);
            let earlier = calls.len();
            args.push(match kind & 7 {
                0 => Arg::Value(value),
                1 => Arg::Data(value.checked_rem(len32(DATA_MAX)).unwrap_or(0)),
                2 => Arg::Value(value % 16),
                3 => Arg::Value(SPECIAL.get(pick(SPECIAL.len())).copied().unwrap_or(0)),
                4 if earlier > 0 => Arg::Result(pick(earlier)),
                5 => Arg::Name(Name::ALL.get(pick(Name::ALL.len())).copied().unwrap_or(Name::Data)),
                6 | 7 if earlier > 0 => Arg::Result(earlier.saturating_sub(1)),
                _ => Arg::Value(0),
            });
        }
        calls.push(Call { dll: Dll::Kernel32, function, args });
    }
    (calls, data)
}
