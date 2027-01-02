//! `PlaySound` の処理: 何を順に確かめ、どの音を鳴らすか (guest/playsound.golden)。読むこと・登録を引くこと・鳴らすことは頼む。

use kome::ObjectId;
use sake_host::HostPath;
use sake_save::Save;
use sake_winapi::args::{Flags as Bits, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::flags::{Flags, Source, alias_of};
use crate::wave::clip::Clip;

#[cfg(test)]
mod tests;

/// 処理が外へ頼むこと。
#[derive(Clone, Debug)]
pub enum Wanting {
    /// 鳴っている音を今まで進め、鳴っているかを答える。
    Busy,
    /// 番地の名前の文字列を読む。
    Name {
        /// 番地。
        at: Va,
        /// UTF-16 か。
        wide: bool,
    },
    /// 番地の WAVE を読む。
    Memory(Va),
    /// モジュールの、名前の "WAVE" の資源を読む。
    Resource {
        /// モジュール (0 は実行ファイル)。
        module: u32,
        /// 名前か番号。
        name: Va,
        /// UTF-16 か。
        wide: bool,
    },
    /// 登録の別名の音のファイルの名前を引く (`application` なら実行ファイルの登録を先に)。
    Scheme {
        /// 別名。
        alias: String,
        /// 実行ファイルの登録を先に引く。
        application: bool,
    },
    /// ファイルの名前を、今のディレクトリから解く。
    Resolve(String),
    /// ファイル全体を読む。
    Read(ReadWhole),
    /// 鳴っている音を止める。
    Stop,
    /// 鳴っている音を止めて `clip` を鳴らす。`wait` なら鳴り終わるか止まるときに立つ資源を答える。
    Play {
        /// 音。
        clip: Clip,
        /// 繰り返すか。
        looping: bool,
        /// 呼んだ側が待つか。
        wait: bool,
    },
    /// 資源が立つのを待つ。
    Wait(ObjectId),
}

/// 頼みの答え。
#[derive(Clone, Debug)]
pub enum Told {
    /// 鳴っているか。
    Busy(bool),
    /// 名前の文字列。
    Name(String),
    /// 解いた道筋。
    Path(HostPath),
    /// 読んだ中身。
    Bytes(Result<Vec<u8>, Unread>),
    /// 別名の音のファイルの名前 (登録が無ければ `None`、空なら音なし)。
    Scheme(Option<String>),
    /// 鳴らし始めた。待つなら、その資源。
    Played(Option<ObjectId>),
    /// 止めた、か待ちが解けた。
    Done,
}

impl Ask for Wanting {
    type Reply = Told;
}

/// 持ち越す呼び出し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Call {
    /// 指定。
    flags: Flags,
    /// 名前 (番地か番号)。
    name: Va,
    /// 資源のモジュール。
    module: u32,
}

/// 鳴らす音を探している段。
#[derive(Clone, Debug, Save)]
pub enum Search {
    /// 呼ばれた名前の音。
    Named,
    /// 既定の音。`missing` は名前の音が無かったか。
    Default,
}

/// 続き。
#[derive(Clone, Debug, Save)]
pub enum Waiting {
    /// 鳴っているかを聞いた後。
    Busy(Call),
    /// 名前を読んだ後。
    Name(Call),
    /// 別名を引いた後。`name` は呼ばれた名前。
    Scheme(Call, Search, String),
    /// 道筋を解いた後。
    Resolved(Call, Search, String),
    /// ファイルを読んだ後。
    Read(Call, Search, String),
    /// メモリか資源を読んだ後。
    Held(Call),
    /// 止めた後。
    Stopped,
    /// 鳴らし始めた後。
    Played(Call),
    /// 鳴り終わりを待った後。
    Finished,
}

/// 成功の答え。待つ呼び出しは最後のエラーを 0 にする。
fn done(flags: Flags) -> Step<Wanting, Waiting> {
    Step::Done(if flags.nonblocking() { Answer::new(1) } else { Answer::fail(WinError::SUCCESS, 1) })
}

/// 最後のエラーを変えない失敗。
fn silently() -> Step<Wanting, Waiting> {
    Step::Done(Answer::new(0))
}

/// 名前の音が無いときの答え: 待たない呼び出しは成功を答える (探すのは鳴らす側)。最後のエラーは `error`。
fn missing(flags: Flags, error: WinError) -> Step<Wanting, Waiting> {
    Step::Done(Answer::fail(error, u32::from(flags.nonblocking())))
}

/// 鳴らすかを決めた後、指し方ごとに読む。
fn locate<const WIDE: bool>(call: Call) -> Step<Wanting, Waiting> {
    let Call { flags, name, module } = call;
    match flags.source() {
        Source::Resource => Step::Ask(Wanting::Resource { module, name, wide: WIDE }, Waiting::Held(call)),
        Source::Memory => Step::Ask(Wanting::Memory(name), Waiting::Held(call)),
        Source::AliasId => match u32::try_from(name.get()).ok().and_then(alias_of) {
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
    let last = name.rsplit(['\\', '/']).next().unwrap_or(name);
    (!last.contains('.')).then(|| format!("{name}.wav"))
}

/// 読めた音を鳴らすか、読めなければ次を探す。
fn played(call: Call, clip: Clip) -> Step<Wanting, Waiting> {
    let wait = !call.flags.nonblocking();
    Step::Ask(Wanting::Play { clip, looping: call.flags.looping(), wait }, Waiting::Played(call))
}

/// 名前の音が読めなかった後: 既定の音を探すか、失敗を答える。
fn fallback(call: Call, error: WinError) -> Step<Wanting, Waiting> {
    if call.flags.no_default() {
        return match error {
            // WAVE でないファイルは最後のエラーを 0 にする。
            WinError::SUCCESS => Step::Done(Answer::fail(error, 0)),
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

/// 始め。
fn begin(name: Va, module: u32, bits: u32) -> Step<Wanting, Waiting> {
    let Some(flags) = Flags::read(bits) else { return silently() };
    let call = Call { flags, name, module };
    Step::Ask(Wanting::Busy, Waiting::Busy(call))
}

/// 続き。
fn proceed<const WIDE: bool>(next: Waiting, told: Told) -> Result<Step<Wanting, Waiting>, Halt> {
    Ok(match (next, told) {
        (Waiting::Busy(call), Told::Busy(busy)) => {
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
        (Waiting::Scheme(call, search, alias), Told::Scheme(found)) => match (search, found) {
            (search, Some(path)) if !path.is_empty() => file(call, search, path),
            (Search::Default, _) => missing(call.flags, WinError::FILE_NOT_FOUND),
            (Search::Named, Some(_)) if call.flags.no_default() => Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)),
            (Search::Named, Some(_)) => fallback(call, WinError::FILE_NOT_FOUND),
            (Search::Named, None) => file(call, Search::Named, alias),
        },
        (Waiting::Resolved(call, search, name), Told::Path(path)) => {
            Step::Ask(Wanting::Read(ReadWhole { path, writers: Writers::Allowed }), Waiting::Read(call, search, name))
        }
        (Waiting::Read(call, search, name), Told::Bytes(bytes)) => read(call, search, &name, bytes),
        (Waiting::Held(call), Told::Bytes(bytes)) => match bytes.as_deref().ok().map(Clip::parse) {
            Some(Some(clip)) => played(call, clip),
            None if call.flags.source() == Source::Resource => Step::Done(Answer::fail(WinError::RESOURCE_NAME_NOT_FOUND, 0)),
            None | Some(None) => silently(),
        },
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

/// `PlaySoundA` (`WIDE` なら `PlaySoundW`) の `(名前, モジュール, 指定)`。
///
/// # 契約
/// - 後: Windows 実機の記録の順に、知らない指定は何もせず FALSE、SND_NOSTOP は鳴っていれば FALSE、NULL の名前は止め、空の名前は何もせず、音を読めたら鳴らし、読めなければ既定の音か失敗 @test(a_missing_sound_falls_back) @test(sake::guests playsound::the_default_host_matches_windows)
pub struct PlaySound<const WIDE: bool>;

impl<const WIDE: bool> Operation for PlaySound<WIDE> {
    type Args = PlayArgs;
    type State<'a> = ();
    type Ask = Wanting;
    type Next = Waiting;

    fn start((): (), (name, module, bits): PlayArgs) -> Result<Step<Wanting, Waiting>, Halt> {
        Ok(begin(name, module.0, bits.0))
    }

    fn resume((): (), next: Waiting, told: Told) -> Result<Step<Wanting, Waiting>, Halt> {
        proceed::<WIDE>(next, told)
    }
}

/// `sndPlaySoundA` (`WIDE` なら `sndPlaySoundW`) の `(名前, 指定)`: モジュールの無い `PlaySound`。
///
/// # 契約
/// - 後: [`PlaySound`] と同じ @test(sake::guests playsound::the_default_host_matches_windows)
pub struct SndPlaySound<const WIDE: bool>;

impl<const WIDE: bool> Operation for SndPlaySound<WIDE> {
    type Args = SoundArgs;
    type State<'a> = ();
    type Ask = Wanting;
    type Next = Waiting;

    fn start((): (), (name, bits): SoundArgs) -> Result<Step<Wanting, Waiting>, Halt> {
        Ok(begin(name, 0, bits.0))
    }

    fn resume((): (), next: Waiting, told: Told) -> Result<Step<Wanting, Waiting>, Halt> {
        proceed::<WIDE>(next, told)
    }
}
