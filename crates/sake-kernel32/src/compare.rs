//! kernel32 の CompareStringA・CompareStringW・lstrcmpA・lstrcmpiA・lstrcmpW・lstrcmpiW・LCMapStringA (LCMAP_SORTKEY)。
//!
//! Windows 実機 (guest/krkrboot.golden・guest/trialmisc.golden・guest/sortkey.golden) で測った規則: LOCALE_USER_DEFAULT で、
//! 比べ方が NORM_IGNORECASE と SORT_STRINGSORT (guest/stringsort.ja-golden) の組なら、二つの列を並べ方のキー (sortkey.rs) の順に比べる (同じバイトの列は CSTR_EQUAL)。
//! プロセスで最初の比べる呼び出し (CompareStringA・lstrcmpA・lstrcmpiA) は最後のエラーを 0 (ERROR_SUCCESS) にし、それより後の
//! 呼び出しは変えない。lstrcmpiA は NORM_IGNORECASE の順で -1・0・1 を返し、NULL の列は空の列より前 (両方 NULL は 0) で
//! 最後のエラーを ERROR_INVALID_PARAMETER にする。W 版は同じ文字の A 版と同じ答え (guest/cmpw.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{DataLength, Flags, LocaleNumber};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::collation::collation;
use sake::win::step;
use sake_kernel32_core::compare::{asks_for_key, compare_string_a, compare_string_w, lstrcmp_a, lstrcmp_w, lstrcmpi_a, lstrcmpi_w, sort_key_of};

pub use sake_kernel32_core::compare::{Unordered, cstr, linguistic_order};

use sake::win::kernel32::typing::{Mapping, map_bytes, typing};

/// 文字列を比べる関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CompareStringA", narrow pure(collation) compare_string_a),
    api!(Kernel32, "CompareStringW", pure(collation) compare_string_w),
    api!(Kernel32, "LCMapStringA", portable lc_map_string_a),
    api!(Kernel32, "lstrcmpA", narrow pure(collation) lstrcmp_a),
    api!(Kernel32, "lstrcmpiA", pure(collation) lstrcmpi_a),
    api!(Kernel32, "lstrcmpW", pure(collation) lstrcmp_w),
    api!(Kernel32, "lstrcmpiW", pure(collation) lstrcmpi_w),
];

/// 比べる関数を他の DLL (shlwapi・oleaut32) が借りる前に呼ぶ: プロセスで最初の比べる呼び出しなら最後のエラーを 0 にして真。
///
/// # Errors
/// 最後のエラーを書けない。
pub fn first_compare(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<bool, End> {
    let first = sake_kernel32_core::compare::first_compare(&mut ctx.dll_mut().sorting);
    if first {
        ctx.set_last_error(sake::win::error::WinError::SUCCESS)?;
    }
    Ok(first)
}

fn lc_map_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, args @ (locale, flags, source, source_len, target, target_len): (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    if asks_for_key(flags.0) {
        let answer = sort_key_of(collation(ctx), args);
        return step::concluded(ctx, "LCMapStringA", answer);
    }
    let answer = map_bytes(typing(ctx), Mapping { locale: locale.0, flags: flags.0, text: source.get(), len: source_len.0, dest: target.get(), room: target_len.0 });
    step::concluded(ctx, "LCMapStringA", answer)
}
