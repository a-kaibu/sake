//! `NSError` の説明の文。

/// 説明の無い `NSError` の `localizedDescription`。システムの領域 (`NS` で始まる) の文は領域ごとに違い、測っていないので `None`。
///
/// # 契約
/// - 後: 領域と番号を入れた一文 @test(sake-mac-core foundation::errors::tests::descriptions_name_the_domain)
#[must_use]
pub fn undescribed(domain: &str, code: i64) -> Option<String> {
    (!domain.starts_with("NS")).then(|| format!("The operation couldn’t be completed. ({domain} error {code}.)"))
}

/// 無いファイルを読んだ誤りの説明。`name` は道の最後の部分。
///
/// # 契約
/// - 後: 名前を引用符で入れる @test(sake-mac-core foundation::errors::tests::descriptions_name_the_domain)
#[must_use]
pub fn missing_file(name: &str) -> String {
    format!("The file “{name}” couldn’t be opened because there is no such file.")
}

/// `NSFileReadNoSuchFileError`。
pub const NO_SUCH_FILE: i64 = 260;
/// ファイルの誤りの領域。
pub const COCOA: &str = "NSCocoaErrorDomain";

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{missing_file, undescribed};

    proptest! {
        #[test]
        fn descriptions_name_the_domain(domain in "[a-zA-Z]{1,8}", code: i64, name in "[a-z.]{1,8}") {
            let found = undescribed(&domain, code);
            prop_assert_eq!(found.is_none(), domain.starts_with("NS"));
            if let Some(text) = found {
                prop_assert!(text.contains(&domain) && text.contains(&code.to_string()));
            }
            let quoted = format!("“{name}”");
            prop_assert!(missing_file(&name).contains(&quoted));
        }
    }
}
