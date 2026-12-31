//! JPEG の XMP の塊を、Windows の読み手の並べる値の木にする。
//!
//! 文書が開くかは [`crate::xmp`] が決める。開いた文書の rdf:RDF の子の属性と要素が初めの塊の値になり、値の形 (文字列・構造・
//! 並び) は要素の初めの子で決まる。規則は Windows 実機で測った (docs/measured/windowscodecs.md の「ファイルの JPEG の XMP」)。
//! 測っていない形の文書は [`Entry::Unmeasured`] にする。

mod shape;

use std::rc::Rc;

use super::super::Fault;
use super::{Block, Entry, Item, Kind, Name, Property, Value};
use crate::xmp::{BAD_HEADER, BAD_META, FAILED, NO_INTERFACE};

/// XMP の中身 `packet` を持つ APP1 の塊。
///
/// # 契約
/// - 後: 開けば `xmp` の塊、開けなければ Windows の失敗を持つ壊れた塊、測っていない形は `Unmeasured` @test(sake_image::file::meta::tests::xmp::xmp_properties_are_listed_as_windows) @test(sake_image::file::meta::tests::xmp::a_broken_xmp_is_a_broken_entry)
pub(super) fn block(packet: &[u8]) -> Entry {
    let text = match crate::xmp::document(packet) {
        Ok(text) => text,
        Err(code) => return Entry::Broken(fault(code)),
    };
    let Ok(document) = roxmltree::Document::parse(&text) else { return Entry::Unmeasured };
    match shape::root(&text, &document) {
        Ok(items) => Entry::Block(Rc::new(Block { kind: Kind::Xmp, items, broken: false, unread: None })),
        Err(shape::Refused::Failed) => Entry::Broken(Fault::Failed),
        Err(shape::Refused::Unmeasured) => Entry::Unmeasured,
    }
}

/// XMP の読み手の断りの HRESULT にあたる失敗。
///
/// # 契約
/// - 後: 断りごとの失敗。ほかは E_INVALIDARG の失敗 @test(sake_image::file::meta::tests::xmp::a_broken_xmp_is_a_broken_entry)
const fn fault(code: u32) -> Fault {
    match code {
        BAD_HEADER => Fault::MetadataHeader,
        BAD_META => Fault::MetadataShape,
        FAILED => Fault::Failed,
        NO_INTERFACE => Fault::Interface,
        _ => Fault::Argument,
    }
}
