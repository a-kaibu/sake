//! モジュールの名前の読み替え。

use std::borrow::Cow;

use sake_num::{Absent, OrAbsent as _};

/// 拡張子の無いモジュールの名前に足す拡張子。
const DLL_SUFFIX: &str = ".dll";

/// import に書かれたモジュールの名前を、探すときの名前 (小文字、拡張子が無ければ `.dll`) にする。
///
/// # 契約
/// - 後: 小文字にし、拡張子が無ければ `.dll` を足した名前。もうその形なら `module` を借りる (文字列を確保しない) @test(a_search_name_is_borrowed_when_already_in_shape)
#[must_use]
pub fn file_name(module: &str) -> Cow<'_, str> {
    let dotted = module.contains('.');
    if dotted && !module.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Cow::Borrowed(module);
    }
    let suffix = if dotted { "" } else { DLL_SUFFIX };
    let mut name = [module, suffix].concat();
    name.make_ascii_lowercase();
    name.into()
}

/// 名前を、比べるファイルの名前 (小文字) にする。
///
/// # 契約
/// - 後: 終わりが "." ならそれを外した小文字の名前 (拡張子を足さない)、そうでなければ [`file_name`] の名前 @test(sake::guests modules::the_default_host_matches_windows)
#[must_use]
pub fn compared(name: &str) -> Cow<'_, str> {
    match name.strip_suffix('.') {
        Some(bare) if bare.bytes().any(|byte| byte.is_ascii_uppercase()) => bare.to_ascii_lowercase().into(),
        Some(bare) => bare.into(),
        None => file_name(name),
    }
}

/// ".dll" を外した名前 (互換層の関数の表の DLL の名前)。
///
/// # 契約
/// - 後: 終わりの ".dll" を外した名前。無ければそのまま @test(sake::guests modules::the_default_host_matches_windows)
#[must_use]
pub fn module_stem(name: &str) -> &str {
    name.strip_suffix(".dll").absent(Absent::NotFound, name)
}

/// [`module_stem`] の逆: 表の DLL の名前 `stem` のファイルの名前。拡張子が .dll でない DLL ([`super::dynamic::NAMED_DLLS`] の
/// ksproxy.ax) の名前は拡張子を持ったまま、他 (kernel.appcore など) は ".dll" を外してある。
///
/// # 契約
/// - 後: .ax で終わる名前はそのまま、他は ".dll" を足した名前 @test(module_files_are_the_inverse_of_stems)
#[must_use]
pub fn module_file(stem: &str) -> String {
    match stem.rsplit_once('.') {
        Some((_, "ax")) => stem.to_owned(),
        _ => [stem, ".dll"].concat(),
    }
}

