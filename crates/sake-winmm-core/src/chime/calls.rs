//! `PlaySound` の処理: 何を順に確かめ、どの音を鳴らすか (guest/playsound.golden)。読むこと・登録を引くこと・鳴らすことは頼む。

use core::marker::PhantomData;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags as Bits, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::flags::{Flags, Source, alias_of};
use crate::wave::clip::Clip;

mod asks;
#[cfg(test)]
mod tests;

pub use asks::{Call, Search, Told, Waiting, Wanting};

/// 成功の答え。待つ呼び出しは最後のエラーを 0 にする。
const fn done(flags: Flags) -> Step<Wanting, Waiting> {
    Step::Done(if flags.nonblocking() { Answer::new(1) } else { Answer::fail(WinError::SUCCESS, 1) })
}

/// 最後のエラーを変えない失敗。
const fn silently() -> Step<Wanting, Waiting> {
    Step::Done(Answer::new(0))
}

/// 名前の音が無いときの答え: 待たない呼び出しは成功を答える (探すのは鳴らす側)。最後のエラーは `error`。
fn missing(flags: Flags, error: WinError) -> Step<Wanting, Waiting> {
    Step::Done(Answer::fail(error, u32::from(flags.nonblocking())))
}

/// 鳴らすかを決めた後、指し方ごとに読む。
fn locate<const WIDE: bool>(call: Call) -> Step<Wanting, Waiting> {
    let Call { flags, name, module, .. } = call;
    match flags.source() {
        Source::Resource => Step::Ask(Wanting::Resource { module, name, wide: WIDE }, Waiting::Held(call)),
        Source::Memory => Step::Ask(Wanting::Memory(name), Waiting::Held(call)),
        Source::AliasId => match alias_of(name.get()) {
            Some(alias) => scheme(call, alias.to_owned()),
            None => Step::Done(Answer::fail(WinError::RESOURCE_NAME_NOT_FOUND, 0)),
        },
        Source::File | Source::Alias => Step::Ask(Wanting::Name { at: name, wide: WIDE }, Waiting::Name(call)),
    }
}

/// 別名 `alias` の登録を引く。
fn scheme(call: Call, alias: String) -> Step<Wanting, Waiting> {
    let ask = Wanting::Scheme { alias: alias.clone(), application: call.flags.application() };
    Step::Ask(ask, Waiting::Scheme(call, Search::Named, alias))
}

/// ファイル `name` の音を探す。
fn file(call: Call, search: Search, name: String) -> Step<Wanting, Waiting> {
    Step::Ask(Wanting::Resolve(name.clone()), Waiting::Resolved(call, search, name))
}

/// 拡張子の無い名前なら、".wav" を付けた名前。
///
/// # 契約
/// - 後: 最後の区切りより後に "." が無ければ付け足した名前 @test(a_name_without_extension_gets_wav)
fn extended(name: &str) -> Option<String> {
    let last = name.rsplit_once(['\\', '/']).map(|(_, last)| last).absent(Absent::Omitted, name);
    (!last.contains('.')).then(|| format!("{name}.wav"))
}

/// 読めた音を鳴らすか、読めなければ次を探す。
const fn played(call: Call, clip: Clip) -> Step<Wanting, Waiting> {
    let wait = !call.flags.nonblocking();
    Step::Ask(Wanting::Play { clip, looping: call.flags.looping(), wait }, Waiting::Played(call))
}

/// 名前の音が読めなかった後: 既定の音を探すか、失敗を答える。
fn fallback(call: Call, error: WinError) -> Step<Wanting, Waiting> {
    if call.flags.no_default() {
        return match error {
            // WAVE でないファイルは最後のエラーを 0 にする。
            WinError::SUCCESS => Step::Done(Answer::fail(error, 0)),
            // 鳴っている間に、待つ呼び出しがファイルを見つけないときの最後のエラーは 3。
            WinError::FILE_NOT_FOUND if call.sounding && !call.flags.nonblocking() => missing(call.flags, WinError::PATH_NOT_FOUND),
            _ => missing(call.flags, error),
        };
    }
    let ask = Wanting::Scheme { alias: String::from(".Default"), application: call.flags.application() };
    Step::Ask(ask, Waiting::Scheme(call, Search::Default, String::new()))
}

/// ファイル `name` を読んだ後。
fn read(call: Call, search: Search, name: &str, read: Result<Vec<u8>, Unread>) -> Step<Wanting, Waiting> {
    let bytes = match read {
        Ok(bytes) => Some(bytes),
        Err(_) => match extended(name) {
            Some(longer) => return file(call, search, longer),
            None => None,
        },
    };
    let error = match bytes {
        None => WinError::FILE_NOT_FOUND,
        Some(bytes) => match Clip::parse(&bytes) {
            Some(clip) => return played(call, clip),
            None => WinError::SUCCESS,
        },
    };
    match search {
        Search::Default => missing(call.flags, WinError::FILE_NOT_FOUND),
        Search::Named => fallback(call, error),
    }
}

/// 別名の登録 `found` を引いた後。空の値は音なし。
fn registered(call: Call, search: Search, alias: String, found: Option<String>) -> Step<Wanting, Waiting> {
    let silent = found.is_some();
    if let Some(path) = found.filter(|path| !path.is_empty()) {
        return file(call, search, path);
    }
    match search {
        Search::Default => missing(call.flags, WinError::FILE_NOT_FOUND),
        Search::Named => {
            if !silent {
                file(call, Search::Named, alias)
            } else if call.flags.no_default() {
                Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0))
            } else {
                fallback(call, WinError::FILE_NOT_FOUND)
            }
        }
    }
}

/// メモリか資源を読んだ後。
fn held(call: Call, bytes: Result<Vec<u8>, Unread>) -> Step<Wanting, Waiting> {
    let Ok(bytes) = bytes else {
        return if call.flags.source() == Source::Resource { Step::Done(Answer::fail(WinError::RESOURCE_NAME_NOT_FOUND, 0)) } else { silently() };
    };
    match Clip::parse(&bytes) {
        Some(clip) => played(call, clip),
        None => silently(),
    }
}

/// 始め。
const fn begin(name: Va, module: u32, bits: u32) -> Step<Wanting, Waiting> {
    let Some(flags) = Flags::read(bits) else { return silently() };
    let call = Call { flags, name, module, sounding: false };
    Step::Ask(Wanting::Busy, Waiting::Busy(call))
}

/// 続き。
fn proceed<const WIDE: bool>(next: Waiting, told: Told) -> Result<Step<Wanting, Waiting>, Halt> {
    Ok(match (next, told) {
        (Waiting::Busy(mut call), Told::Busy(busy)) => {
            call.sounding = busy;
            if busy && call.flags.no_stop() {
                silently()
            } else if call.name.get() == 0 {
                Step::Ask(Wanting::Stop, Waiting::Stopped)
            } else {
                locate::<WIDE>(call)
            }
        }
        (Waiting::Name(call), Told::Name(name)) => {
            if name.is_empty() {
                Step::Done(Answer::new(1))
            } else if call.flags.source() == Source::File {
                file(call, Search::Named, name)
            } else {
                scheme(call, name)
            }
        }
        (Waiting::Scheme(call, search, alias), Told::Scheme(found)) => registered(call, search, alias, found),
        (Waiting::Resolved(call, search, name), Told::Path(path)) => {
            Step::Ask(Wanting::Read(ReadWhole { path, writers: Writers::Allowed }), Waiting::Read(call, search, name))
        }
        (Waiting::Read(call, search, name), Told::Bytes(bytes)) => read(call, search, &name, bytes),
        (Waiting::Held(call), Told::Bytes(bytes)) => held(call, bytes),
        (Waiting::Played(call), Told::Played(ended)) => match ended {
            Some(ended) => Step::Ask(Wanting::Wait(ended), Waiting::Finished),
            None => done(call.flags),
        },
        (Waiting::Stopped, Told::Done) => Step::Done(Answer::new(1)),
        (Waiting::Finished, Told::Done) => Step::Done(Answer::fail(WinError::SUCCESS, 1)),
        _ => return Err(Halt::Broken(sake_core::end::Broken::State("PlaySound の頼みと答えが違う"))),
    })
}

/// `PlaySound` の引数の組。
pub type PlayArgs = (Va, Hinstance, Bits);

/// `sndPlaySound` の引数の組。
pub type SoundArgs = (Va, Bits);

/// 呼び出しの名前・モジュール・指定を持つ引数の組。
pub trait Spoken: PortableArgs {
    /// 名前 (番地か番号)、資源のモジュール、指定。
    fn parts(self) -> (Va, u32, u32);
}

impl Spoken for PlayArgs {
    fn parts(self) -> (Va, u32, u32) {
        (self.0, self.1.0, self.2.0)
    }
}

impl Spoken for SoundArgs {
    /// `sndPlaySound` はモジュールの無い `PlaySound`。
    fn parts(self) -> (Va, u32, u32) {
        (self.0, 0, self.1.0)
    }
}

/// `PlaySoundA`・`sndPlaySoundA` (`WIDE` なら W 版)。
///
/// # 契約
/// - 後: Windows 実機の記録の順に、知らない指定は何もせず FALSE、SND_NOSTOP は鳴っていれば FALSE、NULL の名前は止め、空の名前は何もせず、音を読めたら鳴らし、読めなければ既定の音か失敗 @test(a_missing_sound_falls_back) @test(sake::guests playsound::the_default_host_matches_windows)
pub struct PlaySound<const WIDE: bool, A>(PhantomData<A>);

impl<const WIDE: bool, A: Spoken> Operation for PlaySound<WIDE, A> {
    type Args = A;
    type State<'a> = ();
    type Ask = Wanting;
    type Next = Waiting;

    fn start((): (), args: A) -> Result<Step<Wanting, Waiting>, Halt> {
        let (name, module, bits) = args.parts();
        Ok(begin(name, module, bits))
    }

    fn resume((): (), next: Waiting, told: Told) -> Result<Step<Wanting, Waiting>, Halt> {
        proceed::<WIDE>(next, told)
    }
}
