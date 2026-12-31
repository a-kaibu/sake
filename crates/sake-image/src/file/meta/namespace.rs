//! XMP の名前空間の、Windows の読み手の付ける名前。

/// 決まった接頭辞を持つ名前空間 (guest/wicxmpfile.golden)。
const KNOWN: [(&str, &str); 24] = [
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("xmp", "http://ns.adobe.com/xap/1.0/"),
    ("xmpRights", "http://ns.adobe.com/xap/1.0/rights/"),
    ("xmpMM", "http://ns.adobe.com/xap/1.0/mm/"),
    ("xmpBJ", "http://ns.adobe.com/xap/1.0/bj/"),
    ("xmpTPg", "http://ns.adobe.com/xap/1.0/t/pg/"),
    ("xmpDM", "http://ns.adobe.com/xmp/1.0/DynamicMedia/"),
    ("pdf", "http://ns.adobe.com/pdf/1.3/"),
    ("photoshop", "http://ns.adobe.com/photoshop/1.0/"),
    ("crs", "http://ns.adobe.com/camera-raw-settings/1.0/"),
    ("tiff", "http://ns.adobe.com/tiff/1.0/"),
    ("exif", "http://ns.adobe.com/exif/1.0/"),
    ("aux", "http://ns.adobe.com/exif/1.0/aux/"),
    ("Iptc4xmpCore", "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/"),
    ("MicrosoftPhoto", "http://ns.microsoft.com/photo/1.0/"),
    ("MP", "http://ns.microsoft.com/photo/1.2/"),
    ("MPRI", "http://ns.microsoft.com/photo/1.2/t/RegionInfo#"),
    ("MPReg", "http://ns.microsoft.com/photo/1.2/t/Region#"),
    ("exifEX", "http://cipa.jp/exif/1.0/"),
    ("stRef", "http://ns.adobe.com/xap/1.0/sType/ResourceRef#"),
    ("stEvt", "http://ns.adobe.com/xap/1.0/sType/ResourceEvent#"),
    ("stDim", "http://ns.adobe.com/xap/1.0/sType/Dimensions#"),
    ("xapGImg", "http://ns.adobe.com/xap/1.0/g/img/"),
    ("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#"),
];

/// 名前空間 `uri` の決まった接頭辞。
///
/// # 契約
/// - 後: 決まった名前空間の接頭辞、ほかは `None` @test(sake_image::file::meta::tests::xmp::xmp_properties_are_listed_as_windows)
pub(super) fn prefix(uri: &str) -> Option<&'static str> {
    KNOWN.iter().find(|(_, known)| *known == uri).map(|(prefix, _)| *prefix)
}

/// 並べる名前の中の名前空間の書き方: 決まった接頭辞か、区切りに読まれる文字の前に `\` を置いた名前空間。
///
/// # 契約
/// - 後: 問い合わせに書くと同じ名前空間を指す書き方。名前空間が無ければ空 @test(sake_image::file::meta::tests::xmp::xmp_properties_are_listed_as_windows)
pub(super) fn written(uri: &str) -> String {
    if let Some(prefix) = prefix(uri) {
        return prefix.to_owned();
    }
    let mut written = String::new();
    for letter in uri.chars() {
        if matches!(letter, ':' | '/' | '\\' | '{' | '}' | '[' | ']') {
            written.push('\\');
        }
        written.push(letter);
    }
    written
}
