//! PlaySound の指定の読み方と、音の別名の番号。

use sake_save::Save;

/// SND_ASYNC。
const ASYNC: u32 = 0x0000_0001;
/// SND_NODEFAULT。
const NODEFAULT: u32 = 0x0000_0002;
/// SND_MEMORY。
const MEMORY: u32 = 0x0000_0004;
/// SND_LOOP。
const LOOP: u32 = 0x0000_0008;
/// SND_NOSTOP。
const NOSTOP: u32 = 0x0000_0010;
/// SND_APPLICATION。
const APPLICATION: u32 = 0x0000_0080;
/// SND_ALIAS。
const ALIAS: u32 = 0x0001_0000;
/// SND_FILENAME。
const FILENAME: u32 = 0x0002_0000;
/// SND_RESOURCE の SND_MEMORY でないビット。
const RESOURCE_ONLY: u32 = 0x0004_0000;
/// SND_ALIAS_ID の SND_ALIAS でないビット。
const ID_ONLY: u32 = 0x0010_0000;
/// SDK の定める指定の全て (SND_SYNC・SND_PURGE・SND_NOWAIT・SND_SENTRY・SND_RING・SND_SYSTEM を含む)。
const KNOWN: u32 = 0x003F_20DF;

/// 音の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// SND_RESOURCE: モジュールの "WAVE" の資源。
    Resource,
    /// SND_MEMORY: メモリの上の WAVE。
    Memory,
    /// SND_ALIAS_ID: 別名の番号。
    AliasId,
    /// SND_FILENAME: ファイルの名前だけ。
    File,
    /// 登録の別名を引き、無ければファイルの名前 (指定の無いときと SND_ALIAS)。
    Alias,
}

/// 受け付けた指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Flags(u32);

impl Flags {
    /// 指定を読む。
    ///
    /// # 契約
    /// - 拒む: SDK に無いビットがあれば `None`
    /// - 後: 受け付けた指定 @test(unknown_bits_are_refused)
    #[must_use]
    pub const fn read(bits: u32) -> Option<Flags> {
        if bits & !KNOWN == 0 { Some(Flags(bits)) } else { None }
    }

    /// 呼んだ側を待たせない。
    #[must_use]
    pub const fn nonblocking(self) -> bool {
        self.0 & ASYNC != 0
    }

    /// 既定の音を鳴らさない。
    #[must_use]
    pub const fn no_default(self) -> bool {
        self.0 & NODEFAULT != 0
    }

    /// 鳴り終わったら初めから鳴らし直す (SND_ASYNC の無い SND_LOOP は一度だけ鳴らす)。
    #[must_use]
    pub const fn looping(self) -> bool {
        self.0 & LOOP != 0 && self.nonblocking()
    }

    /// 鳴っている音があれば何もしない。
    #[must_use]
    pub const fn no_stop(self) -> bool {
        self.0 & NOSTOP != 0
    }

    /// 実行ファイルの登録を先に引く。
    #[must_use]
    pub const fn application(self) -> bool {
        self.0 & APPLICATION != 0
    }

    /// 音の指し方。
    ///
    /// # 契約
    /// - 後: 資源・メモリ・別名の番号・ファイル・別名の順に、指定のあるもの @test(the_source_follows_the_flags)
    #[must_use]
    pub const fn source(self) -> Source {
        if self.0 & RESOURCE_ONLY != 0 {
            Source::Resource
        } else if self.0 & MEMORY != 0 {
            Source::Memory
        } else if self.0 & ID_ONLY != 0 {
            Source::AliasId
        } else if self.0 & FILENAME != 0 && self.0 & ALIAS == 0 {
            Source::File
        } else {
            Source::Alias
        }
    }
}

/// 別名の番号 (`sndAlias` の二文字) の指す別名。
///
/// # 契約
/// - 拒む: SDK の定めていない番号なら `None`
/// - 後: 別名 @test(the_system_aliases_have_numbers)
#[must_use]
pub const fn alias_of(id: u32) -> Option<&'static str> {
    Some(match id.to_le_bytes() {
        [b'S', b'*', 0, 0] => "SystemAsterisk",
        [b'S', b'?', 0, 0] => "SystemQuestion",
        [b'S', b'H', 0, 0] => "SystemHand",
        [b'S', b'E', 0, 0] => "SystemExit",
        [b'S', b'S', 0, 0] => "SystemStart",
        [b'S', b'W', 0, 0] => "SystemWelcome",
        [b'S', b'!', 0, 0] => "SystemExclamation",
        [b'S', b'D', 0, 0] => "SystemDefault",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn unknown_bits_are_refused(bits: u32) {
            prop_assert_eq!(Flags::read(bits).is_some(), bits & !KNOWN == 0);
        }

        #[test]
        fn the_source_follows_the_flags(bits: u32) {
            let Some(flags) = Flags::read(bits & KNOWN) else { return Ok(()) };
            let bits = bits & KNOWN;
            match flags.source() {
                Source::Resource => prop_assert!(bits & RESOURCE_ONLY != 0),
                Source::Memory => prop_assert!(bits & MEMORY != 0),
                Source::AliasId => prop_assert!(bits & ID_ONLY != 0),
                Source::File => prop_assert!(bits & FILENAME != 0),
                Source::Alias => prop_assert!(bits & (RESOURCE_ONLY | MEMORY | ID_ONLY) == 0),
            }
            prop_assert!(!flags.looping() || flags.nonblocking());
            prop_assert_eq!(flags.no_default(), bits & NODEFAULT != 0);
            prop_assert_eq!(flags.no_stop(), bits & NOSTOP != 0);
            prop_assert_eq!(flags.application(), bits & APPLICATION != 0);
        }
    }

    proptest! {
        #[test]
        fn a_number_names_one_alias(id: u32) {
            prop_assert!(alias_of(id).is_none_or(|alias| alias.starts_with("System") && id & 0xFFFF == id));
        }
    }

    #[test]
    fn the_system_aliases_have_numbers() {
        assert_eq!(alias_of(0x2A53), Some("SystemAsterisk"));
        assert_eq!(alias_of(0x5A5A), None);
    }
}
