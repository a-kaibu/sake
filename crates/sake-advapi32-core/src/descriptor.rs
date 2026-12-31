//! セキュリティ記述子の頭の読み書き。
//!
//! 記述子は 20 バイトの頭 (版・0・制御の旗・所有者・組・システムの一覧・許可の一覧) で、欄は番地か、自分に続く形 (SE_SELF_RELATIVE)
//! なら記述子の先頭からの距離。ゲストのメモリの読み書きは [`calls`] と [`measure`] が行う。

pub mod calls;
pub mod measure;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 記述子の版 (SECURITY_DESCRIPTOR_REVISION)。
pub const REVISION: u8 = 1;
/// SE_SELF_RELATIVE。
const SELF_RELATIVE: u16 = 0x8000;
/// 頭の大きさ。
const HEAD: u32 = 20;
/// x64 の番地で指す形の頭の大きさ。
const WIDE_HEAD: u32 = 40;

/// 記述子の番地。欄の値と取り違えないための型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At(pub u32);

/// SID の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Principal {
    /// 所有者。
    Owner,
    /// 組。
    Group,
}

impl Principal {
    /// SID を既定から取ったの旗 (SE_OWNER_DEFAULTED・SE_GROUP_DEFAULTED)。
    const fn defaulted(self) -> u16 {
        match self {
            Principal::Owner => 0x0001,
            Principal::Group => 0x0002,
        }
    }
}

/// 一覧の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// 許可の一覧。
    Dacl,
    /// システムの一覧。
    Sacl,
}

impl List {
    /// 一覧があるの旗 (SE_DACL_PRESENT・SE_SACL_PRESENT)。
    ///
    const fn present(self) -> u16 {
        match self {
            List::Dacl => 0x0004,
            List::Sacl => 0x0010,
        }
    }

    /// 一覧を既定から取ったの旗 (SE_DACL_DEFAULTED・SE_SACL_DEFAULTED)。
    ///
    const fn defaulted(self) -> u16 {
        match self {
            List::Dacl => 0x0008,
            List::Sacl => 0x0020,
        }
    }
}

/// 記述子の頭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// 版。
    pub revision: u8,
    /// 版の後の 1 バイト (資源の管理者の旗。読み書きで変えない)。
    pub extra: u8,
    /// 制御の旗。
    pub control: u16,
    /// 所有者の SID。
    pub owner: u32,
    /// 組の SID。
    pub group: u32,
    /// システムの一覧。
    pub sacl: u32,
    /// 許可の一覧。
    pub dacl: u32,
}

impl Head {
    /// 版の他が全て 0 の頭 (InitializeSecurityDescriptor の書く値)。
    pub const EMPTY: Head = Head { revision: REVISION, extra: 0, control: 0, owner: 0, group: 0, sacl: 0, dacl: 0 };

    /// 20 バイトの頭を読む。
    ///
    /// # 契約
    /// - 後: 欄ごとの値 @kani(descriptor_heads) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn read(bytes: [u8; 20]) -> Head {
        let [revision, extra, c0, c1, o0, o1, o2, o3, g0, g1, g2, g3, s0, s1, s2, s3, d0, d1, d2, d3] = bytes;
        Head {
            revision,
            extra,
            control: u16::from_le_bytes([c0, c1]),
            owner: u32::from_le_bytes([o0, o1, o2, o3]),
            group: u32::from_le_bytes([g0, g1, g2, g3]),
            sacl: u32::from_le_bytes([s0, s1, s2, s3]),
            dacl: u32::from_le_bytes([d0, d1, d2, d3]),
        }
    }

    /// 頭の 20 バイト。
    ///
    /// # 契約
    /// - 後: [`Head::read`] で元に戻るバイト @kani(descriptor_heads) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn bytes(self) -> [u8; 20] {
        let [c0, c1] = self.control.to_le_bytes();
        let [o0, o1, o2, o3] = self.owner.to_le_bytes();
        let [g0, g1, g2, g3] = self.group.to_le_bytes();
        let [s0, s1, s2, s3] = self.sacl.to_le_bytes();
        let [d0, d1, d2, d3] = self.dacl.to_le_bytes();
        [self.revision, self.extra, c0, c1, o0, o1, o2, o3, g0, g1, g2, g3, s0, s1, s2, s3, d0, d1, d2, d3]
    }

    /// x64 の番地で指す形 (40 バイト: 版・0・制御の旗・4 バイトの詰め物・8 バイトの番地 4 つ) の頭を読む。
    ///
    /// # 契約
    /// - 拒む: 4 GiB より先を指す番地 (ゲストの番地の空間に無い) は `None`
    /// - 後: 欄の値 @test(a_wide_head_comes_back_from_its_bytes)
    #[must_use]
    pub fn read_wide(bytes: [u8; 40]) -> Option<Head> {
        let mut fields = bytes.as_chunks::<8>().0.iter().copied();
        let [revision, extra, c0, c1, ..] = fields.next()?;
        let mut next = || u32::try_from(u64::from_le_bytes(fields.next()?)).ok();
        Some(Head { revision, extra, control: u16::from_le_bytes([c0, c1]), owner: next()?, group: next()?, sacl: next()?, dacl: next()? })
    }

    /// x64 の番地で指す形の 40 バイト (詰め物は 0)。
    ///
    /// # 契約
    /// - 後: [`Head::read_wide`] で同じ頭に戻る @test(a_wide_head_comes_back_from_its_bytes)
    #[must_use]
    pub fn bytes_wide(self) -> [u8; 40] {
        let [c0, c1] = self.control.to_le_bytes();
        let mut bytes = [0; 40];
        let pointer = |value: u32| u64::from(value).to_le_bytes();
        let fields = [[self.revision, self.extra, c0, c1, 0, 0, 0, 0], pointer(self.owner), pointer(self.group), pointer(self.sacl), pointer(self.dacl)];
        for (place, field) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(fields) {
            *place = field;
        }
        bytes
    }

    /// 欄が自分に続く形 (SE_SELF_RELATIVE) か。
    ///
    /// # 契約
    /// - 後: 旗の有無 @kani(descriptor_fields) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn relative(&self) -> bool {
        self.control & SELF_RELATIVE != 0
    }

    /// 欄の値 `field` の指す番地。
    const fn target(&self, at: At, field: u32) -> u32 {
        if field == 0 || !self.relative() { field } else { at.0.wrapping_add(field) }
    }

    /// SID の欄の指す番地 (NULL は 0)。
    ///
    /// # 契約
    /// - 後: 0 は 0。自分に続く形なら `at` からの距離、他は番地そのもの @kani(descriptor_principals) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn principal(&self, at: At, principal: Principal) -> u32 {
        self.target(
            at,
            match principal {
                Principal::Owner => self.owner,
                Principal::Group => self.group,
            },
        )
    }

    /// SID を既定から取ったか。
    ///
    /// # 契約
    /// - 後: 欄の旗の有無 @kani(descriptor_principals) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn principal_defaulted(&self, principal: Principal) -> bool {
        self.control & principal.defaulted() != 0
    }

    /// SID の欄を置いた頭。
    ///
    /// # 契約
    /// - 後: 欄を書き、既定の旗を `defaulted` にする。他は変えない @kani(descriptor_principals) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn with_principal(self, principal: Principal, sid: u32, defaulted: bool) -> Head {
        let head = Head { control: marked(self.control, principal.defaulted(), defaulted), ..self };
        match principal {
            Principal::Owner => Head { owner: sid, ..head },
            Principal::Group => Head { group: sid, ..head },
        }
    }

    /// 一覧を既定から取ったか。
    ///
    /// # 契約
    /// - 後: 欄の旗の有無 @kani(descriptor_fields) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn list_defaulted(&self, list: List) -> bool {
        self.control & list.defaulted() != 0
    }

    /// 一覧 `list` の指す番地 (無ければ `None`、NULL の一覧は 0)。
    ///
    /// # 契約
    /// - 拒む: 一覧があるの旗が無ければ `None`
    /// - 後: 0 は 0。自分に続く形なら `at` からの距離、他は番地そのもの @kani(descriptor_fields) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn list(&self, at: At, list: List) -> Option<u32> {
        if self.control & list.present() == 0 {
            return None;
        }
        Some(self.target(
            at,
            match list {
                List::Dacl => self.dacl,
                List::Sacl => self.sacl,
            },
        ))
    }

    /// 一覧 `list` を置いた頭。`acl` が `None` なら一覧が無い。
    ///
    /// # 契約
    /// - 後: 無いなら一覧があるの旗だけを消し、欄と既定の旗は残す。あれば旗を立てて欄を書き、既定の旗を `defaulted` にする @kani(descriptor_fields) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn with_list(self, list: List, acl: Option<u32>, defaulted: bool) -> Head {
        let Some(acl) = acl else { return Head { control: self.control & !list.present(), ..self } };
        let head = Head { control: marked(self.control | list.present(), list.defaulted(), defaulted), ..self };
        match list {
            List::Dacl => Head { dacl: acl, ..head },
            List::Sacl => Head { sacl: acl, ..head },
        }
    }
}

/// 旗 `control` の `bit` を `on` にした値。
const fn marked(control: u16, bit: u16, on: bool) -> u16 {
    if on { control | bit } else { control & !bit }
}

/// 自分に続く形にした記述子の長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Length(pub u32);

impl Length {
    /// 頭だけの長さ。
    pub const HEAD: Length = Length(HEAD);
    /// x64 の番地で指す形の記述子の頭の長さ。
    pub const WIDE_HEAD: Length = Length(WIDE_HEAD);

    /// 4 の倍数に切り上げた `size` を足した長さ。
    ///
    /// # 契約
    /// - 後: 4 の倍数に切り上げた大きさとの和 @kani(descriptor_lengths) @test(sake::guests acls::the_default_host_matches_windows)
    #[must_use]
    pub const fn holding(self, size: u32) -> Length {
        Length(self.0.saturating_add(size.saturating_add(3) & !3))
    }
}
