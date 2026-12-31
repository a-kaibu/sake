use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{FromArg, Reserved, TextIn};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Protection, SfcCase, SystemFiles, sfc_is_file_protected};
use crate::directories::sole::SoleDirectories;

const NAME: u32 = 0x1000;

/// `nosuch.dll` と `nosuch.txt` だけが無いシステムのディレクトリ。
struct Listed;

impl SystemFiles for Listed {
    fn absent(&self, name: &str) -> bool {
        name.eq_ignore_ascii_case("nosuch.dll") || name.eq_ignore_ascii_case("nosuch.txt")
    }
}

/// 名前 `name` の答え。
fn ask(server: u32, name: &str) -> Result<Answer, Halt> {
    let mut directories = SoleDirectories::new(BTreeMap::new());
    directories.memory.extend((NAME..).zip(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)));
    sfc_is_file_protected(Protection { names: &mut directories, system: &Listed }, (Reserved(server), TextIn::from_arg(NAME)))
}

fn cased(name: &str, upper: &[bool]) -> String {
    name.chars().zip(upper.iter().chain(std::iter::repeat(&false))).map(|(letter, &upper)| if upper { letter.to_ascii_uppercase() } else { letter }).collect()
}

proptest! {
    /// 場所は、大文字と小文字を区別しない名前で決まる。NULL でないハンドルは名前を見る前に断る。
    #[test]
    fn names_are_placed_without_case(which in 0_usize..12, upper in prop::collection::vec(any::<bool>(), 0..60), server in prop_oneof![3 => Just(0_u32), 1 => any::<u32>()]) {
        let outside = Some((0, WinError::ACCESS_DENIED));
        let known = [
            (r"c:\", outside),
            (r"c:\program files (x86)\windows\kernel32.dll", outside),
            (r"c:\kernel32.dll", outside),
            (r"c:\windows\system32\kernel32.dll", Some((1, WinError::SUCCESS))),
            (r"c:\windows\system32\nosuch.dll", outside),
            (r"c:\windows", None),
            (r"c:\windows\system32", None),
            (r"c:\windows\system32\user32.dll", None),
            (r"c:\windows\system32\nosuch.txt", None),
            (r"c:\windows\syswow64\kernel32.dll", None),
            (r"c:\windows\nosuch.dll", None),
            (r"c:\windows\system32\drivers\kernel32.dll", None),
        ];
        let (name, answer) = known[which];
        let expected = if server != 0 {
            Err(Halt::Refused(SfcCase::RemoteServer.into()))
        } else {
            answer.map(|(value, error)| Answer::fail(error, value)).ok_or(Halt::Refused(SfcCase::UnmeasuredSystemFile.into()))
        };
        prop_assert_eq!(ask(server, &cased(name, &upper)), expected);
    }
}
