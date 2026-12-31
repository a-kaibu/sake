//! `.app` の束: `Info.plist` の場所と、`NSApplicationMain` が読む鍵。

use crate::plist::Value;

/// 実行ファイル `program` が束の中 (`…/Contents/MacOS/名前`) なら、その `Info.plist` の道。
///
/// # 契約
/// - 後: 束の中だけ `…/Contents/Info.plist` @test(sake-mac-core appkit::bundle::tests::the_information_list_is_beside_the_executable)
#[must_use]
pub fn information(program: &[u8]) -> Option<Vec<u8>> {
    let slash = program.iter().rposition(|byte| *byte == b'/')?;
    let contents = program.get(..slash)?.strip_suffix(b"/MacOS")?;
    contents.ends_with(b"/Contents").then(|| [contents, b"/Info.plist"].concat())
}

/// `NSApplicationMain` が起動に使う鍵。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launching {
    /// `NSPrincipalClass`。
    pub principal: Option<String>,
    /// `NSMainNibFile`。
    pub nib: Option<String>,
    /// `NSMainStoryboardFile` があるか。
    pub storyboard: bool,
}

/// `Info.plist` の値の鍵。辞書でないか、文字列であるべき鍵が違えば `None`。
///
/// # 契約
/// - 後: 文字列の値 @test(sake-mac-core appkit::bundle::tests::the_keys_of_the_list_are_read)
#[must_use]
pub fn launching(list: &Value) -> Option<Launching> {
    let Value::Dictionary(held) = list else { return None };
    let mut found = Launching::default();
    for (key, value) in held {
        let to = match key.as_str() {
            "NSPrincipalClass" => &mut found.principal,
            "NSMainNibFile" => &mut found.nib,
            "NSMainStoryboardFile" => {
                found.storyboard = true;
                continue;
            }
            _ => continue,
        };
        let Value::String(text) = value else { return None };
        *to = Some(text.clone());
    }
    Some(found)
}

/// 束の実行ファイルの名前 (`CFBundleExecutable`)。`Contents/MacOS` の直下の名前でなければ `None`。
///
/// # 契約
/// - 後: 一つの名前の文字列だけ @test(sake-mac-core appkit::bundle::tests::the_executable_is_one_name)
#[must_use]
pub fn executable(list: &Value) -> Option<&str> {
    let Value::Dictionary(held) = list else { return None };
    let Some(Value::String(name)) = held.get("CFBundleExecutable") else { return None };
    (!matches!(name.as_str(), "" | "." | "..") && !name.contains('/')).then_some(name.as_str())
}

#[cfg(test)]
mod tests;
