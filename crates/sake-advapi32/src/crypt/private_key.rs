//! RSA の鍵の組の CryptGenKey・CryptGetUserKey・CryptSignHashA・CryptSignHashW。計算は
//! [`sake_advapi32_core::private_key`]。答えの表は guest/cryptgen.golden (Windows 実機)。

use super::digest::Algorithm;
use super::key::refusal;
use super::{Advapi32, Bad, Held, deliver, hand_out, hand_out_first, random_bytes, refused_maker};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{FALSE, unsupported};
use sake::win::args::{AlgorithmId, Flags, Hcrypt, InfoClass};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::private_key::{Denied, Generation, RsaPrivate, Signing, Spec, sign_flags};
use sake_cng_core::Hash;
use crate::cases::Advapi32Case;

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者、[`Generation::plan`] の測っていない組なら `End`
/// - 後: 鍵の組を提供者の入れ物に置いて (同じ使い道の鍵は入れ替わる) ハンドルを書いて TRUE。最後のエラーはプロセスの最初の
///   成功だけが 0 にする。提供者と受け取り先の NULL は ERROR_INVALID_PARAMETER、断りはその番号で FALSE (受け取り先は変えない)
///   @test(sake::guests cryptgen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, AlgorithmId, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn crypt_gen_key(ctx: &mut Ctx<'_, '_, Advapi32>, (provider, algorithm, flags, out): (Hcrypt, AlgorithmId, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "CryptGenKey";
    if let Some(reply) = refused_maker(ctx, API, provider, out)? {
        return Ok(reply);
    }
    let plan = match (Generation { algorithm: algorithm.0, flags: flags.0 }).plan() {
        Ok(plan) => plan,
        Err(Denied::Silent) => return ctx.fail(WinError::SILENT_CONTEXT, FALSE),
        Err(Denied::Refused(refused)) => {
            let error = refusal(API, refused, Advapi32Case::KeyGeneration)?;
            return ctx.fail(error, FALSE);
        }
    };
    let serial = ctx.dll().crypt.randoms;
    let (bytes, taken) = random_bytes(32, serial);
    let Some(key) = bytes.first_chunk().and_then(|seed| RsaPrivate::generate(plan, *seed)) else {
        return Err(unsupported(API, Advapi32Case::KeyGeneration));
    };
    let crypt = &mut ctx.dll_mut().crypt;
    crypt.randoms = serial.wrapping_add(taken);
    *crypt.containers.entry(provider.0).or_default().slot(plan.spec) = Some(key.clone());
    hand_out_first(ctx, out, Held::PrivateKey { provider: provider.0, key })
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者なら `End`
/// - 後: 入れ物の鍵の新しいハンドルを書いて TRUE (最後のエラーは変えない)。提供者と受け取り先の NULL は
///   ERROR_INVALID_PARAMETER、他の番号は NTE_BAD_KEY、鍵が無ければ NTE_NO_KEY で FALSE (受け取り先は変えない)
///   @test(sake::guests cryptgen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, InfoClass, Va)) -> Result<Reply, End>)]
pub(super) fn crypt_get_user_key(ctx: &mut Ctx<'_, '_, Advapi32>, (provider, number, out): (Hcrypt, InfoClass, Va)) -> Result<Reply, End> {
    const API: &str = "CryptGetUserKey";
    if let Some(reply) = refused_maker(ctx, API, provider, out)? {
        return Ok(reply);
    }
    let Some(spec) = Spec::of(number.0) else {
        return ctx.fail(WinError::BAD_KEY, FALSE);
    };
    let crypt = &mut ctx.dll_mut().crypt;
    let Some(key) = crypt.containers.get_mut(&provider.0).and_then(|container| container.slot(spec).clone()) else {
        return ctx.fail(WinError::NO_KEY, FALSE);
    };
    let handle = crypt.open(Held::PrivateKey { provider: provider.0, key })?;
    hand_out(ctx, out, handle)
}

/// 署名の引数。
type Sign = (Hcrypt, InfoClass, Va, Flags, Va, Va);

/// `api` (A と W の版) の署名。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Sign) -> Result<Reply, End>)]
fn sign(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, (hash, number, description, flags, signature, size): Sign) -> Result<Reply, End> {
    let (provider, named) = match ctx.dll().crypt.held.get(&hash.0) {
        Some(Held::Hash { provider, hashing }) => (
            *provider,
            match hashing.algorithm() {
                Algorithm::Md5 => Hash::Md5,
                Algorithm::Sha1 => Hash::Sha1,
            },
        ),
        Some(Held::Provider | Held::Key { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => return Bad::of(hash.0).answer(ctx, api),
    };
    if size.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if let Err(refused) = sign_flags(flags.0) {
        let error = refusal(api, refused, Advapi32Case::KeyGeneration)?;
        return ctx.fail(error, FALSE);
    }
    let Some(spec) = Spec::of(number.0) else {
        return ctx.fail(WinError::BAD_ALGID, FALSE);
    };
    let Some(key) = ctx.dll_mut().crypt.containers.get_mut(&provider).and_then(|container| container.slot(spec).clone()) else {
        return ctx.fail(WinError::BAD_KEYSET, FALSE);
    };
    if description.get() != 0 {
        return Err(unsupported(api, Advapi32Case::SignatureDescription));
    }
    let Some(need) = key.size().and_then(|size| u32::try_from(size).ok()) else {
        return Err(unsupported(api, Advapi32Case::KeyGeneration));
    };
    deliver(ctx, signature, size, need, |ctx| {
        let digest = match ctx.dll_mut().crypt.hash(hash.0) {
            Ok(hashing) => hashing.value(),
            Err(_) => return Err(unsupported(api, Advapi32Case::ForeignCryptHandle)),
        };
        key.sign(Signing { named, digest: &digest, flags: flags.0 }).map_err(|_| unsupported(api, Advapi32Case::KeyGeneration))
    })
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒むハッシュ、説明、測っていない旗なら `End`
/// - 後: ハッシュの提供者の入れ物の鍵の署名を [`deliver`] で渡す (書くときだけハッシュを終わらせる)。大きさの NULL は
///   ERROR_INVALID_PARAMETER、他の鍵の番号は NTE_BAD_ALGID、鍵が無ければ NTE_BAD_KEYSET で FALSE
///   @test(sake::guests cryptgen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 署名か大きさか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Sign) -> Result<Reply, End>)]
pub(super) fn crypt_sign_hash_a(ctx: &mut Ctx<'_, '_, Advapi32>, arguments: Sign) -> Result<Reply, End> {
    sign(ctx, "CryptSignHashA", arguments)
}

/// # 契約
/// - 拒む: [`crypt_sign_hash_a`] と同じ
/// - 後: [`crypt_sign_hash_a`] と同じ (説明は NULL だけを受けるので文字の幅に依らない)
///   @test(sake::guests cryptgen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 署名か大きさか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Sign) -> Result<Reply, End>)]
pub(super) fn crypt_sign_hash_w(ctx: &mut Ctx<'_, '_, Advapi32>, arguments: Sign) -> Result<Reply, End> {
    sign(ctx, "CryptSignHashW", arguments)
}
