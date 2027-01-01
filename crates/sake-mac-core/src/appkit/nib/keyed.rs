//! `NSKeyedArchiver` の形の nib (古い macOS 向けに建てたもの) を、NIBArchive の nib と同じ中身の [`Archive`] にする。
//!
//! 対応は本物の macOS の記録 (kikizake の `mac/objc/golden/*.keyed.txt` と、同じ `.xib` の `*.nib.txt`) に合わせる。
//! 根は `$top` を欄に持つ `NSObject`、`$objects` の物は順に一つのオブジェクト (クラスの説明と `$null` は除く)、
//! 文字列・データ・整数は `NSString`・`NSData`・`NSNumber`、並びと集まりの `NS.objects` は `UINibEncoderEmptyKey` の欄の列。

use sake_nib::{Archive, Built, Reference, Value};

use crate::plist;

/// nib のバイト列を、どちらの形でも読む。
///
/// # 契約
/// - 拒む: どちらの形としても読めなければ `None`
/// - 後: 同じ `.xib` のどちらの形からも同じ画面 @test(sake-mac-core appkit::nib::keyed::tests::both_forms_of_a_nib_hold_the_same_screen)
#[must_use]
pub fn read(bytes: &[u8]) -> Option<Archive> {
    if bytes.starts_with(b"bplist00") {
        return archive(&plist::parse(bytes).ok()?);
    }
    Archive::parse(bytes).ok()
}

/// `$objects` の番号と、作るオブジェクトの番号。
struct Numbers(Vec<Option<u32>>);

impl Numbers {
    fn of(objects: &[plist::Value]) -> Option<Self> {
        // (0 番は根)
        let mut next: u32 = 1;
        let mut numbers = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            let class = matches!(object, plist::Value::Dictionary(held) if held.contains_key("$classname"));
            if index == 0 || class {
                numbers.push(None);
            } else {
                numbers.push(Some(next));
                next = next.checked_add(1)?;
            }
        }
        Some(Self(numbers))
    }

    /// 欄の値。
    fn value(&self, value: &plist::Value) -> Option<Value> {
        match value {
            &plist::Value::Uid(0) => Some(Value::Nil),
            &plist::Value::Uid(at) => self.0.get(usize::try_from(at).ok()?).copied().flatten().map(|id| Value::Object(Reference(id))),
            &plist::Value::Integer(number) => Some(Value::Int(number)),
            &plist::Value::Bool(truth) => Some(Value::Bool(truth)),
            &plist::Value::Real(bits) => Some(Value::Double(bits)),
            plist::Value::Data(bytes) => Some(Value::Data(bytes.clone())),
            plist::Value::String(_) | plist::Value::Date(_) | plist::Value::Array(_) | plist::Value::Dictionary(_) => None,
        }
    }

    /// `$objects` の一つの物。
    fn object(&self, objects: &[plist::Value], object: &plist::Value) -> Option<Built> {
        match object {
            plist::Value::String(text) => Some(built(b"NSString", vec![(b"NS.bytes".to_vec(), Value::Data(text.clone().into_bytes()))])),
            plist::Value::Data(bytes) => Some(built(b"NSData", vec![(b"NS.bytes".to_vec(), Value::Data(bytes.clone()))])),
            &plist::Value::Integer(number) => Some(built(b"NSNumber", vec![(b"NS.intval".to_vec(), Value::Int(number))])),
            plist::Value::Dictionary(held) => {
                let &plist::Value::Uid(class) = held.get("$class")? else { return None };
                let plist::Value::Dictionary(class) = objects.get(usize::try_from(class).ok()?)? else { return None };
                let plist::Value::String(class) = class.get("$classname")? else { return None };
                let many = matches!(class.as_str(), "NSArray" | "NSMutableArray" | "NSSet" | "NSMutableSet");
                let mut fields = Vec::new();
                for (key, value) in held {
                    match (key.as_str(), value) {
                        ("$class", _) => {}
                        ("NS.objects", plist::Value::Array(items)) if many => {
                            fields.push((b"NSInlinedValue".to_vec(), Value::Bool(true)));
                            for item in items {
                                fields.push((b"UINibEncoderEmptyKey".to_vec(), self.value(item)?));
                            }
                        }
                        ("NS.string", plist::Value::String(text)) => fields.push((b"NS.bytes".to_vec(), Value::Data(text.clone().into_bytes()))),
                        _ => fields.push((key.clone().into_bytes(), self.value(value)?)),
                    }
                }
                Some(built(class.as_bytes(), fields))
            }
            plist::Value::Real(_) | plist::Value::Bool(_) | plist::Value::Date(_) | plist::Value::Array(_) | plist::Value::Uid(_) => None,
        }
    }
}

fn built(class: &[u8], fields: Vec<(Vec<u8>, Value)>) -> Built {
    Built { class: class.to_vec(), fields }
}

/// プロパティリスト `list` の `NSKeyedArchiver` の nib。
///
/// # 契約
/// - 拒む: `NSKeyedArchiver` の形でないか、対応を記録していない値があれば `None`
///   @test(sake-mac-core appkit::nib::keyed::tests::a_list_that_is_not_a_keyed_archive_is_refused)
#[must_use]
pub fn archive(list: &plist::Value) -> Option<Archive> {
    let plist::Value::Dictionary(held) = list else { return None };
    if held.get("$archiver") != Some(&plist::Value::String("NSKeyedArchiver".to_owned())) {
        return None;
    }
    let plist::Value::Array(objects) = held.get("$objects")? else { return None };
    let plist::Value::Dictionary(top) = held.get("$top")? else { return None };
    let numbers = Numbers::of(objects)?;
    let mut root = Vec::new();
    for (key, value) in top {
        root.push((key.clone().into_bytes(), numbers.value(value)?));
    }
    let mut made = vec![built(b"NSObject", root)];
    for (object, number) in objects.iter().zip(&numbers.0) {
        if number.is_some() {
            made.push(numbers.object(objects, object)?);
        }
    }
    Archive::from_objects(made).ok()
}

#[cfg(test)]
mod tests;
