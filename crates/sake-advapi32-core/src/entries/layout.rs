//! EXPLICIT_ACCESS・TRUSTEE・OBJECTS_AND_SID・OBJECTS_AND_NAME の欄の読み方。

/// EXPLICIT_ACCESS の 1 つ (32 ビット、32 バイト)。
#[derive(Clone, Copy, Debug)]
pub struct Explicit {
    /// 権利。
    pub mask: u32,
    /// 仕方の番号。
    pub mode: u32,
    /// 継承の旗の語。
    pub inheritance: u32,
    /// TRUSTEE の MultipleTrusteeOperation。
    pub operation: u32,
    /// TRUSTEE の TrusteeForm。
    pub form: u32,
    /// TRUSTEE の ptstrName の値。
    pub name: u32,
}

impl Explicit {
    /// 構造体のバイト数。
    pub const BYTES: u32 = 32;

    /// 並びの先頭 `list` の、番号 `index` の構造体の番地。
    #[must_use]
    pub const fn at(list: u32, Position(index): Position) -> u32 {
        list.wrapping_add(index.wrapping_mul(Self::BYTES))
    }

    /// 構造体のバイトから。
    #[must_use]
    pub fn read(bytes: [u8; 32]) -> Self {
        let [mask, mode, inheritance, _, operation, form, _, name] = words(&bytes);
        Self { mask, mode, inheritance, operation, form, name }
    }
}

/// 構造体のバイトの、little endian の語。
fn words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    let mut words = [0; N];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    words
}

/// 並びの中の番号。
#[derive(Clone, Copy, Debug)]
pub struct Position(pub u32);

/// 型付きの項目の、権利と SID の間のバイト: ObjectsPresent と、そのビット 1・2 の言う GUID。
fn object_part(present: u32, [object, inherited]: [[u32; 4]; 2]) -> Vec<u8> {
    let mut words = vec![present];
    if present & 1 != 0 {
        words.extend(object);
    }
    if present & 2 != 0 {
        words.extend(inherited);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// OBJECTS_AND_SID (40 バイト) の語。
#[derive(Clone, Copy, Debug)]
pub struct ObjectsAndSid(pub [u32; 10]);

impl ObjectsAndSid {
    /// 構造体のバイトから。
    #[must_use]
    pub fn read(bytes: [u8; 40]) -> Self {
        Self(words(&bytes))
    }

    /// 構造体 `at` の SID の番地の欄。Windows はここを先に読む。
    #[must_use]
    pub const fn sid_field(at: u32) -> u32 {
        at.wrapping_add(36)
    }

    /// 型付きの項目の、権利と SID の間のバイトと、SID の番地。
    #[must_use]
    pub fn split(&self) -> (Vec<u8>, u32) {
        let [present, type_one, type_two, type_three, type_four, one, two, three, four, sid] = self.0;
        (object_part(present, [[type_one, type_two, type_three, type_four], [one, two, three, four]]), sid)
    }
}

/// OBJECTS_AND_NAME (20 バイト) の語: ObjectsPresent、物の種類、型の名前、引き継ぐ型の名前、持ち主の名前。
#[derive(Clone, Copy, Debug)]
pub struct ObjectsAndName(pub [u32; 5]);

impl ObjectsAndName {
    /// 構造体のバイトから。
    #[must_use]
    pub fn read(bytes: [u8; 20]) -> Self {
        Self(words(&bytes))
    }

    /// 型の名前を引くか (ObjectsPresent のビット 1・2)。ディレクトリのサービスが無いので、引くなら SetEntriesInAcl は断る
    /// (名前の番地が NULL でも)。
    #[must_use]
    pub const fn names_type(&self) -> bool {
        let [present, ..] = self.0;
        present & 3 != 0
    }

    /// 型付きの項目の、権利と SID の間のバイトと、持ち主の名前の番地。
    #[must_use]
    pub fn split(&self) -> (Vec<u8>, u32) {
        let [present, _, _, _, name] = self.0;
        (object_part(present, [[0; 4]; 2]), name)
    }
}
