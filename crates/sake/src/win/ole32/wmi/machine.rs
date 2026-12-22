//! WMI が答える、sake の機械の名前の空間・クラス・項目。
//!
//! 項目の値は機械ごとに違う。sake の機械は、Windows に入っている汎用の装置の一台の仮想機械で、画面の装置は EnumDisplayDevicesA の
//! 答えと同じ Microsoft Basic Display Adapter。測った機械の値は写さない (規則 machine-ids)。どの項目も空でない文字列で、これは
//! 実機 (guest/wmi.golden) と同じ。

use crate::text::Wide;

/// インスタンスを一つ持つクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Class {
    /// Win32_VideoController。
    VideoController,
    /// Win32_BaseBoard。
    BaseBoard,
    /// Win32_BIOS。
    Bios,
    /// Win32_OperatingSystem。
    OperatingSystem,
    /// Win32_ComputerSystem。
    ComputerSystem,
}

/// クラスの名前。
const CLASSES: [(&str, Class); 5] = [
    ("Win32_VideoController", Class::VideoController),
    ("Win32_BaseBoard", Class::BaseBoard),
    ("Win32_BIOS", Class::Bios),
    ("Win32_OperatingSystem", Class::OperatingSystem),
    ("Win32_ComputerSystem", Class::ComputerSystem),
];

/// この機械の名前の空間の道の前置き。
const THIS_MACHINE: &str = r"\\.\";
/// 名前の空間。
const NAMESPACE: &str = r"root\cimv2";

/// 道 `path` が、この機械の root\cimv2 か。
///
/// # 契約
/// - 後: 前置き `\\.\` が有っても無くても、大文字と小文字を区別せずに root\cimv2 なら真 @test(sake::guests wmi::the_default_host_matches_windows) @test(only_the_measured_names_are_answered)
///
/// 篩型で絞らない: 文字列はどれでも (比べるだけ)
#[flux_rs::spec(fn(&Wide) -> bool)]
pub(super) fn is_namespace(path: &Wide) -> bool {
    path.ascii().is_some_and(|path| {
        let name = path.strip_prefix(THIS_MACHINE.as_bytes()).unwrap_or(&path);
        name.eq_ignore_ascii_case(NAMESPACE.as_bytes())
    })
}

impl Class {
    /// 名前 `name` のクラス。
    ///
    /// # 契約
    /// - 拒む: 表に無い名前は `None` (Windows に在るかは分からない)
    /// - 後: 大文字と小文字を区別せずに同じ名前のクラス @test(sake::guests wmi::the_default_host_matches_windows) @test(only_the_measured_names_are_answered)
    ///
    /// 篩型で絞らない: 文字列はどれでも (比べるだけ)
    #[flux_rs::spec(fn(&Wide) -> Option<Class>)]
    pub(super) fn named(name: &Wide) -> Option<Class> {
        let name = name.ascii()?;
        for (known, class) in CLASSES {
            if name.eq_ignore_ascii_case(known.as_bytes()) {
                return Some(class);
            }
        }
        None
    }

    /// 答えられる項目の名前と値。
    ///
    /// # 契約
    /// - 後: 名前と、空でない値の組 @test(every_value_is_present_and_ascii)
    #[flux_rs::spec(fn(Self) -> &[(&str, &str)])]
    const fn properties(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Class::VideoController => &[("PNPDeviceID", r"ROOT\BASICDISPLAY\0000"), ("DriverVersion", "10.0.26100.1")],
            Class::BaseBoard => &[("SerialNumber", "sake-board-0")],
            Class::Bios => &[("SerialNumber", "sake-bios-0")],
            Class::OperatingSystem => &[("SerialNumber", "00000-00000-00000-AAAAA")],
            Class::ComputerSystem => &[("Manufacturer", "sake"), ("Model", "Virtual Machine")],
        }
    }

    /// 項目 `name` の値。
    ///
    /// # 契約
    /// - 拒む: 表に無い項目は `None` (クラスに在るかは分からない)
    /// - 後: 大文字と小文字を区別せずに同じ名前の項目の値 @test(sake::guests wmi::the_default_host_matches_windows) @test(only_the_measured_names_are_answered)
    ///
    /// 篩型で絞らない: 文字列はどれでも (比べるだけ)
    #[flux_rs::spec(fn(Self, &Wide) -> Option<&str>)]
    pub(super) fn property(self, name: &Wide) -> Option<&'static str> {
        let name = name.ascii()?;
        for (known, value) in self.properties() {
            if name.eq_ignore_ascii_case(known.as_bytes()) {
                return Some(value);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{CLASSES, Class, is_namespace};
    use crate::text::Wide;

    fn wide(text: &str) -> Wide {
        Wide::new(text.encode_utf16().collect())
    }

    /// 測った名前だけに答え、他は分からないと答える。
    #[test]
    fn only_the_measured_names_are_answered() {
        for path in [r"\\.\root\cimv2", r"root\cimv2", r"ROOT\CIMV2"] {
            assert!(is_namespace(&wide(path)), "{path}");
        }
        for path in ["", r"root", r"root\cimv2\", r"\\other\root\cimv2", r"root\wmi"] {
            assert!(!is_namespace(&wide(path)), "{path}");
        }
        assert_eq!(Class::named(&wide("win32_computersystem")), Some(Class::ComputerSystem));
        assert_eq!(Class::named(&wide("Win32_Processor")), None);
        assert_eq!(Class::ComputerSystem.property(&wide("model")), Some("Virtual Machine"));
        assert_eq!(Class::ComputerSystem.property(&wide("SerialNumber")), None);
    }

    /// どの値も空でない ASCII の文字列。
    #[test]
    fn every_value_is_present_and_ascii() {
        for (name, class) in CLASSES {
            for (property, value) in class.properties() {
                assert!(!value.is_empty() && value.is_ascii(), "{name}.{property}");
            }
        }
    }
}
