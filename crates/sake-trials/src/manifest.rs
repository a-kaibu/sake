//! 英語版の Windows で日本語のゲームを動かすための manifest。

/// コードページ 932 の設定。
const PAGE: &str = r#"<activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">ja-JP</activeCodePage>"#;
const NAME: &str = "activeCodePage";

/// `xml` から、初めの `activeCodePage` の要素を除いたもの。要素が無ければ `None`。
fn without_page(xml: &str) -> Option<String> {
    let (before, rest) = xml.split_once(NAME)?;
    let (_, after) = rest.split_once(&format!("{NAME}>"))?;
    Some(format!("{}{after}", before.rsplit_once('<')?.0))
}

/// 実行ファイルの manifest `xml` (無ければ `None`) に、コードページ 932 の設定を足したもの。他の設定は残す。
#[must_use]
pub fn japanese(xml: Option<&str>) -> String {
    let block = format!(r#"<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>{PAGE}</windowsSettings></application>"#);
    let Some((mut xml, (body, end))) = xml.filter(|xml| xml.contains("<assembly")).and_then(|xml| Some((xml.to_owned(), xml.rsplit_once("</")?))) else {
        return format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<assembly xmlns=\"urn:schemas-microsoft-com:asm.v1\" manifestVersion=\"1.0\">\n{block}\n</assembly>\n");
    };
    let plain = format!("{body}{block}\n</{end}");
    while let Some(rest) = without_page(&xml) {
        xml = rest;
    }
    let settings = xml.split_once("windowsSettings").and_then(|(before, rest)| Some((before, rest.split_once('>')?)));
    match settings {
        Some((before, (attributes, rest))) if !attributes.ends_with('/') => format!("{before}windowsSettings{attributes}>{PAGE}{rest}"),
        _ => plain,
    }
}

#[cfg(test)]
mod tests {
    use super::{PAGE, japanese};

    #[test]
    fn the_codepage_is_added_and_the_rest_is_kept() {
        assert!(japanese(None).contains(PAGE) && japanese(Some("broken")).contains("<assembly"));
        let plain = japanese(Some("<assembly a='1'><trustInfo/></assembly>"));
        assert!(plain.starts_with("<assembly a='1'><trustInfo/><application") && plain.ends_with("</application>\n</assembly>"));
        let settings = "<assembly><s:windowsSettings xmlns:s='x'><s:dpiAware>true</s:dpiAware></s:windowsSettings></assembly>";
        assert_eq!(japanese(Some(settings)), settings.replace("xmlns:s='x'>", &format!("xmlns:s='x'>{PAGE}")));
        let own = settings.replace("<s:dpiAware>", "<s:activeCodePage>UTF-8</s:activeCodePage><s:dpiAware>");
        assert_eq!(japanese(Some(&own)), japanese(Some(settings)));
    }
}
