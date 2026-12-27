//! ncrypt の鍵: 作る・仕上げる・読み込む・書き出す・署名する・確かめる・放す。名前の付いた鍵の置き場は [`named`]。
//!
//! 鍵の中身は bcrypt の公開鍵 ([`crate::Key`]) と同じで、引数の確かめ方と答え (SECURITY_STATUS) が違う。全て Windows 実機
//! (guest/ncryptkey.golden) で測った。測っていない使い方は `None` で答え、呼び出し側が拒む。
//! - 旗は NCRYPT_SILENT_FLAG (0x40) を除いて確かめる。RSA の署名と確かめは BCRYPT_PAD_PKCS1 か BCRYPT_PAD_PSS を要る
//!   (bcrypt と違い 0 は NTE_BAD_FLAGS)。
//! - 秘密の部分はどの鍵からも書き出せない (NTE_NOT_SUPPORTED)。

use sake_ordered::BTreeMap;
use sake_save::Save;

use self::named::{EXISTS, Identity, MACHINE, NAME_LIMIT, Named as NamedKey, OVERWRITE, SPECS_MEASURED, Stored};
use self::properties::Settings;
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER, NOT_SUPPORTED, NULL_REF, SUCCESS};
use crate::blob::CurveUse;
use crate::{Algorithm, BlobType, Curve, InfoForm, Key, Named, Output, Padding, Request, Unfinished, blob_type, stored_algorithm_named, word};

pub mod agreement;
pub mod crypt;
pub mod named;
pub mod properties;
#[cfg(test)]
mod tests;

/// NTE_BAD_ALGID (暗号化できないアルゴリズム)。
pub const BAD_ALGORITHM: u32 = 0x8009_0008;
/// NTE_BAD_DATA (読めない鍵の並び)。
pub const BAD_DATA: u32 = 0x8009_0005;
/// NTE_BAD_SIGNATURE。
pub const BAD_SIGNATURE: u32 = 0x8009_0006;
/// NTE_BAD_TYPE (鍵に合わない並びの種類)。
pub const BAD_TYPE: u32 = 0x8009_000A;
/// NTE_BAD_KEY_STATE (仕上げていない鍵の書き出し)。
pub const BAD_KEY_STATE: u32 = 0x8009_000B;
/// NTE_NO_KEY (秘密の部分の無い鍵の署名)。
pub const NO_KEY: u32 = 0x8009_000D;
/// NTE_PERM (鍵の使い道に無い操作)。
pub const NO_PERMISSION: u32 = 0x8009_0010;
/// NTE_NOT_FOUND (持たないプロパティ)。
pub const NOT_FOUND_PROPERTY: u32 = 0x8009_0011;
/// NTE_BUFFER_TOO_SMALL。
pub const BUFFER_TOO_SMALL: u32 = 0x8009_0028;

/// NCRYPT_SILENT_FLAG。
const SILENT: u32 = 0x40;
/// 作成が受ける旗。NCRYPT_MACHINE_KEY_FLAG と NCRYPT_OVERWRITE_KEY_FLAG は名前の無い鍵には働かない。
const CREATION_FLAGS: u32 = SILENT | MACHINE | OVERWRITE;
/// NCRYPT_NO_KEY_VALIDATION。
const NO_VALIDATION: u32 = 8;
/// 読み込みが拒む旗。
const BAD_IMPORT_FLAG: u32 = 1;
/// BCRYPT_PAD_PKCS1・BCRYPT_PAD_PSS。
const PKCS1: u32 = 2;
const PSS: u32 = 8;
/// 長さを決めていない RSA の鍵のビット数。
const RSA_BITS: u32 = 1024;
/// 最初に渡す鍵のハンドル。
const FIRST: u32 = 0x4E4B_0000;
/// ハンドルの間隔。
const STEP: u32 = 0x10;

/// bcrypt の NTSTATUS `status` と同じ失敗の SECURITY_STATUS。どれでもなければそのまま (NTE_BAD_DATA は両方で同じ)。
const fn security(status: u32) -> u32 {
    match status {
        crate::INVALID_HANDLE => INVALID_HANDLE,
        crate::INVALID_PARAMETER => INVALID_PARAMETER,
        crate::BUFFER_TOO_SMALL => BUFFER_TOO_SMALL,
        crate::NOT_SUPPORTED => NOT_SUPPORTED,
        crate::INVALID_SIGNATURE => BAD_SIGNATURE,
        other => other,
    }
}

/// 出力先へ何も書かない答え。
const fn refused(status: u32, length: Option<usize>) -> Output {
    Output { status, length, bytes: None }
}

/// ハンドルの指す鍵。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
enum Slot {
    /// 仕上げていない鍵。
    #[save(1)]
    Unfinished(#[save(1)] Unfinished),
    /// 使える鍵。
    #[save(2)]
    Ready(#[save(1)] Key),
}

/// 旗の付いた、鍵のハンドルへの呼び出し。
#[derive(Debug, Clone, Copy)]
pub struct Flagged {
    /// ハンドル。
    pub handle: u32,
    /// dwFlags。
    pub flags: u32,
}

/// 鍵と、それを開いた提供者のハンドル。
#[derive(Debug, Clone, Copy)]
pub struct Opening {
    /// 鍵のハンドル。
    pub key: u32,
    /// 提供者のハンドル。
    pub provider: u32,
}

/// `NCryptCreatePersistedKey` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Creation<'a> {
    /// pszAlgId。NULL は `None`。
    pub algorithm: Option<&'a [u16]>,
    /// pszKeyName。NULL は `None`。
    pub name: Option<&'a [u16]>,
    /// dwLegacyKeySpec。
    pub spec: u32,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptImportKey` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Import<'a> {
    /// pszBlobType。NULL は `None`。
    pub kind: Option<&'a [u16]>,
    /// pbData。NULL は `None`。
    pub blob: Option<&'a [u8]>,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptExportKey` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Export<'a> {
    /// pszBlobType。NULL は `None`。
    pub kind: Option<&'a [u16]>,
    /// 出力先の大きさ。出力先が NULL なら `None`。
    pub room: Option<usize>,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptSignHash` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Signing<'a> {
    /// padding info。[`NcryptKeys::info_form`] の形で読んだもの。
    pub padding: Padding,
    /// dwFlags。
    pub flags: u32,
    /// ハッシュ。
    pub hash: &'a [u8],
    /// 出力先の大きさ。出力先が NULL なら `None`。
    pub room: Option<usize>,
}

/// `NCryptVerifySignature` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Verification<'a> {
    /// padding info。[`NcryptKeys::info_form`] の形で読んだもの。
    pub padding: Padding,
    /// dwFlags。
    pub flags: u32,
    /// ハッシュ。
    pub hash: &'a [u8],
    /// 署名。
    pub signature: &'a [u8],
}

/// 鍵のハンドルを受ける関数の答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// 状態と書くもの。
    pub output: Output,
    /// ハンドルが鍵を指していた (そのとき仕上げと署名は最後のエラーを 0 にする)。
    pub on_key: bool,
}

/// `NCryptImportKey` の答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imported {
    /// 鍵のハンドルか、断る SECURITY_STATUS。
    pub result: Result<u32, u32>,
    /// 最後のエラーを 0 にするか。
    pub cleared: bool,
}

impl Imported {
    /// 提供者に届く前に断った答え。
    const fn failed(status: u32) -> Self {
        Self { result: Err(status), cleared: false }
    }
}

/// 渡した鍵の表。
#[derive(Debug, Default, Save)]
pub struct NcryptKeys {
    /// 渡した鍵のハンドルの数。
    #[save(1)]
    made: u32,
    /// 放していない鍵。
    #[save(2)]
    live: BTreeMap<u32, Slot>,
    /// 鍵ごとのプロパティ。無ければ [`Settings::default`]。
    #[save(3, absent = BTreeMap::new())]
    settings: BTreeMap<u32, Settings>,
    /// 提供者が一度でも「受けない」(NTE_NOT_SUPPORTED) に当たったか。名前の無い鍵の "Name"、ECDH の鍵の
    /// "SignatureLength"、楕円曲線の公開の並びを秘密の並びとして取り込むことのうち、初めての呼び出しだけが最後のエラーを 0 にする。
    #[save(4, absent = false)]
    missed: bool,
    /// 名前の付いた鍵のハンドル。
    #[save(5, absent = BTreeMap::new())]
    named: BTreeMap<u32, NamedKey>,
    /// 名前の付いた鍵の置き場。
    #[save(6, absent = BTreeMap::new())]
    stored: BTreeMap<Identity, Stored>,
    /// 途中の `NCryptEnumKeys` の一覧 (状態の番地ごとの、残りの鍵)。
    #[save(7, absent = BTreeMap::new())]
    walks: BTreeMap<u32, Vec<Identity>>,
    /// 合意した値 (ハンドルごと)。放したものは `None`。
    #[save(8, absent = BTreeMap::new())]
    secrets: agreement::Secrets,
}

/// 並びの見出しの印の使い方と曲線。
fn curve_of(blob: &[u8], magic: fn(CurveUse, Curve) -> u32) -> Option<(CurveUse, Curve)> {
    let found = word(blob, 0)?;
    let curves = |usage| [Curve::P256, Curve::P384, Curve::P521].map(|curve| (usage, curve));
    [curves(CurveUse::Signing), curves(CurveUse::Agreement)].into_iter().flatten().find(|&(usage, curve)| magic(usage, curve) == found)
}

/// 曲線 `curve` の秘密の並びの丁度の長さ (見出しと、座標二つと秘密の数)。
const fn private_length(curve: Curve) -> usize {
    curve.size().saturating_mul(3).saturating_add(crate::blob::ECC_HEADER)
}

/// 種類 `kind` の並び `blob` の鍵。失敗は SECURITY_STATUS。
fn parsed(kind: BlobType, blob: &[u8]) -> Option<Result<Key, u32>> {
    let rsa_public = || Key::import(Algorithm::Rsa, BlobType::RsaPublic, blob);
    let ecc_public = |(usage, curve): (CurveUse, Curve)| Key::import(usage.algorithm(curve), BlobType::EccPublic, blob);
    match kind {
        BlobType::RsaPublic => rsa_public(),
        BlobType::Public if word(blob, 0) == Some(crate::blob::RSA_PUBLIC_MAGIC) => rsa_public(),
        BlobType::EccPublic | BlobType::Public => match curve_of(blob, CurveUse::public_magic) {
            Some(found) => ecc_public(found),
            None => Some(Err(crate::INVALID_PARAMETER)),
        },
        BlobType::RsaPrivate => Some(Key::import(Algorithm::Rsa, kind, blob)?.map_err(|_| crate::NOT_SUPPORTED)),
        BlobType::EccPrivate => {
            let Some((usage, curve)) = curve_of(blob, CurveUse::private_magic).filter(|&(_, curve)| blob.len() == private_length(curve)) else {
                return Some(Err(NOT_SUPPORTED));
            };
            Some(Key::import(usage.algorithm(curve), kind, blob)?.map_err(|_| crate::NOT_SUPPORTED))
        }
        BlobType::Private | BlobType::RsaFull => None,
        BlobType::Other => Some(Err(crate::NOT_SUPPORTED)),
    }
    .map(|answer| answer.map_err(security))
}

impl NcryptKeys {
    /// 鍵を置いてハンドルを渡す。渡し尽くしたら `None`。
    fn add(&mut self, slot: Slot) -> Option<u32> {
        let handle = self.next_handle()?;
        self.live.insert(handle, slot);
        Some(handle)
    }

    /// まだ渡していないハンドル。渡し尽くしたら `None`。
    fn next_handle(&mut self) -> Option<u32> {
        let handle = self.made.checked_mul(STEP)?.checked_add(FIRST)?;
        self.made = self.made.checked_add(1)?;
        Some(handle)
    }

    /// `handle` が放していない鍵か (`NCryptIsKeyHandle`)。
    ///
    /// # 契約
    /// - 後: 渡して放していないハンドルだけ真 @test(keys_match_a_set_model)
    #[must_use]
    pub fn holds(&self, handle: u32) -> bool {
        self.live.contains_key(&handle)
    }

    /// `handle` が仕上げていない鍵か。仕上げには乱数の種が要る。
    ///
    /// # 契約
    /// - 後: 作って仕上げていない鍵だけ真 @test(keys_match_a_set_model)
    #[must_use]
    pub fn pending(&self, handle: u32) -> bool {
        matches!(self.live.get(&handle), Some(Slot::Unfinished(_)))
    }

    /// 鍵か合意した値を放す (`NCryptFreeObject`)。どちらでもなければ `false`。
    ///
    /// # 契約
    /// - 後: 放していない鍵か値なら放して真 @test(keys_match_a_set_model) @test(both_sides_agree)
    pub fn free(&mut self, handle: u32) -> bool {
        self.settings.remove(&handle);
        self.named.remove(&handle);
        self.live.remove(&handle).is_some() || self.secrets.get_mut(&handle).and_then(Option::take).is_some()
    }

    /// `handle` が放し終えた合意した値か。
    ///
    /// # 契約
    /// - 後: 放した値のハンドルだけ真 @test(both_sides_agree) @test(sake::guests ncryptecdh::the_default_host_matches_windows)
    #[must_use]
    pub fn released(&self, handle: u32) -> bool {
        self.secrets.get(&handle).is_some_and(Option::is_none)
    }

    /// `NCryptDeleteKey` の答え。
    ///
    /// # 契約
    /// - 後: 受けない旗は NTE_BAD_FLAGS で何もしない。鍵でないハンドルは NTE_INVALID_HANDLE、置き場に無くなった名前の付いた鍵は NTE_BAD_KEYSET で残し、他は放して (名前の付いた仕上げた鍵は置き場から消して) 0 @test(named_keys_match_a_model) @test(keys_match_a_set_model) @test(sake::guests ncryptkey::the_default_host_matches_windows)
    pub fn delete(&mut self, Flagged { handle, flags }: Flagged) -> u32 {
        if flags & !SILENT != 0 {
            return BAD_FLAGS;
        }
        if !self.holds(handle) {
            return INVALID_HANDLE;
        }
        let status = self.discard(handle);
        if status == SUCCESS {
            self.free(handle);
        }
        status
    }

    /// 鍵のハンドルを開いた提供者を覚える。
    ///
    /// # 契約
    /// - 後: 放していない鍵の "Provider Handle" が `provider` @test(properties_match_a_model)
    pub fn opened_by(&mut self, Opening { key, provider }: Opening) {
        if self.live.contains_key(&key) {
            self.settings.entry(key).or_default().provider = Some(provider);
        }
    }

    /// `NCryptCreatePersistedKey` の答え: 仕上げていない鍵のハンドルか SECURITY_STATUS。
    ///
    /// # 契約
    /// - 拒む: RSA と ECDSA の他の、提供者が持つアルゴリズム、名前の有る鍵の測っていない旧い鍵の種類、渡し尽くしたハンドルは `None`
    /// - 後: NULL の名前は 0x800706F4、受けない旗は NTE_BAD_FLAGS、提供者の持たない名前と大文字小文字の違う名前は NTE_NOT_SUPPORTED @test(sake::guests ncryptkey::the_default_host_matches_windows) @test(creation_answers_by_flags_and_name)
    pub fn create(&mut self, Creation { algorithm, name, spec, flags }: Creation) -> Option<Result<u32, u32>> {
        let Some(wanted) = algorithm else { return Some(Err(NULL_REF)) };
        if flags & !CREATION_FLAGS != 0 {
            return Some(Err(BAD_FLAGS));
        }
        let algorithm = match stored_algorithm_named(wanted) {
            Some(Named::Known(algorithm)) => algorithm,
            Some(Named::OtherCase) => return Some(Err(NOT_SUPPORTED)),
            None => return (crate::storage::supported_status(wanted, 0) == NOT_SUPPORTED).then_some(Err(NOT_SUPPORTED)),
        };
        let named = match name {
            Some(name) => {
                let machine = flags & MACHINE != 0;
                if name.len() > NAME_LIMIT {
                    return Some(Err(INVALID_PARAMETER));
                }
                if flags & OVERWRITE == 0 && self.stores(name, machine) {
                    return Some(Err(EXISTS));
                }
                if spec > SPECS_MEASURED {
                    return None;
                }
                if spec == SPECS_MEASURED && algorithm != Algorithm::Rsa {
                    return Some(Err(INVALID_PARAMETER));
                }
                Some(NamedKey { identity: Identity::new(name, machine), name: name.to_vec(), spec })
            }
            None => None,
        };
        let bits = if algorithm == Algorithm::Rsa { RSA_BITS } else { 0 };
        let started = Unfinished::begin(algorithm, Request { bits, flags: 0 })?.ok()?;
        let handle = self.add(Slot::Unfinished(started))?;
        if let Some(named) = named {
            self.named.insert(handle, named);
        }
        Some(Ok(handle))
    }

    /// `NCryptFinalizeKey` の答え。`seed` は仕上げていない鍵を作る乱数の種。
    ///
    /// # 契約
    /// - 拒む: 作れない鍵は `None`
    /// - 後: 鍵でないハンドルは NTE_INVALID_HANDLE、受けない旗は NTE_BAD_FLAGS、仕上げ済みは NTE_INVALID_HANDLE、他は鍵を作って 0 @test(keys_match_a_set_model) @test(sake::guests ncryptkey::the_default_host_matches_windows)
    pub fn finalize(&mut self, Flagged { handle, flags }: Flagged, seed: [u8; 32]) -> Option<Answer> {
        let answer = |status, on_key| Some(Answer { output: refused(status, None), on_key });
        let Some(slot) = self.live.get(&handle) else { return answer(INVALID_HANDLE, false) };
        if flags & !SILENT != 0 {
            return answer(BAD_FLAGS, true);
        }
        let &Slot::Unfinished(started) = slot else { return answer(INVALID_HANDLE, true) };
        let made = started.finish(seed)?;
        self.keep(handle, &made);
        self.live.insert(handle, Slot::Ready(made));
        answer(SUCCESS, true)
    }

    /// `NCryptImportKey` の答え: 鍵のハンドルか SECURITY_STATUS。
    ///
    /// # 契約
    /// - 拒む: 測っていない旗と並び、渡し尽くしたハンドルは `None`
    /// - 後: 旗 1 は NTE_BAD_FLAGS、NULL の種類は NTE_INVALID_PARAMETER、NULL の並びは 0x800706F4、知らない種類は NTE_NOT_SUPPORTED、読めない並びは種類ごとの失敗 @test(sake::guests ncryptkey::the_default_host_matches_windows) @test(any_import_is_answered)
    pub fn import(&mut self, Import { kind, blob, flags }: Import) -> Option<Imported> {
        if flags & BAD_IMPORT_FLAG != 0 {
            return Some(Imported::failed(BAD_FLAGS));
        }
        if flags & !(SILENT | NO_VALIDATION) != 0 {
            return None;
        }
        let Some(kind) = kind else { return Some(Imported::failed(INVALID_PARAMETER)) };
        let kind = blob_type(kind);
        if kind == BlobType::Other {
            return Some(Imported::failed(NOT_SUPPORTED));
        }
        let Some(blob) = blob else { return Some(Imported::failed(NULL_REF)) };
        match parsed(kind, blob)? {
            Ok(key) => self.add(Slot::Ready(key)).map(|handle| Imported { result: Ok(handle), cleared: false }),
            Err(status) => {
                let public_as_private = kind == BlobType::EccPrivate && curve_of(blob, CurveUse::public_magic).is_some();
                Some(Imported { result: Err(status), cleared: public_as_private && self.first_miss() })
            }
        }
    }

    /// 初めて「受けない」に当たったなら真にして覚える。
    const fn first_miss(&mut self) -> bool {
        !std::mem::replace(&mut self.missed, true)
    }

    /// `NCryptExportKey` の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない組 (PRIVATEBLOB、鍵と違うアルゴリズムの秘密の並び) は `None`
    /// - 後: 公開の並びは書き、秘密の並びは NTE_NOT_SUPPORTED。鍵でないハンドル、受けない旗、仕上げていない鍵、合わない種類は失敗 @test(sake::guests ncryptkey::the_default_host_matches_windows) @test(private_parts_are_never_written)
    #[must_use]
    pub fn export(&self, handle: u32, Export { kind, room, flags }: Export) -> Option<Output> {
        let Some(slot) = self.live.get(&handle) else { return Some(refused(INVALID_HANDLE, None)) };
        if flags & !SILENT != 0 {
            return Some(refused(BAD_FLAGS, Some(0)));
        }
        let Some(kind) = kind else { return Some(refused(INVALID_PARAMETER, None)) };
        let Slot::Ready(key) = slot else { return Some(refused(BAD_KEY_STATE, Some(0))) };
        let kind = blob_type(kind);
        match (key.public().algorithm(), kind) {
            (Algorithm::Rsa, BlobType::RsaPrivate | BlobType::RsaFull) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::EccPrivate) => {
                if self.settings.get(&handle).is_none_or(|settings| !settings.exports_private()) {
                    return Some(refused(NOT_SUPPORTED, Some(0)));
                }
                // 秘密の部分の無い鍵の秘密の並びは測っていない。
                key.secret.as_ref()?;
                let output = key.export(kind, room)?;
                Some(Output { status: security(output.status), ..output })
            }
            (Algorithm::Rsa, BlobType::RsaPublic | BlobType::Public) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::EccPublic | BlobType::Public) => {
                let output = key.export(kind, room)?;
                Some(Output { status: security(output.status), ..output })
            }
            (Algorithm::Rsa, BlobType::EccPublic) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::RsaPublic) => Some(refused(BAD_TYPE, Some(0))),
            (_, BlobType::Other) => Some(refused(INVALID_PARAMETER, Some(0))),
            (_, BlobType::Private) | (Algorithm::Rsa, BlobType::EccPrivate) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::RsaPrivate | BlobType::RsaFull) => None,
        }
    }

    /// 署名か確かめの padding info を読む形。鍵が RSA で旗が形を言うときだけ読む。
    ///
    /// # 契約
    /// - 後: 仕上げた RSA の鍵と PKCS1 か PSS の旗は、その形。他は読まない @test(the_info_is_read_only_for_a_ready_rsa_key)
    #[must_use]
    pub fn info_form(&self, Flagged { handle, flags }: Flagged) -> InfoForm {
        match self.live.get(&handle) {
            // 旗 0 は NTE_BAD_FLAGS なので読まない。
            Some(Slot::Ready(key)) if key.public().algorithm() == Algorithm::Rsa && flags & !SILENT != 0 => key.public().pad_flags(flags & !SILENT).info_form(),
            _ => InfoForm::Unread,
        }
    }

    /// 署名に乱数の種が要るか (仕上げた、秘密の部分を持つ鍵)。
    ///
    /// # 契約
    /// - 後: 秘密の部分を持つ使える鍵だけ真 @test(keys_match_a_set_model)
    #[must_use]
    pub fn signs(&self, handle: u32) -> bool {
        matches!(self.live.get(&handle), Some(Slot::Ready(Key { secret: Some(_), .. })))
    }

    /// `NCryptSignHash` の答え。`seed` は楕円曲線と PSS の乱数の種。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方 ([`Key::sign`] が拒むものと、秘密の部分の無い楕円曲線の鍵) は `None`
    /// - 後: 署名か、鍵・旗・詰め方の失敗 @test(sake::guests ncryptkey::the_default_host_matches_windows) @test(a_finalized_key_signs_what_it_verifies)
    #[must_use]
    pub fn sign(&self, handle: u32, Signing { padding, flags, hash, room }: Signing, seed: [u8; 32]) -> Option<Answer> {
        let answer = |output, on_key| Some(Answer { output, on_key });
        let Some(slot) = self.live.get(&handle) else { return answer(refused(INVALID_HANDLE, None), false) };
        let key = match slot {
            Slot::Unfinished(started) => return answer(refused(security(started.sign_refusal()), Some(0)), true),
            Slot::Ready(key) => key,
        };
        let flags = flags & !SILENT;
        let flags = match key.public().algorithm() {
            Algorithm::Rsa => match flags {
                0 => return answer(refused(BAD_FLAGS, None), true),
                PKCS1 | PSS if key.secret.is_none() => return answer(refused(NO_KEY, Some(0)), true),
                PKCS1 | PSS => flags,
                _ => return answer(refused(BAD_FLAGS, Some(0)), true),
            },
            Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => match flags {
                0 | PKCS1 | PSS => {
                    if key.secret.is_none() {
                        // 公開だけの署名の鍵は測っていない。
                        return matches!(key.public().algorithm(), Algorithm::Ecdh { .. }).then(|| Answer { output: refused(NO_KEY, Some(0)), on_key: true });
                    }
                    if padding != Padding::None {
                        return (flags == PKCS1).then(|| Answer { output: refused(INVALID_PARAMETER, Some(0)), on_key: true });
                    }
                    0
                }
                _ => return answer(refused(BAD_FLAGS, Some(0)), true),
            },
        };
        if !self.settings.get(&handle).is_none_or(Settings::may_sign) {
            key.secret.as_ref()?;
            return answer(refused(NO_PERMISSION, Some(0)), true);
        }
        let output = key.sign(padding, key.public().pad_flags(flags), hash, room, seed)?;
        answer(Output { status: security(output.status), ..output }, true)
    }

    /// `NCryptVerifySignature` の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方 ([`crate::PublicKey::verify`] が拒むものと、padding info の有る楕円曲線の鍵) は `None`
    /// - 後: 署名が合えば 0、合わなければ NTE_BAD_SIGNATURE、鍵・旗・長さの失敗 @test(sake::guests ncryptkey::the_default_host_matches_windows) @test(a_finalized_key_signs_what_it_verifies)
    #[must_use]
    pub fn verify(&self, handle: u32, Verification { padding, flags, hash, signature }: Verification) -> Option<u32> {
        let Some(Slot::Ready(key)) = self.live.get(&handle) else { return Some(INVALID_HANDLE) };
        let public = key.public();
        let flags = flags & !SILENT;
        let flags = match public.algorithm() {
            Algorithm::Rsa if flags == PKCS1 || flags == PSS => flags,
            Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } if matches!(flags, 0 | PKCS1 | PSS) => {
                (padding == Padding::None).then_some(())?;
                0
            }
            Algorithm::Rsa | Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => return Some(BAD_FLAGS),
        };
        public.verify(padding, public.pad_flags(flags), hash, signature).map(security)
    }
}
