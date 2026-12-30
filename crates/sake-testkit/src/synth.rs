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

use sake_num::Clamped;
mod parts;
pub use parts::{Name, Arg, Dll, Call};
mod build;
pub use build::{writer, Signature, from_bytes};
use build::build;

/// 置く位置 (再配置の情報を持たないので、この位置に置かれる)。
pub const BASE: u32 = 0x0040_0000;
/// データ領域の大きさの上限。
pub const DATA_MAX: usize = 0x1000;

const ALIGN: u32 = 0x1000;
const FILE_ALIGN: u32 = 0x200;
const CODE_RVA: u32 = 0x1000;

/// セクション一つ: 名前、位置、内容、大きさ、特性。
type Section<'a> = (&'a [u8; 8], u32, &'a [u8], u32, u32);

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
#[must_use]
pub fn program_prepared(once: usize, calls: &[Call], data: &[u8], times: core::num::NonZeroU32) -> Vec<u8> {
    build(&[], calls, data, Some(times), once, CodeSection::ReadExecute)
}

