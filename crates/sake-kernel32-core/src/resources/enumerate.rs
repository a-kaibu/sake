//! 資源を列挙する関数 (kernel32 の `EnumResourceTypes`・`EnumResourceNames`・`EnumResourceLanguages` の A・W 版)。
//!
//! 全て Windows 実機 (guest/enumres.golden) で測った。順はディレクトリの順 ([`sake_pe::Resources::kinds`])。文字列の種類と
//! 名前は、ディレクトリの綴りの写しを呼び返しに渡す。名前と言語の列挙で呼び返しに渡す、調べる側の種類と名前は、A 版は
//! 引数を読み直した写し (番号はそのまま)、W 版は呼び出し元の番地そのもの。呼び返しが FALSE を返せば FALSE と
//! ERROR_RESOURCE_ENUM_USER_STOP。呼び尽くせば TRUE で、言語の列挙だけは最後のエラーを 0 にする。

use sake_winapi::encoding::Encoding;
use sake_core::end::Broken;
use sake_pe::{Key, Resources};
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calls::{Modules, read_key};
use super::refused;
use crate::cases::Kernel32Case;
use crate::codepage::{CP932_INFO, encode_into};

#[cfg(test)]
mod tests;

/// 呼び返す関数に渡す引数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Passed {
    /// 語の値。
    Value(u32),
    /// ゲストのメモリに置いて番地を渡すバイト。
    Bytes(Vec<u8>),
}

/// 呼び返す列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callbacks {
    /// 呼び返す関数。
    pub proc: Va,
    /// 呼び返しごとの引数 (モジュール・種類など・呼ぶ側の値)。
    pub calls: Vec<Vec<Passed>>,
    /// 呼び返しが 0 を返して打ち切るときに最後のエラーを消すか。
    pub clears: bool,
}

/// 列挙の関数の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listed {
    /// この列を呼び返す。
    Callbacks(Callbacks),
    /// 呼び返さずに答える。
    Answer(Answer),
}

/// 列挙の呼び出し。
#[derive(Clone, Copy, Debug)]
pub struct Enumeration {
    /// 名前の形 (A か W)。
    pub width: Encoding,
    /// 列挙するモジュール (NULL は実行ファイル)。
    pub module: Hinstance,
    /// 呼び返す関数。
    pub proc: Va,
    /// 呼び返しの最後に渡す呼ぶ側の値。
    pub param: u32,
}

impl Enumeration {
    /// 列挙するモジュールの資源。
    fn resources(&self, state: &dyn Modules) -> Result<Option<Resources>, Halt> {
        let module = if self.module.0 == 0 { state.image_base() } else { self.module.0 };
        match state.resources_of(module) {
            Some(resources) => Ok(resources.cloned()),
            None => Err(refused(Kernel32Case::NotImageHandle)),
        }
    }

    /// 呼び返しの列。
    fn each(&self, middle: Vec<Vec<Passed>>, clears: bool) -> Listed {
        let calls = middle
            .into_iter()
            .map(|middle| std::iter::once(Passed::Value(self.module.0)).chain(middle).chain(std::iter::once(Passed::Value(self.param))).collect())
            .collect();
        Listed::Callbacks(Callbacks { proc: self.proc, calls, clears })
    }

    /// 鍵 `key` を呼び返しに渡す引数にする。
    fn argument(&self, state: &dyn Modules, key: &Key) -> Result<Passed, Halt> {
        Ok(match key {
            Key::Id(id) => Passed::Value(u32::from(*id)),
            Key::Name(units) => Passed::Bytes(match self.width {
                Encoding::Ansi => {
                    let [default, _] = CP932_INFO.default_char;
                    let filled = encode_into(units, state.code_page(), false, default, None);
                    if filled.used {
                        return Err(refused(Kernel32Case::NonAsciiResourceName));
                    }
                    filled.bytes.into_iter().chain(std::iter::once(0)).collect()
                }
                Encoding::Wide => units.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect(),
            }),
        })
    }

    /// 名前の引数を読んで、鍵と呼び返しに渡す引数にする。
    fn asked(&self, state: &mut dyn Modules, given: Va) -> Result<Result<(Key, Passed), Answer>, Halt> {
        let key = match read_key(state, self.width, given)? {
            Ok(key) => key,
            Err(answer) => return Ok(Err(answer)),
        };
        let passed = match self.width {
            Encoding::Ansi => self.argument(state, &key)?,
            Encoding::Wide => Passed::Value(given.get()),
        };
        Ok(Ok((key, passed)))
    }

    /// 名前の引数を順に読み、イメージの資源と合わせる。読めないか、資源のディレクトリが無ければその答え。
    fn searched<const N: usize>(&self, state: &mut dyn Modules, given: [Va; N]) -> Result<Found<N>, Halt> {
        let resources = self.resources(state)?;
        let mut read = Vec::with_capacity(N);
        for given in given {
            match self.asked(state, given)? {
                Ok(asked) => read.push(asked),
                Err(answer) => return Ok(Err(Listed::Answer(answer))),
            }
        }
        let Some(resources) = resources else { return Ok(Err(answered(WinError::RESOURCE_DATA_NOT_FOUND))) };
        let read = <[_; N]>::try_from(read).map_err(|_| Halt::Broken(Broken::State("読んだ鍵の数")))?;
        Ok(Ok((resources, read)))
    }
}

/// 読んだ資源と `N` 個の鍵と引数、または呼び返さない答え。
type Found<const N: usize> = Result<(Resources, [(Key, Passed); N]), Listed>;

/// 呼び返さずに `error` で FALSE。
const fn answered(error: WinError) -> Listed {
    Listed::Answer(Answer::fail(error, 0))
}

/// 種類の列挙。
///
/// # 契約
/// - 拒む: [`Call::resources`] と [`argument`] の拒むもの
/// - 後: 種類ごとに呼び返す列 @test(sake::guests enumres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn types(state: &mut dyn Modules, call: Enumeration) -> Result<Listed, Halt> {
    let Some(resources) = call.resources(state)? else { return Ok(answered(WinError::RESOURCE_DATA_NOT_FOUND)) };
    let mut calls = Vec::new();
    for kind in resources.kinds() {
        calls.push(vec![call.argument(state, kind)?]);
    }
    Ok(call.each(calls, false))
}

/// 名前の列挙。
///
/// # 契約
/// - 拒む: [`searched`]・[`argument`] の拒むもの
/// - 後: 名前ごとに呼び返す列。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND で FALSE @test(sake::guests enumres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn names(state: &mut dyn Modules, call: Enumeration, kind: Va) -> Result<Listed, Halt> {
    let (resources, [(kind, passed)]) = match call.searched(state, [kind])? {
        Ok(found) => found,
        Err(listed) => return Ok(listed),
    };
    let mut calls = Vec::new();
    for name in resources.names(&kind) {
        calls.push(vec![passed.clone(), call.argument(state, name)?]);
    }
    if calls.is_empty() {
        return Ok(answered(WinError::RESOURCE_TYPE_NOT_FOUND));
    }
    Ok(call.each(calls, false))
}

/// 言語の列挙。
///
/// # 契約
/// - 拒む: [`searched`] の拒むもの
/// - 後: 言語ごとに呼び返す列。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND で FALSE @test(sake::guests enumres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn languages(state: &mut dyn Modules, call: Enumeration, (kind, name): (Va, Va)) -> Result<Listed, Halt> {
    let (resources, [(kind, passed_kind), (name, passed_name)]) = match call.searched(state, [kind, name])? {
        Ok(found) => found,
        Err(listed) => return Ok(listed),
    };
    if !resources.has_kind(&kind) {
        return Ok(answered(WinError::RESOURCE_TYPE_NOT_FOUND));
    }
    let calls: Vec<Vec<Passed>> = resources.languages(&kind, &name).iter().map(|data| vec![passed_kind.clone(), passed_name.clone(), Passed::Value(u32::from(data.language))]).collect();
    if calls.is_empty() {
        return Ok(answered(WinError::RESOURCE_NAME_NOT_FOUND));
    }
    Ok(call.each(calls, true))
}
