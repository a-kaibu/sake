//! 資格情報を指す鍵 (名前空間・属性・名前) と、置き場のファイル名。
//!
//! Windows は TargetName を鍵に分けて持つ。`名前空間:属性=名前` と書いた名前はそのとおりに、ほかは種類ごとの名前空間
//! (汎用は `LegacyGeneric`、domain のパスワードと証明書は `Domain`、domain の見えるパスワードは `\` があればその前) と属性
//! `target` に分ける (guest/credorder.golden)。
//!
//! 残る資格情報の置き場のファイル名は、名前空間・属性の番号・名前・種類をつないだ MD5 である。この作り方は、こた の指示で
//! Windows の lsasrv.dll をクリーンルーム式に解析して得て、CI の windows-2025 で測ったファイル名と列挙の並びで確かめた
//! (docs/measured/advapi32.md)。

use md5::{Digest, Md5};
use sake_num::{Absent, OrAbsent};

use super::Kind;
use super::names::{cut, fold};

/// 属性の名前。添字が番号。
const ATTRIBUTES: [&str; 9] =
    ["target", "name", "batch", "interactive", "service", "network", "networkcleartext", "remoteinteractive", "cachedinteractive"];

/// 属性 `name` の番号 (書き込みを受けない)。
pub(super) const NAME_ATTRIBUTE: usize = 1;

/// `名前空間:属性=名前` の名前空間の長さの上限。
const MOST_NAMESPACE: usize = 255;

/// UTF-16 の単位の並び。
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 資格情報を指す鍵。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    /// 名前空間 (書いたとおりの大文字と小文字)。
    pub namespace: Vec<u16>,
    /// 属性の番号。
    pub attribute: usize,
    /// 名前 (書いたとおりの大文字と小文字)。
    pub name: Vec<u16>,
}

/// `名前空間:属性=名前` の形の名前を分ける。最初の `:` と、その後の最初の `=` の間が属性の名前でなければ `None`。
///
/// # 契約
/// - 後: 属性の名前は大文字と小文字を区別しない @test(full_names_split_back_into_their_keys)
#[must_use]
pub fn explicit(target: &[u16]) -> Option<Key> {
    let (namespace, rest) = cut(target, u16::from(b':'))?;
    let (word, name) = cut(rest, u16::from(b'='))?;
    let word = fold(word);
    for (attribute, known) in ATTRIBUTES.iter().enumerate() {
        if fold(&wide(known)) == word {
            return Some(Key { namespace: namespace.to_vec(), attribute, name: name.to_vec() });
        }
    }
    None
}

/// 種類 `kind` の、前置きの無い名前の名前空間。
#[must_use]
pub const fn namespace_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Generic | Kind::DomainVisible | Kind::GenericCertificate => "LegacyGeneric",
        Kind::DomainPassword | Kind::DomainCertificate => "Domain",
    }
}

impl Key {
    /// 種類 `kind` の TargetName の鍵。
    ///
    /// # 契約
    /// - 拒む: 名前空間が空か [`MOST_NAMESPACE`] を超える、名前が空、名前空間が種類に合わなければ `None` @test(namespaces_belong_to_their_kinds)
    #[must_use]
    pub fn parse(kind: Kind, target: &[u16]) -> Option<Self> {
        if let Some(key) = explicit(target) {
            if key.namespace.is_empty() || key.namespace.len() > MOST_NAMESPACE || key.name.is_empty() {
                return None;
            }
            let domain = fold(&key.namespace) == fold(&wide("Domain"));
            let fits = match kind {
                Kind::DomainPassword | Kind::DomainCertificate => domain,
                Kind::Generic | Kind::GenericCertificate => !domain,
                Kind::DomainVisible => false,
            };
            return fits.then_some(key);
        }
        if kind == Kind::DomainVisible
            && let Some((domain, user)) = cut(target, u16::from(b'\\'))
        {
            return (!user.is_empty()).then(|| Self { namespace: domain.to_vec(), attribute: 0, name: user.to_vec() });
        }
        Some(Self::plain(kind, target))
    }

    /// 前置きの無い名前 `name` の鍵。
    fn plain(kind: Kind, name: &[u16]) -> Self {
        Self { namespace: wide(namespace_of(kind)), attribute: 0, name: name.to_vec() }
    }

    /// 置き場にある名前 `target` の鍵。分けられない名前 (前の版の保存) は、そのままの名前として扱う。
    #[must_use]
    pub fn stored(kind: Kind, target: &[u16]) -> Self {
        let mut key = Self::parse(kind, target).absent(Absent::NotFound, Self::plain(kind, target));
        // domain のパスワードと証明書は `分野\名前` の分野で引く。
        if kind.is_domain()
            && let Some((head, _)) = cut(&key.name, u16::from(b'\\'))
        {
            key.name = head.to_vec();
        }
        key
    }

    /// 同じ資格情報を指すか (大文字と小文字を区別しない)。
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.attribute == other.attribute && fold(&self.namespace) == fold(&other.namespace) && fold(&self.name) == fold(&other.name)
    }

    /// 種類 `kind` の列挙に前置き無しで出る鍵か。
    #[must_use]
    pub fn is_default(&self, kind: Kind) -> bool {
        self.attribute == 0 && fold(&self.namespace) == fold(&wide(namespace_of(kind)))
    }

    /// `名前空間:属性=名前` の形。
    #[must_use]
    pub fn full(&self) -> Vec<u16> {
        let attribute = match ATTRIBUTES.get(self.attribute) {
            Some(word) => wide(word),
            None => Vec::new(),
        };
        [self.namespace.as_slice(), &[u16::from(b':')], &attribute, &[u16::from(b'=')], &self.name].concat()
    }

    /// 置き場のファイル名の 16 バイト (ファイル名はこの十六進で、並びはこのバイトの順)。
    ///
    /// # 契約
    /// - 後: 名前空間・属性の番号・名前・種類 (domain の見えるパスワードは汎用の 1) をつないだ MD5 @test(file_names_match_windows)
    #[must_use]
    pub fn file_name(&self, kind: Kind) -> [u8; 16] {
        let kind = match kind {
            Kind::DomainVisible => Kind::Generic.number(),
            Kind::Generic | Kind::DomainPassword | Kind::DomainCertificate | Kind::GenericCertificate => kind.number(),
        };
        let mut hash = Md5::new();
        for unit in &self.namespace {
            hash.update(unit.to_le_bytes());
        }
        hash.update(match u32::try_from(self.attribute) {
            Ok(attribute) => attribute.to_le_bytes(),
            Err(_) => [u8::MAX; 4],
        });
        for unit in &self.name {
            hash.update(unit.to_le_bytes());
        }
        hash.update(kind.to_le_bytes());
        hash.finalize().into()
    }
}

#[cfg(test)]
mod tests;
