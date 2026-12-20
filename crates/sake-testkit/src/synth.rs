//! 関数の呼び出しの列から、32 ビットの Windows の実行ファイルを作る。
//!
//! 互換層の関数を任意の引数で呼ぶ試験 (性質試験と fuzz) に使う。作る実行ファイルは、
//! 呼び出しを順に行い (引数を逆順に積み、import のアドレスの表を通して呼ぶ)、呼び出しごとに
//! 結果 (EAX) を結果の表に残し、最後の呼び出しの結果を終了コードとして `ExitProcess` を呼ぶ。
//! 引数には、即値のほか、書き込めるデータ領域の中の位置、前の呼び出しの結果 (作ったハンドルを
//! 使い、閉じる)、名前の表のファイル名を渡せる。
//!
//! | 位置 (RVA) | 中身 |
//! | --- | --- |
//! | 0x0000 | ヘッダ |
//! | 0x1000 | コード (読み出し・実行) |
//! | 0x2000 + コードの大きさ | import の表 (読み書き) |
//! | その後 | データ (DATA_MAX バイト)、結果の表 (呼び出しごとに 4 バイト)、名前の表 (読み書き) |

/// 置く位置 (再配置の情報を持たないので、この位置に置かれる)。
pub const BASE: u32 = 0x0040_0000;
/// データ領域の大きさの上限。
pub const DATA_MAX: usize = 0x1000;

const ALIGN: u32 = 0x1000;
const FILE_ALIGN: u32 = 0x200;
const CODE_RVA: u32 = 0x1000;

/// セクション一つ: 名前、位置、内容、大きさ、特性。
type Section<'a> = (&'a [u8; 8], u32, &'a [u8], u32, u32);

/// 名前の表のファイル名 (C:\ からの道筋、NUL で終わる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    /// 試験のゲストのデータ (`C:\data.txt`、[`crate::HEADLESS_DATA`] を置く)。
    Data,
    /// 無いファイル (`C:\missing.txt`)。
    Missing,
    /// 書くためのファイル (`C:\written.txt`)。
    Written,
    /// ディレクトリ (`C:\`)。
    Root,
}

impl Name {
    /// 全ての名前 (名前の表の順)。
    pub const ALL: [Name; 4] = [Name::Data, Name::Missing, Name::Written, Name::Root];

    /// NUL で終わる道筋。
    #[must_use]
    pub const fn path(self) -> &'static [u8] {
        match self {
            Name::Data => b"C:\\data.txt\0",
            Name::Missing => b"C:\\missing.txt\0",
            Name::Written => b"C:\\written.txt\0",
            Name::Root => b"C:\\\0",
        }
    }
}

/// 引数一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    /// 即値。
    Value(u32),
    /// データ領域の先頭からの位置のアドレス。
    Data(u32),
    /// `n` 番目 (0 から数える) の呼び出しの結果。まだ行っていない呼び出し (この呼び出し自身と
    /// その後) を指すなら 0 (結果の表は 0 で始まる)。
    Result(usize),
    /// 名前の表のファイル名のアドレス。
    Name(Name),
}

/// 関数を import する DLL (sake が関数の表を持つもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dll {
    /// kernel32.dll
    Kernel32,
    /// user32.dll
    User32,
    /// gdi32.dll
    Gdi32,
    /// winmm.dll
    Winmm,
    /// advapi32.dll
    Advapi32,
    /// ole32.dll
    Ole32,
    /// oleaut32.dll
    Oleaut32,
    /// version.dll
    Version,
    /// shell32.dll
    Shell32,
    /// mpr.dll
    Mpr,
    /// ddraw.dll
    Ddraw,
    /// dsound.dll
    Dsound,
}

impl Dll {
    /// import の表に書く名前 (NUL で終わる)。
    #[must_use]
    pub const fn file(self) -> &'static [u8] {
        match self {
            Dll::Kernel32 => b"kernel32.dll\0",
            Dll::User32 => b"user32.dll\0",
            Dll::Gdi32 => b"gdi32.dll\0",
            Dll::Winmm => b"winmm.dll\0",
            Dll::Advapi32 => b"advapi32.dll\0",
            Dll::Ole32 => b"ole32.dll\0",
            Dll::Oleaut32 => b"oleaut32.dll\0",
            Dll::Version => b"version.dll\0",
            Dll::Shell32 => b"shell32.dll\0",
            Dll::Mpr => b"mpr.dll\0",
            Dll::Ddraw => b"ddraw.dll\0",
            Dll::Dsound => b"dsound.dll\0",
        }
    }
}

/// 呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// 関数を import する DLL。
    pub dll: Dll,
    /// 関数の名前。
    pub function: &'static str,
    /// 引数 (stdcall で呼び出し先が捨てる数だけ渡す)。
    pub args: Vec<Arg>,
}

impl Call {
    /// kernel32 の関数 `function` を `args` で呼ぶ。
    #[must_use]
    pub fn kernel32(function: &'static str, args: &[Arg]) -> Call {
        Call { dll: Dll::Kernel32, function, args: args.to_vec() }
    }
}

const fn align(value: u32, to: u32) -> u32 {
    value.div_ceil(to).saturating_mul(to)
}

fn put(out: &mut Vec<u8>, at: u32, bytes: &[u8]) {
    let at = usize::try_from(at).unwrap_or(usize::MAX);
    let end = at.saturating_add(bytes.len());
    if out.len() < end {
        out.resize(end, 0);
    }
    if let Some(target) = out.get_mut(at..end) {
        target.copy_from_slice(bytes);
    }
}

fn len32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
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

/// `calls` を順に行い、`data` をデータ領域の初めの内容とする実行ファイル。
#[must_use]
pub fn program(calls: &[Call], data: &[u8]) -> Vec<u8> {
    program_after(&[], calls, data)
}

/// 入口 (コードの先頭、[`BASE`] + 0x1000) に機械語 `code` を置き、それに続けて `calls` を順に行い、最後の
/// EAX を終了コードとして `ExitProcess` を呼ぶ実行ファイル。`code` は終わりから抜けて呼び出しの列へ
/// 進むか、自分で戻らない (同じ番地に別の命令を置いた二つの実行ファイルを作るのに使う)。
#[must_use]
pub fn program_after(code: &[u8], calls: &[Call], data: &[u8]) -> Vec<u8> {
    build(code, calls, data, None, 0, CodeSection::ReadExecute)
}

/// [`program_after`] と同じ実行ファイルで、コードの領域へも書ける (自分の命令を書き換える機械語を試す)。
#[must_use]
pub fn self_modifying(code: &[u8]) -> Vec<u8> {
    build(code, &[], &[], None, 0, CodeSection::Writable)
}

/// コードの領域の権限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CodeSection {
    /// 読んで実行するだけ (書くと例外)。
    ReadExecute,
    /// 読み書きと実行。
    Writable,
}

impl CodeSection {
    /// セクションの表の Characteristics (コードを持ち、実行と読みを許す。書けるなら書きも)。
    const fn characteristics(self) -> u32 {
        match self {
            CodeSection::ReadExecute => 0x6000_0020,
            CodeSection::Writable => 0xE000_0020,
        }
    }
}

/// `calls` の列を `times` 回繰り返して行い、最後の EAX を終了コードとして `ExitProcess` を呼ぶ実行ファイル。
/// 回数は EDI に数える (呼び出し規約で呼ばれた側が保つレジスタ)。同じコードを繰り返すので、回数を変えた
/// 二つの実行の差は、呼び出しの列一回ごとの費用 (翻訳し終えた後の定常の費用) になる。
#[must_use]
pub fn program_repeated(calls: &[Call], data: &[u8], times: core::num::NonZeroU32) -> Vec<u8> {
    build(&[], calls, data, Some(times), 0, CodeSection::ReadExecute)
}

/// [`program_repeated`] と同じく繰り返す実行ファイルで、`calls` の初めの `once` 個は繰り返しの前に一度だけ行う
/// (繰り返す呼び出しが使うものを用意する。結果の表の番号は `calls` の並びのまま)。
///
/// # 契約
/// - 後: 初めの `once` 個の呼び出しを一度行い、残りを `times` 回繰り返して、最後の EAX で ExitProcess を呼ぶ実行ファイル
#[must_use]
pub fn program_prepared(once: usize, calls: &[Call], data: &[u8], times: core::num::NonZeroU32) -> Vec<u8> {
    build(&[], calls, data, Some(times), once, CodeSection::ReadExecute)
}

/// 機械語 `code` に続けて `calls` を (`times` があればその回数だけ繰り返して) 行う実行ファイル。繰り返すなら、
/// 初めの `once` 個の呼び出しは繰り返しの前に一度だけ行う。
fn build(code: &[u8], calls: &[Call], data: &[u8], times: Option<core::num::NonZeroU32>, once: usize, section: CodeSection) -> Vec<u8> {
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
    data_section.resize(usize::try_from(names_rva.saturating_sub(data_rva)).unwrap_or(usize::MAX), 0);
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
///
/// # 契約
/// - 後: 繰り返すなら `mov edi, times` を足し、足した後の長さ (繰り返しの頭) を返す
/// - 変える: code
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
    file.resize(usize::try_from(raw).unwrap_or(usize::MAX), 0);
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
            let pick = |len: usize| usize::try_from(value).unwrap_or(0).checked_rem(len).unwrap_or(0);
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
