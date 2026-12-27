//! 表の DLL の、Windows が覚えているパス (GetModuleFileNameA が書くもの) の規則 (guest/loadexw.golden)。

use sake::win::kernel32::dynamic::paths::{ClassDll, SetIndex, TablePath, named_dll};

/// 表がある DLL のうち、名前で読み込んだとき、Windows が覚えるパスのディレクトリの綴りが SYSTEM32 のもの (KnownDLLs に無い DLL、
/// guest/loadusp.golden・loaddmo.golden・toolmod.golden)。
const SEARCHED: [&str; 10] = ["d2d1", "d3d11", "dwmapi", "dwrite", "msdmo", "msimg32", "usp10", "uxtheme", "version", "winmm"];

/// Common-Controls 6 の manifest の無いプロセスが読み込む comctl32 (版 5.82) のディレクトリ (guest/loadexw.golden の path)。
const COMMON_CONTROLS_5: &str = r"C:\Windows\WinSxS\x86_microsoft.windows.common-controls_6595b64144ccf1df_5.82.26100.32860_none_bd20e741783c2837\";

/// Common-Controls 6 の manifest のあるプロセスが読み込む comctl32 のディレクトリ (guest/loadcc6.golden の path)。
const COMMON_CONTROLS_6: &str = r"C:\Windows\WinSxS\x86_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.33648_none_35e60434ef6a55df\";

/// 名前で読み込んだ DLL の、Windows が覚えているパス。
///
/// # 契約
/// - 後: System32 の下の、渡した綴りのままの名前。拡張子 (.) が無ければ ".DLL" を足す (guest/loadexw.golden の user32.DLL・advapi32.DLL)。
///   名前だけの DLL ([`NAMED_DLLS`]) と [`SEARCHED`] の DLL (KnownDLLs でない) のディレクトリは SYSTEM32 と綴る (guest/loaddmo.golden の path、guest/loadusp.golden)。comctl32 は manifest の求める版 (`version6`) の並びのディレクトリ (guest/loadcc6.golden) @test(sake::guests loadcc6::the_default_host_matches_windows) @test(the_loaded_paths_keep_the_measured_spelling)
pub(super) fn named_path(stem: &str, text: &str, version6: bool) -> String {
    let directory = if stem == "comctl32" && version6 {
        COMMON_CONTROLS_6
    } else if stem == "comctl32" {
        COMMON_CONTROLS_5
    } else if named_dll(stem).is_some() || SEARCHED.contains(&stem) {
        r"C:\Windows\SYSTEM32\"
    } else {
        r"C:\Windows\System32\"
    };
    let tail = if text.contains('.') { "" } else { ".DLL" };
    [directory, text, tail].concat()
}

/// GetModuleFileNameA が書くパスの出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathSource {
    /// 実行ファイルかゲストの DLL のパス。
    Image,
    /// 表の DLL の、Windows が覚えているパス。
    Table,
    /// 表の DLL のパスを測っていない。
    Unmeasured,
    /// どのモジュールでもない (ERROR_MOD_NOT_FOUND)。
    Missing,
}

/// GetModuleFileNameA が書くパスの出どころを決める。
///
/// # 契約
/// - 後: 実行ファイルかゲストの DLL のパスがあればそれ、無ければ表の DLL のパス (測っていなければ測っていない)、どれでもなければ無い @kani(module_lookup_decisions)
pub(crate) const fn path_source(image: bool, table: TablePath<'_>) -> PathSource {
    match (image, table) {
        (true, _) => PathSource::Image,
        (false, TablePath::Known(_)) => PathSource::Table,
        (false, TablePath::Unmeasured) => PathSource::Unmeasured,
        (false, TablePath::NotTable) => PathSource::Missing,
    }
}

/// `C:\Windows\system32\` の長さ。
const SYSTEM32_PREFIX: usize = 20;

/// `C:\Windows\system32\<名前>` の形 (区切りは `\` か `/`、大文字と小文字を区別しない) の名前の、最後の部分。
///
/// # 契約
/// - 拒む: その形でなければ `None`
/// - 後: [`system32_shaped`] が真なら前の 20 バイトを除いた残り @test(system32_names_split_like_the_trial)
pub(super) fn system32_file(text: &str) -> Option<&str> {
    if system32_shaped(text.as_bytes()) { text.get(SYSTEM32_PREFIX..) } else { None }
}

/// 名前のバイトが `C:\Windows\system32\<区切りの無い空でない名前>` の形か。
///
/// # 契約
/// - 後: 区切りで分けた部分が `C:`・`Windows`・`system32` (大文字と小文字を区別しない) と空でない一つの名前なら真 @test(system32_names_split_like_the_trial) @kani(system32_file_names)
pub(super) fn system32_shaped(bytes: &[u8]) -> bool {
    const PREFIX: &[u8; SYSTEM32_PREFIX] = b"c:\\windows\\system32\\";
    let (Some(head), Some(file)) = (bytes.get(..SYSTEM32_PREFIX), bytes.get(SYSTEM32_PREFIX..)) else { return false };
    let fixed = head.iter().zip(PREFIX).all(|(got, wanted)| match wanted {
        b'\\' => matches!(got, b'\\' | b'/'),
        _ => got.eq_ignore_ascii_case(wanted),
    });
    fixed && !file.is_empty() && !file.iter().any(|byte| matches!(byte, b'\\' | b'/'))
}

/// 表の DLL を一つ放すときの形 ([`Release::refused`] の入力)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Release {
    /// クラスだけの DLL そのものの最後の読み込みか。
    pub(crate) class_last: bool,
    /// 読み込んだクラスだけの DLL が数えうる DLL か。
    pub(crate) counted: bool,
    /// そのクラスだけの DLL が読み込まれているか。
    pub(crate) class_loaded: bool,
    /// 実行ファイルが import する DLL か。
    pub(crate) imported: bool,
}

impl Release {
    /// 測っていない手放しになるか: クラスだけの DLL の最後の読み込みか、読み込んだクラスだけの DLL が数えた DLL で実行ファイルが
    /// import しないもの。実行ファイルが import する DLL は放しても読み込んだまま (GetModuleHandleA で見え続ける) なので測った通り。
    ///
    /// # 契約
    /// - 後: `class_last` か、`counted` かつ `class_loaded` かつ import しないなら真 @kani(class_dll_release_rule) @test(class_dll_release_is_refused_only_where_unmeasured)
    #[must_use]
    pub(crate) const fn refused(self) -> bool {
        self.class_last || (self.counted && self.class_loaded && !self.imported)
    }
}

/// 読み込む前の測っていない表の DLL `unmeasured` (名前の順) と同じ集まりを import した、クラスだけの DLL `class` の測った組の位置。
///
/// # 契約
/// - 拒む: 同じ集まりの組が無ければ `None`
/// - 後: 組の `imports` が `unmeasured` と同じ集まりならその位置 @test(class_dll_sets_match_their_goldens)
#[must_use]
pub fn matching_set(class: &ClassDll, unmeasured: &[&str]) -> Option<SetIndex> {
    let index = class.sets.iter().position(|set| set.imports.len() == unmeasured.len() && unmeasured.iter().all(|loaded| set.imports.contains(loaded)))?;
    SetIndex::at(index)
}

#[cfg(test)]
mod tests {
    use sake::win::kernel32::dynamic::paths::CLASS_DLLS;
    use super::matching_set;

    /// 組を測ったゲストの golden。
    const GOLDENS: [(&str, &str); 4] = [
        ("richedit", include_str!("../../../../guest/richedit.golden")),
        ("richctl", include_str!("../../../../guest/richctl.golden")),
        ("richwiz", include_str!("../../../../guest/richwiz.golden")),
        ("richbare", include_str!("../../../../guest/richbare.golden")),
    ];

    /// クラスだけの DLL の測った組は、そのゲストの golden の known の行 (と読み込みの行) と同じ: 1 の名前は数える DLL か組の他の DLL、
    /// 0 の名前は組の読み込まれていなかった DLL で、どちらにも同じ名前は無い。
    #[test]
    fn class_dll_sets_match_their_goldens() {
        for class in &CLASS_DLLS {
            for set in class.sets {
                let path = set.guest;
                let golden = GOLDENS.iter().find(|(guest, _)| *guest == set.guest).map_or("", |(_, text)| *text);
                // known の行と、読み込みの行の riched20・msftedit (guest/richedit.golden)。
                let mut fields: Vec<&str> = Vec::new();
                for line in golden.lines() {
                    if !line.starts_with(set.line) && !line.starts_with("load.riched32=") {
                        continue;
                    }
                    for field in line.split(' ') {
                        let key = field.split_once('=').map(|(key, _)| key);
                        if key.is_some_and(|key| !["load.riched32", "error", "same"].contains(&key)) {
                            fields.push(field);
                        }
                    }
                }
                let mut present: Vec<&str> = Vec::new();
                let mut absent: Vec<&str> = Vec::new();
                for field in fields {
                    let (name, value) = field.split_once('=').unwrap_or_default();
                    let stem = name.strip_suffix(".dll").unwrap_or(name);
                    if value == "0x00000001" { present.push(stem) } else { absent.push(stem) }
                }
                assert!(!present.is_empty(), "{path}");
                // クラスだけの DLL そのものを問うた golden (guest/richwiz.golden) では、それも読み込まれている。
                assert!(!absent.contains(&class.name), "{path}");
                present.retain(|name| *name != class.name);
                assert!(class.runtimes.iter().all(|runtime| !present.contains(runtime) && !absent.contains(runtime)), "{path}");
                assert!(set.imports.iter().all(|import| class.always_loads(import) || set.extra.contains(import)), "{path}");
                let mut wanted: Vec<&str> = class.loads.iter().copied().flatten().chain(set.extra).copied().filter(|name| present.contains(name) || absent.contains(name)).collect();
                wanted.sort_unstable();
                present.sort_unstable();
                assert_eq!(present, wanted, "{path}");
                let mut listed: Vec<&str> = set.absent.to_vec();
                listed.sort_unstable();
                absent.sort_unstable();
                assert_eq!(absent, listed, "{path}");
                let found = matching_set(class, set.imports).and_then(|index| index.of(class));
                assert_eq!(found, Some(set), "{path}");
            }
        }
    }
}
