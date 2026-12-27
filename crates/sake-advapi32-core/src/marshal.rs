//! 資格情報を `@@` で始まる名前に直す計算 (CredMarshalCredential・CredUnmarshalCredential)。
//!
//! 名前は `@@`、種類を表す 1 文字、中身。中身は 64 文字の並びで、下位のビットから 6 ビットずつ 1 文字にする。大きさの要る
//! 種類は 4 バイトの大きさを先に直す。BinaryBlob (3) と BinaryBlobForSystem (5) は、種類の文字の後に決まった 5 文字を置く
//! (guest/credmarshal.golden の blob.*・kind.5)。

#[cfg(test)]
mod tests;

/// 中身の 6 ビットを表す文字。
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789#-";
/// BinaryBlob の種類の文字の後の印。
const BLOB_MARK: [u8; 5] = [0x07, 0x08, 0x0C, 0x0A, 0x0D];
/// BinaryBlobForSystem の種類の文字の後の印。
const SYSTEM_MARK: [u8; 5] = [0x08, 0x07, 0x0C, 0x0A, 0x0D];
/// 4 バイトの大きさを直した文字の数。
const SIZE_CHARS: usize = 6;

/// 資格情報の種類 (CRED_MARSHAL_TYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// CertCredential (1)。
    Cert,
    /// UsernameTargetCredential (2)。
    UsernameTarget,
    /// BinaryBlobCredential (3)。
    BinaryBlob,
    /// UsernameForPackedCredentials (4)。
    PackedUsername,
    /// BinaryBlobForSystem (5)。
    SystemBlob,
}

impl Kind {
    /// 番号の種類。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 の他は `None` @test(every_credential_reads_back) @test(sake::guests credmarshal::the_default_host_matches_windows)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::Cert),
            2 => Some(Self::UsernameTarget),
            3 => Some(Self::BinaryBlob),
            4 => Some(Self::PackedUsername),
            5 => Some(Self::SystemBlob),
            _ => None,
        }
    }
}

/// 名前に直す資格情報。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Credential {
    /// 証明書の SHA-1 の値。
    Cert([u8; 20]),
    /// 利用者の名前 (空でない UTF-16)。
    UsernameTarget(Vec<u16>),
    /// バイトの並び。
    BinaryBlob(Vec<u8>),
    /// 詰めた資格情報の利用者の名前 (空でない UTF-16)。
    PackedUsername(Vec<u16>),
    /// システムのためのバイトの並び。
    SystemBlob(Vec<u8>),
}

/// `bytes` を下位のビットから 6 ビットずつの文字にして `out` に足す。
fn encode(out: &mut Vec<u8>, bytes: &[u8]) {
    let (mut held, mut bits) = (0_u32, 0_u32);
    let mut push = |value: u32| out.extend(ALPHABET.get(usize::from(value.to_le_bytes()[0] & 63)));
    for &byte in bytes {
        held |= u32::from(byte) << bits;
        bits = bits.saturating_add(8);
        while bits >= 6 {
            push(held);
            held >>= 6;
            bits = bits.saturating_sub(6);
        }
    }
    if bits > 0 {
        push(held);
    }
}

/// 単位 `unit` の表す 6 ビット。
fn value_of(unit: u16) -> Option<u8> {
    let at = ALPHABET.iter().position(|&letter| u16::from(letter) == unit)?;
    u8::try_from(at).ok()
}

/// `count` バイトを直した文字の数。
const fn chars_for(count: usize) -> usize {
    count.saturating_mul(8).div_ceil(6)
}

/// ちょうど `count` バイトを直した文字 `text` を戻す。最後の文字の余るビットは見ない。
fn decode(text: &[u16], count: usize) -> Option<Vec<u8>> {
    if text.len() != chars_for(count) {
        return None;
    }
    let mut bytes = Vec::with_capacity(count);
    let (mut held, mut bits) = (0_u32, 0_u32);
    for &unit in text {
        held |= u32::from(value_of(unit)?) << bits;
        bits = bits.saturating_add(6);
        if bits >= 8 && bytes.len() < count {
            bytes.push(held.to_le_bytes()[0]);
            held >>= 8;
            bits = bits.saturating_sub(8);
        }
    }
    Some(bytes)
}

/// 大きさを先に置いた中身を戻す。大きさが 0 なら `None`。
fn decode_sized(text: &[u16]) -> Option<Vec<u8>> {
    let (size, rest) = text.split_at_checked(SIZE_CHARS)?;
    let size = <[u8; 4]>::try_from(decode(size, 4)?).ok()?;
    let count = usize::try_from(u32::from_le_bytes(size)).ok()?;
    // 大きさは、残りの文字の表せる数を超えれば `decode` の長さの確かめで落ちる。
    if count == 0 || count > rest.len() { None } else { decode(rest, count) }
}

/// 利用者の名前を戻す。
fn decode_name(text: &[u16]) -> Option<Vec<u16>> {
    let bytes = decode_sized(text)?;
    let (pairs, odd) = bytes.as_chunks::<2>();
    odd.is_empty().then(|| pairs.iter().map(|&pair| u16::from_le_bytes(pair)).collect())
}

/// 印 `mark` の後の中身。
fn after_mark(text: &[u16], mark: [u8; 5]) -> Option<&[u16]> {
    let (head, rest) = text.split_at_checked(mark.len())?;
    head.iter().copied().eq(mark.iter().map(|&byte| u16::from(byte))).then_some(rest)
}

impl Credential {
    /// 名前 (ASCII)。
    ///
    /// # 契約
    /// - 後: `@@`、種類の文字、中身 @test(every_credential_reads_back) @test(measured_names) @test(sake::guests credmarshal::the_default_host_matches_windows)
    #[must_use]
    pub fn marshal(&self) -> Vec<u8> {
        let mut name = b"@@".to_vec();
        let mut sized = |letter: u8, mark: &[u8], bytes: &[u8]| {
            name.push(letter);
            name.extend_from_slice(mark);
            // 大きさはゲストの渡す 32 ビットの値か、読める名前の長さなので、4 バイトに収まる。
            let [a, b, c, d, ..] = bytes.len().to_le_bytes();
            encode(&mut name, &[a, b, c, d]);
            encode(&mut name, bytes);
        };
        let wide = |units: &[u16]| units.iter().flat_map(|unit| unit.to_le_bytes()).collect::<Vec<u8>>();
        match self {
            Self::Cert(hash) => {
                name.push(b'B');
                encode(&mut name, hash);
            }
            Self::UsernameTarget(user) => sized(b'C', &[], &wide(user)),
            Self::BinaryBlob(bytes) => sized(b'D', &BLOB_MARK, bytes),
            Self::PackedUsername(user) => sized(b'E', &[], &wide(user)),
            Self::SystemBlob(bytes) => sized(b'F', &SYSTEM_MARK, bytes),
        }
        name
    }
}

/// CERT_CREDENTIAL_INFO の大きさ (cbSize と SHA-1 の値)。
pub const CERT_SIZE: u32 = 24;

impl Credential {
    /// 資格情報の構造体 (CERT_CREDENTIAL_INFO など) の先頭の欄の大きさと、後ろに続くバイト。
    fn parts(&self, wide_pointer: bool) -> (usize, Vec<u8>) {
        let (name_head, blob_head) = if wide_pointer { (8, 16) } else { (4, 8) };
        let wide = |user: &[u16]| user.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect();
        match self {
            Self::Cert(hash) => (4, hash.to_vec()),
            Self::UsernameTarget(user) | Self::PackedUsername(user) => (name_head, wide(user)),
            Self::BinaryBlob(bytes) | Self::SystemBlob(bytes) => (blob_head, bytes.clone()),
        }
    }

    /// 構造体全体の大きさ。
    ///
    /// # 契約
    /// - 後: [`Credential::stored`] の長さ @test(a_stored_credential_points_at_its_own_bytes)
    #[must_use]
    pub fn stored_length(&self, wide: bool) -> usize {
        let (head, body) = self.parts(wide);
        head.saturating_add(body.len())
    }

    /// 番地 `at` に置く構造体。欄の後に中身が続き、番地の欄はその中身を指す。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットを超えれば `None`
    /// - 後: 証明書は大きさと値、利用者の名前は名前の番地と名前、バイトの並びは大きさと番地と中身 @test(a_stored_credential_points_at_its_own_bytes) @test(sake::guests credmarshal::the_default_host_matches_windows)
    #[must_use]
    pub fn stored(&self, at: u32, wide: bool) -> Option<Vec<u8>> {
        let (head, body) = self.parts(wide);
        let inner = at.wrapping_add(u32::try_from(head).ok()?);
        let pointer = if wide { u64::from(inner).to_le_bytes().to_vec() } else { inner.to_le_bytes().to_vec() };
        let mut bytes = match self {
            Self::Cert(_) => CERT_SIZE.to_le_bytes().to_vec(),
            Self::UsernameTarget(_) | Self::PackedUsername(_) => pointer,
            Self::BinaryBlob(blob) | Self::SystemBlob(blob) => {
                let mut size = u32::try_from(blob.len()).ok()?.to_le_bytes().to_vec();
                if wide {
                    size.extend([0; 4]);
                }
                [size, pointer].concat()
            }
        };
        bytes.extend(body);
        Some(bytes)
    }
}

/// CredGetSessionTypes の答えの項目の数。これより後の項目は 0。
const TYPES: u32 = 7;
/// CRED_PERSIST_ENTERPRISE。
const ENTERPRISE: u8 = 3;
/// CredGetSessionTypes の答えを一度に書く項目の数。
const AT_ONCE: u32 = 1024;

/// ゲストの配列の先頭の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Array(pub u32);

/// CredGetSessionTypes の答えの、ひと区切りの書くバイト。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Persists {
    /// 書く番地。
    pub at: u32,
    /// 項目 (32 ビット) の並び。
    pub bytes: Vec<u8>,
}

/// `count` 個の項目を、書く順の区切りにしたもの。区切りは大きさがゲストの渡す値でも使うメモリが増えないため。
///
/// # 契約
/// - 後: 種類 0 と 7 以上は 0、1 から 6 は CRED_PERSIST_ENTERPRISE @test(session_types_cover_the_count) @test(sake::guests credmarshal::the_default_host_matches_windows)
pub fn session_types(count: u32, Array(into): Array) -> impl Iterator<Item = Persists> {
    (0..count.div_ceil(AT_ONCE)).map(move |chunk| {
        let first = chunk.saturating_mul(AT_ONCE);
        let end = count.min(first.saturating_add(AT_ONCE));
        let bytes = (first..end).flat_map(|kind| [if kind > 0 && kind < TYPES { ENTERPRISE } else { 0 }, 0, 0, 0]).collect();
        Persists { at: into.wrapping_add(first.wrapping_mul(4)), bytes }
    })
}

/// 名前を読んだ答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    /// 種類の文字の値。`@@` で始まり、次が 64 文字のどれかのときだけ (中身が読めなくても、種類に無い値でも)。
    pub kind: Option<u32>,
    /// 読めた資格情報。
    pub credential: Option<Credential>,
}

/// 名前 `name` を読む。
///
/// # 契約
/// - 後: 種類の文字の値と、中身が種類の形どおりなら資格情報。BinaryBlob (3) の名前は Windows が読まない (guest/credmarshal.golden の u.blobmark) @test(every_credential_reads_back) @test(measured_names) @test(sake::guests credmarshal::the_default_host_matches_windows)
#[must_use]
pub fn unmarshal(name: &[u16]) -> Read {
    let Some((&[at, again, letter], rest)) = name.split_first_chunk::<3>() else {
        return Read { kind: None, credential: None };
    };
    let value = (at == u16::from(b'@') && again == u16::from(b'@')).then(|| value_of(letter)).flatten();
    let kind = value.map(u32::from);
    let credential = kind.and_then(Kind::from_number).and_then(|kind| match kind {
        Kind::Cert => <[u8; 20]>::try_from(decode(rest, 20)?).ok().map(Credential::Cert),
        Kind::UsernameTarget => decode_name(rest).map(Credential::UsernameTarget),
        Kind::PackedUsername => decode_name(rest).map(Credential::PackedUsername),
        Kind::SystemBlob => after_mark(rest, SYSTEM_MARK).and_then(decode_sized).map(Credential::SystemBlob),
        Kind::BinaryBlob => None,
    });
    Read { kind, credential }
}
