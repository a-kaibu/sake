//! 鍵の中身を作る・仕上げる・読み込む・書き出す。

use super::named::{EXISTS, Identity, MACHINE, NAME_LIMIT, Named as NamedKey, OVERWRITE, SPECS_MEASURED};
use super::{Answer, BAD_KEY_STATE, BAD_TYPE, Creation, Export, Flagged, Import, Imported, NcryptKeys, SILENT, Slot, refused, security};
use crate::blob::CurveUse;
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER, NOT_SUPPORTED, NULL_REF, SUCCESS};
use crate::{Algorithm, BlobType, Curve, Key, Named, Output, Request, Unfinished, blob_type, stored_algorithm_named, word};

/// 作成が受ける旗。NCRYPT_MACHINE_KEY_FLAG と NCRYPT_OVERWRITE_KEY_FLAG は名前の無い鍵には働かない。
const CREATION_FLAGS: u32 = SILENT | MACHINE | OVERWRITE;

/// NCRYPT_NO_KEY_VALIDATION。
const NO_VALIDATION: u32 = 8;

/// 読み込みが拒む旗。
const BAD_IMPORT_FLAG: u32 = 1;

/// 長さを決めていない RSA の鍵のビット数。
const RSA_BITS: u32 = 1024;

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
}
