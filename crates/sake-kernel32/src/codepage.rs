//! コードページの変換 (kernel32 の `MultiByteToWideChar`・`WideCharToMultiByte`・`IsDBCSLeadByteEx`・
//! `GetCPInfo`)。
//!
//! 変換するのはコードページ 932・1252・65001 で、表と関数の約束は Windows 実機の出力 (guest/cp932.golden・
//! guest/western.golden・guest/utf8conv.golden) から決めた。他のコードページは、実機で有無と `CPINFO` を測ったものだけを `GetCPInfo` が答え、
//! 無いと測ったものは ERROR_INVALID_PARAMETER にする。CP_ACP と CP_THREAD_ACP は実行の設定の既定の
//! ANSI コードページ ([`sake_kernel32_core::codepage::CodePage`]、`GetACP` の値) を指す。CP_OEMCP と CP_MACCP は扱わない。
//!
//! 引数の誤りの順 (実機): コードページ・NULL の列・長さ 0・負の出力の長さ・NULL の出力先は
//! どれも ERROR_INVALID_PARAMETER で、フラグの誤り (ERROR_INVALID_FLAGS) より先に調べる。
//! 変換は一文字ずつ進み、出力先へ書きながら、変換できない列 (MB_ERR_INVALID_CHARS) や入れ物の
//! 不足に出会ったところで止まる (それまでに書いた文字は残る)。
//!
//! 処理は [`sake_kernel32_core::codepage::calls`] にある。

pub mod valid;

pub use sake::win::kernel32::conversions::{Length, length, read_bytes, read_units};

use sake::win::api::{Api, api};
use sake::win::kernel32::codepage::cp932::Invalid;
use sake::win::kernel32::codepage::cp932;
use sake::win::kernel32::conversions::conversions;
use sake_kernel32_core::codepage::calls::{get_acp, get_cp_info, is_dbcs_lead_byte, is_dbcs_lead_byte_ex, multi_byte_to_wide_char, wide_char_to_multi_byte};

/// コードページの関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetACP", pure(conversions) get_acp),
    api!(Kernel32, "IsDBCSLeadByte", narrow pure(conversions) is_dbcs_lead_byte),
    api!(Kernel32, "MultiByteToWideChar", pure(conversions) multi_byte_to_wide_char),
    api!(Kernel32, "WideCharToMultiByte", pure(conversions) wide_char_to_multi_byte),
    api!(Kernel32, "IsDBCSLeadByteEx", narrow pure(conversions) is_dbcs_lead_byte_ex),
    api!(Kernel32, "GetCPInfo", pure(conversions) get_cp_info),
];

/// SHIFTJIS_CHARSET のフォントで描くか測るバイト列を UTF-16 にする (文字が無い列は MultiByteToWideChar の置き換えの文字)。
///
/// # 契約
/// - 拒む: なし (置き換える変換は全ての列に文字を返す)。変換が失敗したと答えれば `None`
/// - 後: 932 の旗の無い MultiByteToWideChar と同じ文字 (文字の無い組は U+30FB) @test(sake::guests strikes::the_default_host_matches_windows)
#[must_use]
pub fn drawn_japanese(bytes: &[u8]) -> Option<Vec<u16>> {
    cp932::decode(bytes, Invalid::Replace).ok()
}
