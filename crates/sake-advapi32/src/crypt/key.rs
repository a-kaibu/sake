//! RC4 の鍵の CryptDeriveKey・CryptEncrypt・CryptDecrypt・CryptGetKeyParam・CryptDestroyKey。計算は
//! [`sake_advapi32_core::key`]。答えの表は guest/cryptrc4.golden (Windows 実機)。

use super::{Advapi32, AnyKey, Held, deliver, destroy, hand_out, refused_maker};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::{AlgorithmId, Bool32, Capacity, Flags, Hcrypt, InfoClass};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::key::{Param, Rc4Key, Refused, Request, cipher_flags};
use crate::cases::Advapi32Case;

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者、[`Request::shape`] の測っていない組なら `End`
/// - 後: ハッシュを閉じて (値を取り出して) 鍵のハンドルを書いて TRUE (最後のエラーは変えない)。提供者・ハッシュ・受け取り先の
///   NULL は ERROR_INVALID_PARAMETER で、アルゴリズムと旗の断りは 0 を書いて FALSE @test(sake::guests cryptrc4::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, AlgorithmId, Hcrypt, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn crypt_derive_key(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    (provider, algorithm, hash, flags, out): (Hcrypt, AlgorithmId, Hcrypt, Flags, Va),
) -> Result<Reply, End> {
    const API: &str = "CryptDeriveKey";
    if let Some(reply) = refused_maker(ctx, API, provider, out)? {
        return Ok(reply);
    }
    if let Err(bad) = ctx.dll_mut().crypt.hash(hash.0) {
        return bad.answer(ctx, API);
    }
    let shape = match (Request { algorithm: algorithm.0, flags: flags.0 }).shape() {
        Ok(shape) => shape,
        Err(refused) => {
            let error = refusal(API, refused, Advapi32Case::OtherKeyAlgorithm)?;
            return match ctx.write_or_raise(out, &0u32.to_le_bytes())? {
                Ok(()) => ctx.fail(error, FALSE),
                Err(reply) => Ok(reply),
            };
        }
    };
    let crypt = &mut ctx.dll_mut().crypt;
    let digest = match crypt.hash(hash.0) {
        Ok(hashing) => hashing.value(),
        Err(bad) => return bad.answer(ctx, API),
    };
    let handle = crypt.open(Held::Key { provider: provider.0, key: Box::new(Rc4Key::derive(shape, &digest)) })?;
    hand_out(ctx, out, handle)
}

/// 断る理由 `refused` の最後のエラー。測っていない組は `unmeasured` で止める。
#[flux_rs::spec(fn(&str, Refused, Advapi32Case) -> Result<WinError, End>)]
pub(super) fn refusal(api: &'static str, refused: Refused, unmeasured: Advapi32Case) -> Result<WinError, End> {
    match refused {
        Refused::Algorithm => Ok(WinError::BAD_ALGID),
        Refused::Flags => Ok(WinError::BAD_FLAGS),
        Refused::Type => Ok(WinError::BAD_TYPE),
        Refused::Version => Ok(WinError::BAD_VER),
        Refused::Data => Ok(WinError::BAD_DATA),
        Refused::Length => Ok(WinError::BAD_LEN),
        Refused::KeyState => Ok(WinError::BAD_KEY_STATE),
        Refused::Range => Ok(WinError::INVALID_PARAMETER),
        Refused::Unmeasured => Err(unsupported(api, unmeasured)),
    }
}

/// 暗号化と復号の共通の引数。
#[derive(Clone, Copy)]
struct Cipher {
    /// 鍵。
    key: Hcrypt,
    /// 平文を足すハッシュ (無ければ NULL)。
    hash: Hcrypt,
    /// 旗。
    flags: Flags,
    /// データの番地。
    data: Va,
    /// データの大きさの番地。
    size: Va,
    /// 最後の塊か。
    last: bool,
}

impl Cipher {
    /// 鍵と旗を確かめ、データの大きさを読んで `step` へ渡す。
    #[flux_rs::spec(fn(Self, &mut Ctx<Advapi32>, &str, _) -> Result<Reply, End>)]
    fn checked(
        self,
        ctx: &mut Ctx<'_, '_, Advapi32>,
        api: &'static str,
        step: impl FnOnce(Self, &mut Ctx<'_, '_, Advapi32>, u32) -> Result<Reply, End>,
    ) -> Result<Reply, End> {
        match self.length(ctx, api)? {
            Ok(length) => step(self, ctx, length),
            Err(reply) => Ok(reply),
        }
    }

    /// 鍵と旗を確かめて、データの大きさを読む。`Err` はそのまま返す答え。
    #[flux_rs::spec(fn(Self, &mut Ctx<Advapi32>, &str) -> Result<Result<u32, Reply>, End>)]
    fn length(self, ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str) -> Result<Result<u32, Reply>, End> {
        if let Err(bad) = ctx.dll_mut().crypt.key(self.key.0) {
            return bad.answer(ctx, api).map(Err);
        }
        if let Err(refused) = cipher_flags(self.flags.0) {
            let error = refusal(api, refused, Advapi32Case::CryptFlags)?;
            return ctx.fail(error, FALSE).map(Err);
        }
        if self.size.get() == 0 {
            return Err(unsupported(api, Advapi32Case::CryptNullArgument));
        }
        Ok(ctx.read_or_raise::<[u8; 4]>(self.size)?.map(u32::from_le_bytes))
    }

    /// 鍵の列を `data` に重ね、最後の塊なら始めに戻す。
    #[flux_rs::spec(fn(Self, &mut Ctx<Advapi32>, &str, Option<&mut Vec<u8>>) -> Result<Option<Reply>, End>)]
    fn run(self, ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, data: Option<&mut Vec<u8>>) -> Result<Option<Reply>, End> {
        match ctx.dll_mut().crypt.key(self.key.0) {
            Ok(key) => {
                if let Some(data) = data {
                    key.apply(data);
                }
                if self.last {
                    key.rewind();
                }
                Ok(None)
            }
            Err(bad) => bad.answer(ctx, api).map(Some),
        }
    }

    /// ハッシュに `plain` を足す。値を取り出した後のハッシュは NTE_BAD_HASH_STATE の答え。
    #[flux_rs::spec(fn(Self, &mut Ctx<Advapi32>, &str, &[u8]) -> Result<Option<Reply>, End>)]
    fn add(self, ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, plain: &[u8]) -> Result<Option<Reply>, End> {
        if self.hash.0 == 0 {
            return Ok(None);
        }
        match ctx.dll_mut().crypt.hash(self.hash.0) {
            Ok(hashing) if hashing.finished() => ctx.fail(WinError::BAD_HASH_STATE, FALSE).map(Some),
            Ok(hashing) => {
                hashing.add(plain);
                Ok(None)
            }
            Err(bad) => bad.answer(ctx, api).map(Some),
        }
    }
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む鍵とハッシュ、測っていない旗、大きさの NULL、ハッシュのあるデータの NULL なら `End`
/// - 後: データが NULL なら大きさを答えて TRUE。ハッシュに平文を足し (終わったハッシュは NTE_BAD_HASH_STATE で何も
///   変えない)、受け取り先が足りなければ大きさを書いて ERROR_MORE_DATA で FALSE、足りれば暗号にして TRUE (最後のエラーは
///   変えない)。`final` なら列を始めに戻す @test(sake::guests cryptrc4::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — データか大きさか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, Hcrypt, Bool32, Flags, Va, Va, Capacity)) -> Result<Reply, End>)]
pub(super) fn crypt_encrypt(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    (key, hash, last, flags, data, size, room): (Hcrypt, Hcrypt, Bool32, Flags, Va, Va, Capacity),
) -> Result<Reply, End> {
    const API: &str = "CryptEncrypt";
    let call = Cipher { key, hash, flags, data, size, last: last.0 != 0 };
    call.checked(ctx, API, |call, ctx, length| encrypt(ctx, API, call, Room { length, room: room.0 }))
}

/// 暗号化するデータの大きさと受け取り先の大きさ。
#[derive(Clone, Copy)]
struct Room {
    /// データの大きさ。
    length: u32,
    /// 受け取り先の大きさ。
    room: u32,
}

/// 鍵を確かめた後の CryptEncrypt。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Cipher, Room) -> Result<Reply, End>)]
fn encrypt(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, call: Cipher, Room { length, room }: Room) -> Result<Reply, End> {
    if call.data.get() == 0 {
        if call.hash.0 != 0 {
            return Err(unsupported(api, Advapi32Case::CryptNullArgument));
        }
        if let Some(reply) = call.run(ctx, api, None)? {
            return Ok(reply);
        }
        return Ok(Reply::Return(TRUE));
    }
    let mut bytes = match ctx.read_vec_or_raise(call.data, sake::guest::host_len(length))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if let Some(reply) = call.add(ctx, api, &bytes)? {
        return Ok(reply);
    }
    if room < length {
        if let Some(reply) = call.run(ctx, api, None)? {
            return Ok(reply);
        }
        return ctx.fail(WinError::MORE_DATA, FALSE);
    }
    if let Some(reply) = call.run(ctx, api, Some(&mut bytes))? {
        return Ok(reply);
    }
    Ok(match ctx.write_or_raise(call.data, &bytes)? {
        Ok(()) => Reply::Return(TRUE),
        Err(reply) => reply,
    })
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む鍵とハッシュ、測っていない旗、大きさとデータの NULL なら `End`
/// - 後: 大きさ 0 の `final` は NTE_BAD_LEN で FALSE (列は戻さない)。他はその場で復号して `final` なら列を始めに戻し、
///   ハッシュに平文を足して (終わったハッシュは NTE_BAD_HASH_STATE で FALSE) TRUE で最後のエラーは 0 @test(sake::guests cryptrc4::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — データか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, Hcrypt, Bool32, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn crypt_decrypt(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    (key, hash, last, flags, data, size): (Hcrypt, Hcrypt, Bool32, Flags, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "CryptDecrypt";
    let call = Cipher { key, hash, flags, data, size, last: last.0 != 0 };
    call.checked(ctx, API, |call, ctx, length| decrypt(ctx, API, call, length))
}

/// 鍵を確かめた後の CryptDecrypt。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Cipher, u32) -> Result<Reply, End>)]
fn decrypt(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, call: Cipher, length: u32) -> Result<Reply, End> {
    if call.data.get() == 0 {
        return Err(unsupported(api, Advapi32Case::CryptNullArgument));
    }
    if length == 0 && call.last {
        return ctx.fail(WinError::BAD_LEN, FALSE);
    }
    let mut bytes = match ctx.read_vec_or_raise(call.data, sake::guest::host_len(length))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if let Some(reply) = call.run(ctx, api, Some(&mut bytes))? {
        return Ok(reply);
    }
    if let Err(reply) = ctx.write_or_raise(call.data, &bytes)? {
        return Ok(reply);
    }
    if let Some(reply) = call.add(ctx, api, &bytes)? {
        return Ok(reply);
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む鍵と、測っていない項目なら `End`
/// - 後: 項目の値を [`deliver`] で渡す。大きさの NULL は ERROR_INVALID_PARAMETER、0 でない旗は NTE_BAD_FLAGS、知らない項目は
///   NTE_BAD_TYPE で FALSE @test(sake::guests cryptrc4::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値か大きさか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn crypt_get_key_param(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    (key, which, data, size, flags): (Hcrypt, InfoClass, Va, Va, Flags),
) -> Result<Reply, End> {
    const API: &str = "CryptGetKeyParam";
    let param = match ctx.dll().crypt.any_key(key.0) {
        Ok(AnyKey::Rc4(key)) => key.param(which.0),
        Ok(AnyKey::Public(key)) => key.param(which.0),
        Ok(AnyKey::Private(key)) => key.param(which.0),
        Err(bad) => return bad.answer(ctx, API),
    };
    if size.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if flags.0 != 0 {
        return ctx.fail(WinError::BAD_FLAGS, FALSE);
    }
    match param {
        Param::Value(value) => {
            let Ok(need) = u32::try_from(value.len()) else {
                return Err(unsupported(API, Advapi32Case::OtherKeyParam));
            };
            deliver(ctx, data, size, need, |_| Ok(value))
        }
        Param::BadType => ctx.fail(WinError::BAD_TYPE, FALSE),
        Param::NotFound => ctx.fail(WinError::NTE_NOT_FOUND, FALSE),
        Param::Unmeasured => Err(unsupported(API, Advapi32Case::OtherKeyParam)),
    }
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒むハンドルなら `End`
/// - 後: 鍵を壊して TRUE (最後のエラーは変えない)。NULL は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptrc4::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。鍵は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt,)) -> Result<Reply, End>)]
pub(super) fn crypt_destroy_key(ctx: &mut Ctx<'_, '_, Advapi32>, (key,): (Hcrypt,)) -> Result<Reply, End> {
    let found = ctx.dll().crypt.any_key(key.0).map(|_| ());
    destroy(ctx, "CryptDestroyKey", key, found)
}
