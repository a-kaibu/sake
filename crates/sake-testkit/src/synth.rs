//! 関数の呼び出しの列から、32 ビットの Windows の実行ファイルを作る。
//!
//! 互換層の関数を任意の引数で呼ぶ試験 (性質試験と fuzz) に使う。作る実行ファイルは、
//! 呼び出しを順に行い (引数を逆順に積み、import のアドレスの表を通して呼ぶ)、最後の呼び出しの
//! 結果を終了コードとして `ExitProcess` を呼ぶ。引数には、即値のほか、書き込める
//! データ領域の中の位置を渡せる。
//!
//! | 位置 (RVA) | 中身 |
//! | --- | --- |
//! | 0x0000 | ヘッダ |
//! | 0x1000 | コード (読み出し・実行) |
//! | 0x2000 + コードの大きさ | import の表 (読み書き) |
//! | その後 | データ (読み書き) |

/// 置く位置 (再配置の情報を持たないので、この位置に置かれる)。
pub const BASE: u32 = 0x0040_0000;
/// データ領域の大きさの上限。
pub const DATA_MAX: usize = 0x1000;

const ALIGN: u32 = 0x1000;
const FILE_ALIGN: u32 = 0x200;
const CODE_RVA: u32 = 0x1000;

/// セクション一つ: 名前、位置、内容、大きさ、特性。
type Section<'a> = (&'a [u8; 8], u32, &'a [u8], u32, u32);

/// 引数一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    /// 即値。
    Value(u32),
    /// データ領域の先頭からの位置のアドレス。
    Data(u32),
}

/// 呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// kernel32 の関数の名前。
    pub function: &'static str,
    /// 引数 (stdcall で呼び出し先が捨てる数だけ渡す)。
    pub args: Vec<Arg>,
}

fn align(value: u32, to: u32) -> u32 {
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

/// `calls` を順に行い、`data` をデータ領域の初めの内容とする実行ファイル。
#[must_use]
pub fn program(calls: &[Call], data: &[u8]) -> Vec<u8> {
    let data = data.get(..DATA_MAX.min(data.len())).unwrap_or(&[]);
    let mut names: Vec<&str> = Vec::new();
    for name in calls.iter().map(|call| call.function).chain(["ExitProcess"]) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let slots = len32(names.len()).saturating_add(1).saturating_mul(4);

    // コードの大きさ: 引数ごとに push imm32 (5)、呼び出しごとに call [imm32] (6)、終わりの
    // push eax (1) と call [imm32] (6)。
    let code_len = calls.iter().fold(7u32, |len, call| len.saturating_add(len32(call.args.len()).saturating_mul(5)).saturating_add(6));
    let idata_rva = align(CODE_RVA.saturating_add(code_len), ALIGN);
    // import の表: 記述子 2 つ (終わりの 0 を含む)、名前の表、アドレスの表、名前。
    let lookup = idata_rva.saturating_add(40);
    let iat = lookup.saturating_add(slots);
    let mut hints = iat.saturating_add(slots);
    let mut idata = Vec::new();
    let mut thunks = Vec::new();
    for name in &names {
        thunks.push(hints);
        let entry = hints.saturating_sub(idata_rva);
        put(&mut idata, entry.saturating_add(2), name.as_bytes());
        hints = align(hints.saturating_add(3).saturating_add(len32(name.len())), 2);
    }
    let module = hints;
    put(&mut idata, module.saturating_sub(idata_rva), b"kernel32.dll\0");
    let idata_len = module.saturating_sub(idata_rva).saturating_add(13);
    let descriptor = [lookup, 0, 0, module, iat].map(u32::to_le_bytes).concat();
    put(&mut idata, 0, &descriptor);
    for (index, thunk) in thunks.iter().enumerate() {
        let offset = len32(index).saturating_mul(4);
        put(&mut idata, lookup.saturating_sub(idata_rva).saturating_add(offset), &thunk.to_le_bytes());
        put(&mut idata, iat.saturating_sub(idata_rva).saturating_add(offset), &thunk.to_le_bytes());
    }
    let data_rva = align(idata_rva.saturating_add(idata_len), ALIGN);
    let size = data_rva.saturating_add(len32(DATA_MAX));

    let slot = |name: &str| {
        let index = names.iter().position(|known| *known == name).unwrap_or(0);
        BASE.saturating_add(iat).saturating_add(len32(index).saturating_mul(4))
    };
    let mut code = Vec::new();
    for call in calls {
        for arg in call.args.iter().rev() {
            let value = match *arg {
                Arg::Value(value) => value,
                Arg::Data(offset) => BASE.saturating_add(data_rva).saturating_add(offset),
            };
            code.push(0x68);
            code.extend_from_slice(&value.to_le_bytes());
        }
        code.extend_from_slice(&[0xFF, 0x15]);
        code.extend_from_slice(&slot(call.function).to_le_bytes());
    }
    code.extend_from_slice(&[0x50, 0xFF, 0x15]);
    code.extend_from_slice(&slot("ExitProcess").to_le_bytes());

    // データ領域は内容の長さによらず DATA_MAX バイト。
    let sections: [Section<'_>; 3] = [
        (b".text\0\0\0", CODE_RVA, &code, len32(code.len()), 0x6000_0020),
        (b".idata\0\0", idata_rva, &idata, idata_len, 0xC000_0040),
        (b".data\0\0\0", data_rva, data, len32(DATA_MAX), 0xC000_0040),
    ];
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
/// 番号の 1 バイトと、引数ごとに種類の 1 バイトと値の 4 バイトからなる。種類の下位 2 ビットは
/// 即値・データの中の位置・小さな値 (0 から 15)・よく使う特別な値 (疑似ハンドル、`INFINITE`、
/// 無効なハンドル) を選ぶ。足りないバイトは 0 と読む。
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
            args.push(match kind & 3 {
                0 => Arg::Value(value),
                1 => Arg::Data(value.checked_rem(len32(DATA_MAX)).unwrap_or(0)),
                2 => Arg::Value(value % 16),
                _ => Arg::Value(SPECIAL.get(usize::try_from(value).unwrap_or(0).checked_rem(SPECIAL.len()).unwrap_or(0)).copied().unwrap_or(0)),
            });
        }
        calls.push(Call { function, args });
    }
    (calls, data)
}
