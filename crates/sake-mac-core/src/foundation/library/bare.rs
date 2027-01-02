//! メソッドをまだ持たない Foundation のクラス。取り込みを解くためにあり、メッセージを送ると名前を付けて止まる
//! (`NSObject` のメソッドは受ける)。

use crate::objc::Definition;

/// クラスの名前と、クラスとメタクラスを置く名前。
const CLASSES: [(&[u8], &[u8], &[u8]); 16] = [
    (b"NSAssertionHandler", b"_OBJC_CLASS_$_NSAssertionHandler", b"_OBJC_METACLASS_$_NSAssertionHandler"),
    (b"NSCharacterSet", b"_OBJC_CLASS_$_NSCharacterSet", b"_OBJC_METACLASS_$_NSCharacterSet"),
    (b"NSDateFormatter", b"_OBJC_CLASS_$_NSDateFormatter", b"_OBJC_METACLASS_$_NSDateFormatter"),
    (b"NSException", b"_OBJC_CLASS_$_NSException", b"_OBJC_METACLASS_$_NSException"),
    (b"NSFileManager", b"_OBJC_CLASS_$_NSFileManager", b"_OBJC_METACLASS_$_NSFileManager"),
    (b"NSKeyedArchiver", b"_OBJC_CLASS_$_NSKeyedArchiver", b"_OBJC_METACLASS_$_NSKeyedArchiver"),
    (b"NSKeyedUnarchiver", b"_OBJC_CLASS_$_NSKeyedUnarchiver", b"_OBJC_METACLASS_$_NSKeyedUnarchiver"),
    (b"NSLocale", b"_OBJC_CLASS_$_NSLocale", b"_OBJC_METACLASS_$_NSLocale"),
    (b"NSMutableAttributedString", b"_OBJC_CLASS_$_NSMutableAttributedString", b"_OBJC_METACLASS_$_NSMutableAttributedString"),
    (b"NSNotificationQueue", b"_OBJC_CLASS_$_NSNotificationQueue", b"_OBJC_METACLASS_$_NSNotificationQueue"),
    (b"NSNumberFormatter", b"_OBJC_CLASS_$_NSNumberFormatter", b"_OBJC_METACLASS_$_NSNumberFormatter"),
    (b"NSScanner", b"_OBJC_CLASS_$_NSScanner", b"_OBJC_METACLASS_$_NSScanner"),
    (b"NSThread", b"_OBJC_CLASS_$_NSThread", b"_OBJC_METACLASS_$_NSThread"),
    (b"NSTimeZone", b"_OBJC_CLASS_$_NSTimeZone", b"_OBJC_METACLASS_$_NSTimeZone"),
    (b"NSValueTransformer", b"_OBJC_CLASS_$_NSValueTransformer", b"_OBJC_METACLASS_$_NSValueTransformer"),
    (b"NSXMLParser", b"_OBJC_CLASS_$_NSXMLParser", b"_OBJC_METACLASS_$_NSXMLParser"),
];

/// `NSAttributedString` の下にあるクラス。
const ATTRIBUTED_CHILD: &[u8] = b"NSMutableAttributedString";

/// クラスの構造体の大きさ。
const STRUCT: u64 = 40;

/// 構造体を置く所と、上のクラスと、isa と、空のキャッシュ。
pub(super) struct Place {
    pub(super) at: u64,
    pub(super) object: u64,
    pub(super) attributed: u64,
    pub(super) meta: u64,
    pub(super) cache: u64,
}

/// クラスと、データの頁に足す中身と、取り込める名前。
pub(super) struct Bare {
    pub(super) classes: Vec<Definition>,
    pub(super) data: Vec<u8>,
    pub(super) symbols: Vec<(&'static [u8], u64)>,
}

/// `place` に置くクラス。
pub(super) fn classes(place: &Place) -> Bare {
    let mut made = Bare { classes: Vec::new(), data: Vec::new(), symbols: Vec::new() };
    let mut at = place.at;
    for (name, symbol, meta_symbol) in CLASSES {
        let meta = at.wrapping_add(STRUCT);
        for word in [meta, 0, place.cache, 0, 0, place.meta, 0, place.cache, 0, 0] {
            made.data.extend_from_slice(&word.to_le_bytes());
        }
        made.symbols.extend([(symbol, at), (meta_symbol, meta)]);
        let superclass = if name == ATTRIBUTED_CHILD { place.attributed } else { place.object };
        made.classes.push(Definition { at, meta, superclass: Some(superclass), name: name.to_vec(), instance_start: 8, instance_size: 8, ..Definition::default() });
        at = meta.wrapping_add(STRUCT);
    }
    made
}
