//! XMP の APP1 の中身を、Windows の読み手が開くかどうか。
//!
//! Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。UTF-8 の整形式の XML で、根が rdf:RDF か、
//! rdf:RDF を持つ x:xmpmeta なら開く。XML 宣言、BOM、二つ以上の末尾の 0 は開かない。測っていない形は開けるとは言わない。

#[cfg(test)]
mod tests;

/// 中身の全体を読む前に読む大きさの上限。
pub(super) const PEEK: u32 = 76;
/// 中身を読むときの一回目の大きさの上限。残りは二回目にまとめて読む。Windows は 8200 バイトほどまではこの区切りで読み、
/// それより長いと XML の中身に応じた区切りになる (こちらは二回目にまとめて読む。読む範囲と画素は同じ)。
pub(super) const FIRST_PART: u32 = 4092;
/// RDF の名前空間。
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// x:xmpmeta の名前空間。
const META: &str = "adobe:ns:meta/";

/// XMP の中身 `packet` を持つ APP1 の塊を、Windows が開くと測った形か。
///
/// # 契約
/// - 拒む: XML 宣言、BOM、二つ以上の末尾の 0、整形式でない XML、DTD、根の違う XML @test(sake_windowscodecs_core::incoming::xmp::tests::other_packets_are_refused)
/// - 後: Windows が開いた形は真 @test(sake_windowscodecs_core::incoming::xmp::tests::packets_windows_opens)
#[must_use]
pub fn opens(packet: &[u8]) -> bool {
    let text = match packet.split_last() {
        Some((0, rest)) => rest,
        Some(_) | None => packet,
    };
    let Ok(text) = core::str::from_utf8(text) else { return false };
    if text.starts_with('\u{feff}') || text.contains('\0') || text.trim_start().starts_with("<?xml ") {
        return false;
    }
    let Ok(document) = roxmltree::Document::parse(text) else { return false };
    let root = document.root_element();
    let name = root.tag_name();
    match (name.namespace(), name.name()) {
        (Some(RDF), "RDF") => described(root),
        (Some(META), "xmpmeta") => {
            let mut only = None;
            for child in root.children() {
                if child.is_element() {
                    if only.is_some() {
                        return false;
                    }
                    only = Some(child);
                }
            }
            match only {
                Some(child) => named(child, "RDF") && described(child),
                None => false,
            }
        }
        _ => false,
    }
}

/// rdf:RDF の子の要素が全て rdf:Description か。
///
/// # 契約
/// - 後: 子の要素が全て rdf:Description なら真 @test(sake_windowscodecs_core::incoming::xmp::tests::other_packets_are_refused)
fn described(rdf: roxmltree::Node<'_, '_>) -> bool {
    for child in rdf.children() {
        if child.is_element() && !named(child, "Description") {
            return false;
        }
    }
    true
}

/// 要素 `node` が RDF の名前空間の `name` か。
///
/// # 契約
/// - 後: 名前空間と名前が合えば真 @test(sake_windowscodecs_core::incoming::xmp::tests::packets_windows_opens)
fn named(node: roxmltree::Node<'_, '_>, name: &str) -> bool {
    let tag = node.tag_name();
    tag.namespace() == Some(RDF) && tag.name() == name
}
