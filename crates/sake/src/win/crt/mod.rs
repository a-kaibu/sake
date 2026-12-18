//! sake の C のランタイム (guest/crt/) だけが呼ぶ関数 (モジュール `sake`)。
//!
//! C のランタイムは普通の DLL としてゲストの中で動くので、扱わない使い方に出会っても自分では
//! [`End::Unsupported`] で止められない。そのときは `CrtUnsupported(関数, 使い方)` を呼び、ここが
//! [`CASES`] の同じ組の文字で止める (ゲストへ推測した値を返さない)。C の側が渡す組は、どれも
//! [`CASES`] にあることを lint crt-ledger が確かめる。

use crate::win::abi::{self, Guest};
use super::api::{Api, api, unsupported};
use crate::win::ctx::Ctx;

use super::{Reply, state};
use crate::end::End;
use crate::guest::Va;

#[cfg(kani)]
mod proofs;

/// C のランタイムだけが呼ぶ関数。
pub static APIS: [Api; 1] = [
    api!("sake", "CrtUnsupported", crt_unsupported),
];

/// C のランタイムの扱わない使い方の一つ。
struct Case {
    api: &'static str,
    case: &'static str,
}

/// C のランタイムの扱わない使い方。
static CASES: [Case; 32] = [
    Case {
        api: "__getmainargs",
        case: "ワイルドカードを含む引数の展開 (dowildcard)",
    },
    Case {
        api: "_amsg_exit",
        case: "コンソールでないアプリケーションの実行時のエラーの窓",
    },
    Case {
        api: "_amsg_exit",
        case: "測っていない実行時のエラーの番号",
    },
    Case {
        api: "_fdopen",
        case: "開き方の S・R・T・D (CreateFile の印)",
    },
    Case {
        api: "_lock",
        case: "範囲の外の錠の番号",
    },
    Case {
        api: "_read",
        case: "通常のファイル以外の番号",
    },
    Case {
        api: "_read",
        case: "NULL のバッファか INT_MAX を超える長さ",
    },
    Case {
        api: "_setmbcp",
        case: "_MB_CP_OEM・_MB_CP_LOCALE",
    },
    Case {
        api: "_unlock",
        case: "範囲の外の錠の番号",
    },
    Case {
        api: "fclose",
        case: "コンソールのアプリケーションの標準の番号の差し替え",
    },
    Case {
        api: "fflush",
        case: "書き出しを OS に確かめる流れ (開き方の c)",
    },
    Case {
        api: "fopen",
        case: "^Z で終わるファイルを読み書きの文字の形で開くこと",
    },
    Case {
        api: "fopen",
        case: "コンソールのアプリケーションの標準の番号の差し替え",
    },
    Case {
        api: "fopen",
        case: "開き方の S・R・T・D (CreateFile の印)",
    },
    Case {
        api: "fprintf",
        case: "512 を超える浮動小数点数の精度",
    },
    Case {
        api: "fprintf",
        case: "広い文字の変換 (C・S・lc・ls・w)",
    },
    Case {
        api: "freopen",
        case: "^Z で終わるファイルを読み書きの文字の形で開くこと",
    },
    Case {
        api: "freopen",
        case: "コンソールのアプリケーションの標準の番号の差し替え",
    },
    Case {
        api: "freopen",
        case: "開き方の S・R・T・D (CreateFile の印)",
    },
    Case {
        api: "localtime",
        case: "1970 年の 3 日目まで と 2038 年の最後の 3 日の時刻",
    },
    Case {
        api: "localtime",
        case: "夏時間の規則のある時間帯",
    },
    Case {
        api: "localtime",
        case: "環境変数 TZ の時間帯",
    },
    Case {
        api: "longjmp",
        case: "SEH の枠をまたぐ longjmp",
    },
    Case {
        api: "longjmp",
        case: "後始末の関数を持つ jmp_buf (C++ の巻き戻し)",
    },
    Case {
        api: "setlocale",
        case: "C のロケール以外",
    },
    Case {
        api: "tan",
        case: "絶対値が 2^63 以上の引数",
    },
    Case {
        api: "time",
        case: "1970 年より前の時刻",
    },
    Case {
        api: "time",
        case: "2038 年 1 月 19 日より後の時刻",
    },
    Case {
        api: "vfprintf",
        case: "512 を超える浮動小数点数の精度",
    },
    Case {
        api: "vfprintf",
        case: "広い文字の変換 (C・S・lc・ls・w)",
    },
    Case {
        api: "vsprintf",
        case: "512 を超える浮動小数点数の精度",
    },
    Case {
        api: "vsprintf",
        case: "広い文字の変換 (C・S・lc・ls・w)",
    },
];

/// 組の文字の長さの上限。
const LIMIT: usize = 256;

/// C のランタイムが渡した関数と使い方の組を読み、[`CASES`] の同じ組の文字で止める。
///
/// # 契約
/// - 前: `api` と `case` は、ゲストのメモリの中の、終わりのある文字列の番地 @caller
/// - 拒む: 組が [`CASES`] にあれば、その組の `Unsupported`。読めないか知らない組なら `state` の失敗。成功は返さない
/// - 後: 成功しない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を読むために `Env::mem` で書き換えられる形で借りる。読むだけで、ゲストの状態は変えない
fn crt_unsupported(ctx: &mut Ctx<'_, '_, Crt>, (api, case): (u32, u32)) -> Result<Reply, End> {
    let mut read = |addr: u32| -> Result<Vec<u8>, End> {
        abi::read_c_string(ctx.process(), ctx.env(), Va::new(addr), LIMIT).or_fault()?
            .ok()
            .flatten()
            .ok_or(state("C のランタイムの扱わない使い方を読めない"))
    };
    let (api, case) = (read(api)?, read(case)?);
    Err(unsupported_pair(&api, &case))
}

/// 読み取ったバイト列に、記録された組があるかを調べる。
///
/// # 契約
/// - 前: なし
/// - 後: 記録された完全一致の組だけを `Unsupported` にし、無い組は状態の誤り
fn unsupported_pair(api: &[u8], case: &[u8]) -> End {
    let found = CASES.iter().find(|known| known.api.as_bytes() == api && known.case.as_bytes() == case);
    match found {
        Some(known) => unsupported(known.api, known.case),
        None => state("C のランタイムの知らない扱わない使い方"),
    }
}

/// sake の C のランタイムの口の状態 (プロセスの [`crate::win::Windows`] の一部)。この口は自分の状態を持たず、
/// 触れるのはプロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Crt;

impl crate::win::ctx::Dll for Crt {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.crt, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.crt
    }
}
