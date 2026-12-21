//! 開いたキーのハンドルの権利 (RegOpenKeyExA・RegCreateKeyExA などの access)。
//!
//! 権利の無いハンドルで値を書くと ERROR_ACCESS_DENIED になる (guest/regw.golden の set.readonly)。他の権利の無い使い方は
//! Windows で測っていないので、呼ぶ側が扱わない使い方で止める。

/// KEY_QUERY_VALUE
const QUERY_VALUE: u32 = 0x0001;
/// KEY_SET_VALUE
const SET_VALUE: u32 = 0x0002;
/// KEY_ENUMERATE_SUB_KEYS
const ENUMERATE_SUB_KEYS: u32 = 0x0008;
/// MAXIMUM_ALLOWED (RegOpenKeyA と RegCreateKeyW の開き方でもある)
pub(super) const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
/// GENERIC_ALL
const GENERIC_ALL: u32 = 0x1000_0000;
/// GENERIC_WRITE (KEY_WRITE になる)
const GENERIC_WRITE: u32 = 0x4000_0000;
/// GENERIC_READ (KEY_READ になる)
const GENERIC_READ: u32 = 0x8000_0000;

/// ハンドルの権利のうち、sake が確かめるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRights {
    query: bool,
    set: bool,
    enumerate: bool,
}

impl KeyRights {
    /// 全ての権利 (予め決まったキー)。
    pub(super) const ALL: KeyRights = KeyRights { query: true, set: true, enumerate: true };

    /// `access` で開いたハンドルの権利。
    ///
    /// # 契約
    /// - 後: 個別の権利・総称の権利 (GENERIC_READ は値を読むのと子を並べるの、GENERIC_WRITE は値を書くの)・GENERIC_ALL・MAXIMUM_ALLOWED のどれかで許したもの @kani(registry_key_rights) @test(sake::guests regw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> KeyRights)]
    pub(super) const fn of(access: u32) -> KeyRights {
        const EVERY: u32 = GENERIC_ALL | MAXIMUM_ALLOWED;
        KeyRights {
            query: access & (QUERY_VALUE | GENERIC_READ | EVERY) != 0,
            set: access & (SET_VALUE | GENERIC_WRITE | EVERY) != 0,
            enumerate: access & (ENUMERATE_SUB_KEYS | GENERIC_READ | EVERY) != 0,
        }
    }

    /// 値を読めるか。
    ///
    /// # 契約
    /// - 後: KEY_QUERY_VALUE の権利 @kani(registry_key_rights)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(KeyRights) -> bool)]
    pub(super) const fn query(self) -> bool {
        self.query
    }

    /// 値を書けるか。
    ///
    /// # 契約
    /// - 後: KEY_SET_VALUE の権利 @kani(registry_key_rights)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(KeyRights) -> bool)]
    pub(super) const fn set(self) -> bool {
        self.set
    }

    /// 子のキーを並べられるか。
    ///
    /// # 契約
    /// - 後: KEY_ENUMERATE_SUB_KEYS の権利 @kani(registry_key_rights)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(KeyRights) -> bool)]
    pub(super) const fn enumerate(self) -> bool {
        self.enumerate
    }
}
