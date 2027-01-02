//! 音の終端の方法の、頼みの後の続きと、それを進める処理。

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::portable::{InterfaceAt, PropVariantAt, WordOut};
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Step};

use super::services::{self, answered, served};
use super::listeners::{listened, loudened, released};
use super::enumeration::{device, hand_out};
use super::formats::{S_FALSE, mixed};
use super::shared::current;
use super::prepare::{Plan, opened, paged};
use super::streaming::{Then, after};
use super::{Endpoints, S_OK, Wanting, give, put};
use crate::wasapi::audio::Listener;
use crate::wasapi::objects::Thing;

/// VT_LPWSTR。
const VT_LPWSTR: u32 = 31;

/// 頼みの後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Pending {
    /// 作った区画を `thing` にして出力先に書く。
    Hand {
        /// 物の種類。
        thing: Thing,
        /// 出力先。
        out: WordOut,
        /// IMMDevice::Activate (最後のエラーが ERROR_SXS_KEY_NOT_FOUND)。
        activated: bool,
    },
    /// 作った終端を持つ集まりを作る。
    Collect {
        /// 出力先。
        out: WordOut,
    },
    /// 作った名前の項目を終端に持たせる。
    Store {
        /// 終端の主なポインタ。
        main: u32,
        /// 使い方。
        access: u32,
        /// 出力先。
        out: WordOut,
    },
    /// 作った文字列の番地を出力先に書く。
    Id {
        /// 出力先。
        out: WordOut,
    },
    /// 作った文字列の番地を PROPVARIANT に書く。
    Value {
        /// 出力先。
        out: PropVariantAt,
        /// 読んだ後の最後のエラーを 0 にするか。
        clears: bool,
    },
    /// 区画の確保の後に流れを作る。
    Paged {
        /// クライアント。
        client: u32,
        /// 流れの作り方。
        plan: Plan,
    },
    /// 流れを開いた後。
    Opened {
        /// プロセスで初めの用意か。
        first: bool,
    },
    /// 知らせのスレッドを起こした後。
    Woken,
    /// 作ったサービスをクライアントに持たせる。
    Service {
        /// サービス。
        thing: Thing,
        /// 最後のエラーを 0 にするか。
        clears: bool,
        /// クライアント。
        client: u32,
        /// 出力先。
        out: WordOut,
    },
    /// 装置が取ったフレームを渡した後の残り。
    Caught {
        /// すること。
        then: Then,
    },
    /// 作った混ぜる形式の番地を出力先に書く。
    Mix {
        /// 出力先。
        out: WordOut,
    },
    /// 作った今の形式の番地を出力先に書き、周期のフレームの数を書く。
    Current {
        /// 形式の出力先。
        format: WordOut,
        /// フレームの数の出力先。
        frames: u32,
    },
    /// ホストへ音の大きさを伝えた後。
    Loudened {
        /// 答え。
        code: u32,
    },
    /// 知らせるスレッドを起こした後。
    Announced {
        /// 答え。
        code: u32,
    },
    /// 通知の相手の AddRef の後。
    Listened {
        /// 登録した音量の物。
        object: u32,
        /// 相手。
        listener: InterfaceAt,
        /// 最後のエラーを 0 にするか。
        clears: bool,
    },
    /// 知らせるスレッドを作った後。
    Notifying {
        /// 最後のエラーを 0 にするか。
        clears: bool,
    },
    /// 通知の相手の Release の後。
    Unlistened {
        /// 残りの Release する相手。
        left: Vec<InterfaceAt>,
    },
    /// 作った近い形式の番地を出力先に書く。
    Closest {
        /// 出力先。
        out: WordOut,
    },
}

/// 続き `next` を、区画か文字列の番地 `address` で進める。
///
/// # 契約
/// - 後: 出力先に書くか、次の区画を頼む @test(prop_things_are_handed_out)
///
/// # Errors
///
/// 書けない出力先と表に無い物。
pub fn resumed(mut state: Endpoints<'_>, next: Pending, address: u32) -> Result<Step<Wanting, Pending>, Halt> {
    match next {
        Pending::Hand { thing, out, activated } => {
            state.audio.things.insert(address, thing);
            give(&mut state.guest, out, address)?;
            Ok(Step::Done(if activated { Answer::fail(WinError::SXS_KEY_NOT_FOUND, S_OK) } else { Answer::new(S_OK) }))
        }
        Pending::Collect { out } => {
            state.audio.things.insert(address, Thing::Device([None; 3]));
            Ok(hand_out(Thing::Collection(Some(address)), out))
        }
        Pending::Store { main, access, out } => {
            state.audio.things.insert(address, Thing::Store);
            let (_, mut held) = device(&state, main)?;
            if let Some(kept) = usize::try_from(access).ok().and_then(|access| held.get_mut(access)) {
                *kept = Some(address);
            }
            state.audio.things.put(main, Thing::Device(held))?;
            state.audio.things.add(address)?;
            give(&mut state.guest, out, address)?;
            Ok(Step::Done(Answer::new(S_OK)))
        }
        Pending::Id { out } => {
            give(&mut state.guest, out, address)?;
            Ok(Step::Done(Answer::new(S_OK)))
        }
        Pending::Caught { then } => after(state, then),
        Pending::Paged { client, plan } => Ok(paged(state, client, plan, address)),
        Pending::Opened { first } => Ok(opened(first)),
        Pending::Woken => Ok(Step::Done(Answer::new(S_OK))),
        Pending::Loudened { code } => Ok(loudened(&state, code)),
        Pending::Announced { code } => Ok(Step::Done(Answer::new(code))),
        Pending::Listened { object, listener, clears } => Ok(listened(state, Listener { object, listener }, clears)),
        Pending::Notifying { clears } => Ok(answered(S_OK, clears)),
        Pending::Unlistened { left } => released(&mut state, left),
        Pending::Service { thing, clears, client, out } => served(state, services::Made { thing, client, address, clears }, out),
        Pending::Mix { out } => mixed(state, out, address),
        Pending::Current { format, frames } => current(state, (format, frames), address),
        Pending::Closest { out } => {
            give(&mut state.guest, out, address)?;
            Ok(Step::Done(Answer::new(S_FALSE)))
        }
        Pending::Value { out, clears } => {
            put(&mut state.guest, out.at(), &string_value(out.width(), address))?;
            Ok(Step::Done(if clears { Answer::fail(WinError::SUCCESS, S_OK) } else { Answer::new(S_OK) }))
        }
    }
}

/// 文字列の番地 `address` の VT_LPWSTR の PROPVARIANT (32 ビットは 16 バイト、x64 は値の欄が 16 バイトの 24 バイト)。
///
/// # 契約
/// - 後: 型は 0 バイト目、番地は 8 バイト目、残りは 0 @test(prop_a_string_value_is_laid_out_by_width)
fn string_value(width: Word, address: u32) -> Vec<u8> {
    let words: &[u32] = match width {
        Word::Narrow => &[VT_LPWSTR, 0, address, 0],
        Word::Wide => &[VT_LPWSTR, 0, address, 0, 0, 0],
    };
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// [`resumed`] で進める方法を一つ作る。
macro_rules! operation {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Endpoints<'a>;
            type Ask = Wanting;
            type Next = Pending;

            fn start(state: Endpoints<'_>, args: $args) -> Result<Step<Wanting, Pending>, Halt> {
                $start(state, args)
            }

            fn resume(state: Endpoints<'_>, next: Pending, address: u32) -> Result<Step<Wanting, Pending>, Halt> {
                resumed(state, next, address)
            }
        }
    };
}

pub(super) use operation;

#[cfg(test)]
mod tests;
