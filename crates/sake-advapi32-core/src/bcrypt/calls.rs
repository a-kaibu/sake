//! bcrypt の乱数の提供者の関数と、bcrypt の状態。引数の確かめと提供者のハンドルの表は [`super`]、鍵の並び・署名の確かめ・鍵の表は
//! [`sake_cng_core`]。
//!
//! 乱数の源は `CryptGenRandom` と同じ番号の SHA-1 で、番号の範囲を分けて、ほかの乱数と同じ並びにならないようにする。

use sake_cng_core::Named;
use sake_cng_core::hashing::{self, Provider};
use sake_core::cases;
use sake_save::Save;
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Kind, NOT_SUPPORTED, Providers, SUCCESS, open_status, random_status};
use crate::cng_guest::Cng;
use crate::random::{Drawn, Stream};

#[cfg(test)]
mod tests;

cases! {
    /// bcrypt の、扱わない使い方。
    BcryptCase {
        UnmeasuredAlgorithm = "測っていないアルゴリズムか提供者の BCryptOpenAlgorithmProvider",
        UnreadableName = "読めないか長すぎる名前の BCryptOpenAlgorithmProvider (Windows で測っていない)",
        UnwritableHandle = "書けない出力先の BCryptOpenAlgorithmProvider (Windows で測っていない)",
        UnknownHandle = "開いていないハンドルの bcrypt の関数 (Windows はハンドルの指す先を読む)",
        UnmeasuredHashUse = "測っていない bcrypt のハッシュの使い方",
        HandlesExhausted = "ハンドルを渡し尽くした BCryptOpenAlgorithmProvider",
        UnwritableRandom = "書けない受け取り先の BCryptGenRandom (Windows で測っていない)",
        RandomFromPublicKeyProvider = "公開鍵の提供者の BCryptGenRandom (Windows で測っていない)",
        UnmeasuredImport = "測っていない使い方の BCryptImportKeyPair",
        UnmeasuredVerify = "測っていない使い方の BCryptVerifySignature",
        UnmeasuredGenerate = "測っていない使い方の BCryptGenerateKeyPair か BCryptFinalizeKeyPair",
        UnmeasuredSign = "測っていない使い方の BCryptSignHash",
        UnmeasuredExport = "測っていない使い方の BCryptExportKey",
        UnknownKey = "渡していないか壊した鍵の bcrypt の関数 (Windows はハンドルの指す先を読む)",
        KeysExhausted = "鍵のハンドルを渡し尽くした BCryptImportKeyPair",
    }
}

sake_winapi::word_args! {
    u32, std::convert::identity;
    /// アルゴリズムの提供者のハンドル (BCRYPT_ALG_HANDLE)。
    AlgorithmHandle,
}
sake_winapi::portable_low!(AlgorithmHandle);

/// bcrypt の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Bcrypt {
    /// 開いた提供者。
    pub providers: Providers,
    /// 今までに渡した乱数の塊の数。
    pub randoms: u64,
    /// 公開鍵の提供者と鍵。
    pub keys: sake_cng_core::Keys,
    /// ハッシュの提供者とハッシュ。
    pub hashes: sake_cng_core::hashing::Hashes,
}

/// bcrypt の関数が借りる状態。
pub struct View<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// bcrypt の状態。
    pub state: &'a mut Bcrypt,
}

impl View<'_> {
    /// 理由 `case` で引数を読み書きする口と、状態。
    pub(crate) fn parts(&mut self, case: BcryptCase) -> (Cng<'_>, &mut Bcrypt) {
        (Cng::new(self.guest.reborrow(), case.into()), self.state)
    }
}

/// 理由 `case` で止まる。
pub(crate) fn refused(case: BcryptCase) -> Halt {
    Halt::Refused(case.into())
}

/// bcryptprimitives を読み込んだ印を付ける頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadProvider;

impl Ask for LoadProvider {
    type Reply = ();
}

/// 印を付けた後に `status` を返す続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Marked(u32);

/// 乱数の提供者の関数の一歩。
type Flow = Step<LoadProvider, Marked>;

/// 始め方 `$start` で、印を付けた後に `$status` を返す関数。
macro_rules! marking_operation {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = View<'a>;
            type Ask = LoadProvider;
            type Next = Marked;

            fn start(view: Self::State<'_>, args: Self::Args) -> Result<Flow, Halt> {
                $start(view, args)
            }

            fn resume(_: Self::State<'_>, Marked(status): Marked, (): ()) -> Result<Flow, Halt> {
                Ok(finish(status, false))
            }
        }
    };
}

/// `status` で終わる。`load` なら印を付けてから。
const fn finish(status: u32, load: bool) -> Flow {
    if load { Step::Ask(LoadProvider, Marked(status)) } else { Step::Done(Answer::new(status)) }
}

/// [`OpenAlgorithmProvider`] の始め。
fn open_provider(mut view: View<'_>, (out, algorithm, provider, Flags(flags)): (HandleOut, Va, Va, Flags)) -> Result<Flow, Halt> {
    let (mut read, state) = view.parts(BcryptCase::UnreadableName);
    let algorithm = read.name_at(algorithm)?;
    let provider = read.name_at(provider)?;
    // ハッシュの提供者は、出力先があり、提供者が NULL で、旗が 0 か HMAC の呼び方を測った。
    let hashed = algorithm.as_deref().and_then(sake_cng_core::Hash::named).filter(|_| out.at().get() != 0 && provider.is_none() && flags & !hashing::HMAC == 0);
    let named = if hashed.is_some() { None } else { algorithm.as_deref().and_then(sake_cng_core::algorithm_named) };
    let (status, public) = match named {
        // 公開鍵の提供者は、出力先があり、提供者が NULL で、旗が 0 の呼び方を測った。
        Some(named) if out.at().get() != 0 && provider.is_none() && flags == 0 => match named {
            Named::Known(public) => (SUCCESS, Some(public)),
            Named::OtherCase => (NOT_SUPPORTED, None),
        },
        Some(_) => return Err(refused(BcryptCase::UnmeasuredAlgorithm)),
        None if hashed.is_some() => (SUCCESS, None),
        None => (open_status(algorithm.as_deref(), provider.as_deref(), flags, out.at().get() != 0).ok_or_else(|| refused(BcryptCase::UnmeasuredAlgorithm))?, None),
    };
    if status != SUCCESS {
        return Ok(finish(status, false));
    }
    let handle = state.providers.open().ok_or_else(|| refused(BcryptCase::HandlesExhausted))?;
    read.case = BcryptCase::UnwritableHandle.into();
    read.write(out.at(), &out.encoded(handle))?;
    if let Some(public) = public {
        state.keys.opened(handle, public);
    }
    if let Some(hash) = hashed {
        state.hashes.opened(handle, Provider { hash, keyed: flags == hashing::HMAC });
    }
    Ok(finish(status, true))
}

marking_operation!(
    /// `BCryptOpenAlgorithmProvider(ハンドルの出力先, アルゴリズム, 提供者, 旗)`。
    ///
    /// # 契約
    /// - 拒む: [`open_status`] の拒むもの、読めない名前、書けない出力先は `Refused`
    /// - 後: [`open_status`] が成功ならハンドルを開いて書き、他は何も書かずその答え。成功は bcryptprimitives を読み込む @test(sake::guests bcryptrng::the_default_host_matches_windows)
    /// - 失敗: ハンドルを開いた後で書けずに止まる
    OpenAlgorithmProvider, (HandleOut, Va, Va, Flags), open_provider
);

/// [`GenRandom`] の始め。
fn random(mut view: View<'_>, (AlgorithmHandle(handle), buffer, length, Flags(flags)): (AlgorithmHandle, Va, Capacity, Flags)) -> Result<Flow, Halt> {
    let (mut out, state) = view.parts(BcryptCase::UnwritableRandom);
    let kind = state.providers.kind(handle);
    if state.keys.algorithm(handle).is_some() || state.hashes.provider(handle).is_some() {
        return Err(refused(BcryptCase::RandomFromPublicKeyProvider));
    }
    let status = random_status(kind, flags, buffer.get() != 0).ok_or_else(|| refused(BcryptCase::UnknownHandle))?;
    if status != SUCCESS {
        return Ok(finish(status, false));
    }
    let Drawn { bytes, used } = Stream::Cng.draw(state.randoms, sake_num::host_len(length.0));
    out.write(buffer, &bytes)?;
    state.randoms = used;
    Ok(finish(status, kind == Kind::Null))
}

marking_operation!(
    /// `BCryptGenRandom(ハンドル, 入れ物, 大きさ, 旗)`。
    ///
    /// # 契約
    /// - 拒む: [`random_status`] の拒むもの、書けない入れ物は `Refused`
    /// - 後: [`random_status`] が成功なら大きさのバイトの乱数を書き、他は何も書かずその答え @test(sake::guests bcryptrng::the_default_host_matches_windows)
    /// - 失敗: 書く途中で止まる。乱数の番号は書けた後で進める
    GenRandom, (AlgorithmHandle, Va, Capacity, Flags), random
);

/// `BCryptCloseAlgorithmProvider(ハンドル, 旗)`。
///
/// # 契約
/// - 拒む: 渡していないハンドルは `Refused`
/// - 後: [`Providers::close`] の答え。旗は読まない @test(sake::guests bcryptrng::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn close_algorithm_provider(view: View<'_>, (AlgorithmHandle(handle), _flags): (AlgorithmHandle, Flags)) -> Result<Answer, Halt> {
    let state = view.state;
    let status = state.providers.close(handle).ok_or_else(|| refused(BcryptCase::UnknownHandle))?;
    state.keys.closed(handle);
    state.hashes.closed(handle);
    Ok(Answer::new(status))
}
