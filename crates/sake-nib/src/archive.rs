//! NIBArchive の四つの並び (鍵の名前、クラスの名前、値、オブジェクト) を読み、番号を確かめる。

use std::ops::Range;

use crate::reader::{Broken, Reader};

/// ほかのオブジェクトの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference(pub u32);

/// 欄の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// 1・2・4・8 バイトの符号付きの整数。
    Int(i64),
    /// 真と偽。
    Bool(bool),
    /// 単精度の小数のビット。
    Float(u32),
    /// 倍精度の小数のビット。
    Double(u64),
    /// バイトの並び。
    Data(Vec<u8>),
    /// 何も指さない。
    Nil,
    /// ほかのオブジェクト。
    Object(Reference),
}

struct Class {
    name: Vec<u8>,
    fallbacks: Vec<usize>,
}

struct Entry {
    class: usize,
    fields: Range<usize>,
}

/// 組み立てる一つのオブジェクト。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    /// クラスの名前。
    pub class: Vec<u8>,
    /// 欄の名前と値。
    pub fields: Vec<(Vec<u8>, Value)>,
}

/// 読んだ nib。最初のオブジェクトが根。
pub struct Archive {
    keys: Vec<Vec<u8>>,
    classes: Vec<Class>,
    values: Vec<(usize, Value)>,
    objects: Vec<Entry>,
}

/// 並びの数と、ファイルの中の位置。
#[derive(Clone, Copy)]
struct Table {
    count: u32,
    offset: u32,
}

fn table(header: &mut Reader<'_>) -> Result<Table, Broken> {
    let count = header.word()?;
    let offset = header.word()?;
    Ok(Table { count, offset })
}

/// `index` が長さ `length` の並びの中なら、その番号。
fn inside(index: u32, length: usize) -> Result<usize, Broken> {
    match usize::try_from(index) {
        Ok(index) if index < length => Ok(index),
        _ => Err(Broken::Outside),
    }
}

/// `names` の中の `name` の番号。無ければ足す。
fn position(names: &mut Vec<Vec<u8>>, name: Vec<u8>) -> usize {
    if let Some(at) = names.iter().position(|held| *held == name) {
        return at;
    }
    names.push(name);
    names.len().saturating_sub(1)
}

fn keys(bytes: &[u8], table: Table) -> Result<Vec<Vec<u8>>, Broken> {
    let mut reader = Reader::at(bytes, table.offset)?;
    let mut keys = Vec::new();
    for _ in 0..table.count {
        let length = reader.number()?;
        keys.push(reader.take(length)?.to_vec());
    }
    Ok(keys)
}

fn classes(bytes: &[u8], table: Table) -> Result<Vec<Class>, Broken> {
    let mut reader = Reader::at(bytes, table.offset)?;
    let mut classes = Vec::new();
    for _ in 0..table.count {
        let length = reader.number()?;
        let extras = reader.number()?;
        let mut fallbacks = Vec::new();
        for _ in 0..extras {
            fallbacks.push(inside(reader.word()?, usize::MAX)?);
        }
        let mut name = reader.take(length)?;
        while let Some((&0, head)) = name.split_last() {
            name = head;
        }
        classes.push(Class { name: name.to_vec(), fallbacks });
    }
    for class in &classes {
        for fallback in &class.fallbacks {
            if *fallback >= classes.len() {
                return Err(Broken::Outside);
            }
        }
    }
    Ok(classes)
}

fn value(reader: &mut Reader<'_>, objects: u32) -> Result<Value, Broken> {
    Ok(match reader.byte()? {
        0 => Value::Int(i64::from(i8::from_le_bytes(reader.array()?))),
        1 => Value::Int(i64::from(i16::from_le_bytes(reader.array()?))),
        2 => Value::Int(i64::from(i32::from_le_bytes(reader.array()?))),
        3 => Value::Int(i64::from_le_bytes(reader.array()?)),
        4 => Value::Bool(false),
        5 => Value::Bool(true),
        6 => Value::Float(reader.word()?),
        7 => Value::Double(u64::from_le_bytes(reader.array()?)),
        8 => {
            let length = reader.number()?;
            Value::Data(reader.take(length)?.to_vec())
        }
        9 => Value::Nil,
        10 => {
            let index = reader.word()?;
            if index >= objects {
                return Err(Broken::Outside);
            }
            Value::Object(Reference(index))
        }
        kind => return Err(Broken::Kind(kind)),
    })
}

fn values(bytes: &[u8], table: Table, keys: usize, objects: u32) -> Result<Vec<(usize, Value)>, Broken> {
    let mut reader = Reader::at(bytes, table.offset)?;
    let mut values = Vec::new();
    for _ in 0..table.count {
        let key = inside(reader.number()?, keys)?;
        values.push((key, value(&mut reader, objects)?));
    }
    Ok(values)
}

fn objects(bytes: &[u8], table: Table, classes: usize, values: usize) -> Result<Vec<Entry>, Broken> {
    let mut reader = Reader::at(bytes, table.offset)?;
    let mut objects = Vec::new();
    for _ in 0..table.count {
        let class = inside(reader.number()?, classes)?;
        let first = reader.number()?;
        let count = reader.number()?;
        let (Ok(first), Ok(count)) = (usize::try_from(first), usize::try_from(count)) else {
            return Err(Broken::Outside);
        };
        let Some(end) = first.checked_add(count) else {
            return Err(Broken::Outside);
        };
        if end > values {
            return Err(Broken::Outside);
        }
        objects.push(Entry { class, fields: first..end });
    }
    Ok(objects)
}

impl Archive {
    /// nib のファイルのバイト列を読む。
    pub fn parse(bytes: &[u8]) -> Result<Self, Broken> {
        let mut header = Reader::new(bytes);
        match header.array::<10>() {
            Ok(magic) if &magic == b"NIBArchive" => {}
            _ => return Err(Broken::Magic),
        }
        let major = header.word()?;
        if major != 1 {
            return Err(Broken::Version(major));
        }
        header.word()?;
        let object_table = table(&mut header)?;
        let key_table = table(&mut header)?;
        let value_table = table(&mut header)?;
        let class_table = table(&mut header)?;
        let keys = keys(bytes, key_table)?;
        let classes = classes(bytes, class_table)?;
        let values = values(bytes, value_table, keys.len(), object_table.count)?;
        let objects = objects(bytes, object_table, classes.len(), values.len())?;
        Ok(Self { keys, classes, values, objects })
    }

    /// ほかの形から読んだオブジェクトの並びの nib。
    ///
    /// # 契約
    /// - 拒む: 並びの外を指す番号があれば `Broken::Outside`
    /// - 後: 同じ中身を NIBArchive の形に書いて読んだものと同じ @test(sake-nib tests::objects_are_the_same_as_their_file)
    pub fn from_objects(objects: Vec<Built>) -> Result<Self, Broken> {
        let count = objects.len();
        let (mut keys, mut classes, mut values, mut entries) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for object in objects {
            let first = values.len();
            for (key, value) in object.fields {
                if let Value::Object(Reference(at)) = value {
                    inside(at, count)?;
                }
                let key = position(&mut keys, key);
                values.push((key, value));
            }
            entries.push(Entry { class: classes.len(), fields: first..values.len() });
            classes.push(Class { name: object.class, fallbacks: Vec::new() });
        }
        Ok(Self { keys, classes, values, objects: entries })
    }

    /// オブジェクトの数。
    #[must_use]
    pub const fn len(&self) -> usize {
        self.objects.len()
    }

    /// オブジェクトが一つも無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// その番号のオブジェクト。
    #[must_use]
    pub fn object(&self, at: Reference) -> Option<Object<'_>> {
        let entry = self.objects.get(usize::try_from(at.0).ok()?)?;
        let class = self.classes.get(entry.class)?;
        let fields = self.values.get(entry.fields.start..entry.fields.end)?;
        Some(Object { archive: self, class, fields })
    }
}

/// [`Archive`] の中の一つのオブジェクト。
#[derive(Clone, Copy)]
pub struct Object<'a> {
    archive: &'a Archive,
    class: &'a Class,
    fields: &'a [(usize, Value)],
}

impl<'a> Object<'a> {
    /// クラスの名前。
    #[must_use]
    pub fn class(&self) -> &'a [u8] {
        &self.class.name
    }

    /// クラスが無いときに代わりに使うクラスの名前。
    #[must_use]
    pub fn fallbacks(&self) -> Vec<&'a [u8]> {
        let mut names = Vec::new();
        for index in &self.class.fallbacks {
            if let Some(class) = self.archive.classes.get(*index) {
                names.push(class.name.as_slice());
            }
        }
        names
    }

    /// 欄の名前と値。並びはファイルのまま (同じ名前が繰り返されることがある)。
    #[must_use]
    pub fn fields(&self) -> Vec<(&'a [u8], &'a Value)> {
        let mut fields = Vec::new();
        for (key, value) in self.fields {
            if let Some(name) = self.archive.keys.get(*key) {
                fields.push((name.as_slice(), value));
            }
        }
        fields
    }

    /// その名前の最初の欄の値。
    #[must_use]
    pub fn field(&self, wanted: &[u8]) -> Option<&'a Value> {
        for (name, value) in self.fields() {
            if name == wanted {
                return Some(value);
            }
        }
        None
    }
}
