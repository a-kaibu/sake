//! 合成するゲストの部品: 名前・引数・DLL・呼び出し。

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
