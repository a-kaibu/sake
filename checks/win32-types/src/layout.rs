//! 構造体の、32 ビットと 64 ビットでの並び。位置は書き写さず、欄の型と詰め方から計算する。

use windows_metadata::reader::{HasAttributes, Index, TypeCategory, TypeDef};
use windows_metadata::{FieldAttributes, Type, TypeAttributes, TypeName, Value};

/// 型情報に StructSizeField の印が無いときに、構造体の大きさと見る最初の 4 バイトの欄の名前 (SDK の文書が、どれも
/// 構造体の大きさを入れると書いている。BLOB の cbSize のように中身の長さを入れる名前は含めない)。
const OWN_SIZE: [&str; 13] =
    ["cb", "cbSizeofstruct", "cbStruct", "cbStructSize", "cbStructure", "ContextSize", "dwLength", "dwSize", "dwStructSize", "Length", "lStructSize", "nLength", "otmSize"];

/// 番地の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// i686。
    Narrow,
    /// x86-64。
    Wide,
}

impl Width {
    /// 番地のバイト数。
    const fn pointer(self) -> usize {
        match self {
            Self::Narrow => 4,
            Self::Wide => 8,
        }
    }

    /// 型情報の SupportedArchitecture の印。
    const fn mark(self) -> i32 {
        match self {
            Self::Narrow => 1,
            Self::Wide => 2,
        }
    }
}

/// 大きさと境界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// バイト数。
    pub bytes: usize,
    /// 境界。
    pub align: usize,
}

/// 値の種類。幅で大きさの変わるものを分ける。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// どちらの幅でも同じバイト列。
    Same(usize),
    /// ハンドル (下の 32 ビットだけが意味を持ち、符号を広げる)。
    Handle,
    /// 同じ形の値を指す番地。
    Pointer,
    /// 幅で形の変わる値を指す番地。
    PointerTo(String),
    /// 形の決まらない所を指す番地 (void*)。
    Opaque,
    /// 関数の番地。
    Function,
    /// COM のインターフェースの番地。
    Interface,
    /// 番地の幅の符号つきの整数。
    Signed,
    /// 番地の幅の符号なしの整数。
    Unsigned,
    /// 構造体の大きさを入れる 4 バイトの欄。
    OwnSize,
    /// 重なった欄 (どの欄が入っているかは型から決まらない)。
    Union,
}

impl Kind {
    /// 表の字句。
    pub fn code(&self) -> String {
        match self {
            Self::Same(bytes) => format!("b{bytes}"),
            Self::Handle => "H".to_owned(),
            Self::Pointer => "p".to_owned(),
            Self::PointerTo(name) => format!("*{name}"),
            Self::Opaque => "v".to_owned(),
            Self::Function => "c".to_owned(),
            Self::Interface => "I".to_owned(),
            Self::Signed => "z".to_owned(),
            Self::Unsigned => "Z".to_owned(),
            Self::OwnSize => "s".to_owned(),
            Self::Union => "u".to_owned(),
        }
    }
}

/// 並びの一つの欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    /// 構造体の中の名前の道 (入れ子と配列の番号を含む)。
    pub path: String,
    /// 位置。
    pub offset: usize,
    /// 種類。
    pub kind: Kind,
}

/// 両方の幅で突き合わせた欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// 32 ビットの位置。
    pub narrow: usize,
    /// 64 ビットの位置。
    pub wide: usize,
    /// 種類。
    pub kind: Kind,
}

/// 型情報。
#[derive(Clone, Copy)]
pub struct Types<'a> {
    index: &'a Index,
}

impl<'a> Types<'a> {
    /// `index` の型。
    pub const fn new(index: &'a Index) -> Self {
        Self { index }
    }

    /// `width` での型 `name` の定義。`outer` の中の入れ子の型を先に探す。
    pub fn find(self, name: &TypeName, width: Width, outer: Option<TypeDef<'a>>) -> Option<TypeDef<'a>> {
        let fits = |def: &TypeDef<'a>| def.arches() == 0 || def.arches() & width.mark() != 0;
        let last = name.name.rsplit('/').next()?;
        if let Some(outer) = outer
            && let Some(found) = self.index.nested(outer).filter(fits).find(|def| def.name() == last)
        {
            return Some(found);
        }
        let mut parts = name.name.split('/');
        let mut def = self.index.get(&name.namespace, parts.next()?).find(fits)?;
        for part in parts {
            def = self.index.nested(def).filter(fits).find(|def| def.name() == part)?;
        }
        Some(def)
    }

    /// 型 `ty` の種類 (構造体と配列は `None`)。
    pub fn kind(self, ty: &Type, width: Width, outer: Option<TypeDef<'a>>) -> Result<Option<Kind>, String> {
        Ok(Some(match ty {
            Type::Bool | Type::I8 | Type::U8 => Kind::Same(1),
            Type::Char | Type::I16 | Type::U16 => Kind::Same(2),
            Type::I32 | Type::U32 | Type::F32 => Kind::Same(4),
            Type::I64 | Type::U64 | Type::F64 => Kind::Same(8),
            Type::ISize => Kind::Signed,
            Type::USize => Kind::Unsigned,
            Type::FnPtr(_) => Kind::Function,
            Type::Object => Kind::Interface,
            Type::PtrMut(to, depth) | Type::PtrConst(to, depth) => self.target(to, *depth, outer)?,
            Type::ClassName(name) | Type::ValueName(name) => return self.named(name, width, outer),
            Type::ArrayFixed(..) => return Ok(None),
            other => return Err(format!("{other:?} の種類")),
        }))
    }

    /// 名前のある型の種類 (構造体は `None`)。
    fn named(self, name: &TypeName, width: Width, outer: Option<TypeDef<'a>>) -> Result<Option<Kind>, String> {
        if name.namespace == "System" && name.name == "Guid" {
            return Ok(Some(Kind::Same(16)));
        }
        let def = self.find(name, width, outer).ok_or_else(|| format!("{name:?} の定義"))?;
        match def.category() {
            TypeCategory::Enum => self.kind(&def.underlying_type().ok_or("列挙の元の型")?, width, None),
            TypeCategory::Delegate => Ok(Some(Kind::Function)),
            TypeCategory::Class | TypeCategory::Interface => Ok(Some(Kind::Interface)),
            TypeCategory::Struct if def.has_attribute("NativeTypedefAttribute") => {
                let inner = def.underlying_type().ok_or("別名の元の型")?;
                let kind = self.kind(&inner, width, None)?;
                // 番地と同じ幅の整数か void* の別名は、LPARAM などの値でなければハンドル。
                let value = ["WPARAM", "LPARAM", "LRESULT"].contains(&def.name());
                Ok(match kind {
                    Some(Kind::Opaque | Kind::Signed | Kind::Unsigned) if !value => Some(Kind::Handle),
                    kind => kind,
                })
            }
            TypeCategory::Struct => Ok(None),
            TypeCategory::Attribute => Err(format!("{name:?} は属性")),
        }
    }

    /// `depth` 段の番地が指す `to` に応じた種類。
    fn target(self, to: &Type, depth: usize, outer: Option<TypeDef<'a>>) -> Result<Kind, String> {
        if depth > 1 {
            return Ok(Kind::PointerTo("p".to_owned()));
        }
        if *to == Type::Void {
            return Ok(Kind::Opaque);
        }
        Ok(match self.kind(to, Width::Wide, outer)? {
            Some(Kind::Same(_)) => Kind::Pointer,
            Some(kind) => Kind::PointerTo(kind.code()),
            None if self.same(to, outer)? => Kind::Pointer,
            None => Kind::PointerTo(match to {
                Type::ValueName(name) => name.name.clone(),
                other => return Err(format!("{other:?} を指す番地")),
            }),
        })
    }

    /// `ty` が、どちらの幅でも同じバイト列か。
    fn same(self, ty: &Type, outer: Option<TypeDef<'a>>) -> Result<bool, String> {
        if self.wide(ty, Width::Narrow, outer)? || self.wide(ty, Width::Wide, outer)? {
            return Ok(false);
        }
        let Some(fields) = self.joined(ty, outer)? else { return Ok(false) };
        Ok(self.size(ty, Width::Narrow, outer)? == self.size(ty, Width::Wide, outer)? && fields.iter().all(|field| field.narrow == field.wide))
    }

    /// `ty` の中に番地の幅の値があるか (番地の先は見ない。自分を指す構造体でも終わる)。
    fn wide(self, ty: &Type, width: Width, outer: Option<TypeDef<'a>>) -> Result<bool, String> {
        match ty {
            Type::ArrayFixed(item, _) => self.wide(item, width, outer),
            Type::ClassName(name) | Type::ValueName(name) if *name != TypeName::named("System", "Guid") => {
                let def = self.find(name, width, outer).ok_or_else(|| format!("{name:?} の定義"))?;
                match def.category() {
                    TypeCategory::Enum => Ok(false),
                    TypeCategory::Struct => def.fields().filter(|field| !field.flags().contains(FieldAttributes::Static)).try_fold(false, |wide, field| Ok(wide || self.wide(&field.ty(), width, Some(def))?)),
                    TypeCategory::Delegate | TypeCategory::Class | TypeCategory::Interface | TypeCategory::Attribute => Ok(true),
                }
            }
            Type::ISize | Type::USize | Type::FnPtr(_) | Type::Object | Type::PtrMut(..) | Type::PtrConst(..) => Ok(true),
            _ => Ok(false),
        }
    }

    /// `ty` の大きさ。
    pub fn size(self, ty: &Type, width: Width, outer: Option<TypeDef<'a>>) -> Result<Size, String> {
        Ok(self.lay(ty, width, outer)?.0)
    }

    /// `ty` の、両方の幅の欄を名前で突き合わせた並び (64 ビットの位置の順)。隣り合う同じバイト列はまとめる。
    /// 片方の幅にだけある欄か、幅で種類の違う欄があれば `None`。
    pub fn joined(self, ty: &Type, outer: Option<TypeDef<'a>>) -> Result<Option<Vec<Field>>, String> {
        let narrow = self.lay(ty, Width::Narrow, outer)?.1;
        let mut fields: Vec<Field> = Vec::new();
        let wide = self.lay(ty, Width::Wide, outer)?.1;
        if narrow.len() != wide.len() {
            return Ok(None);
        }
        for leaf in wide {
            let Some(twin) = narrow.iter().find(|twin| twin.path == leaf.path && twin.kind == leaf.kind) else { return Ok(None) };
            match fields.last_mut() {
                Some(Field { narrow, wide, kind: Kind::Same(bytes) })
                    if let Kind::Same(more) = leaf.kind
                        && *narrow + *bytes == twin.offset
                        && *wide + *bytes == leaf.offset =>
                {
                    *bytes += more;
                }
                _ => fields.push(Field { narrow: twin.offset, wide: leaf.offset, kind: leaf.kind }),
            }
        }
        Ok(Some(fields))
    }

    /// 構造体 `name` の、名前のある一番外側の欄と、32 ビットと 64 ビットの位置。
    pub fn members(self, name: &TypeName) -> Result<Vec<(String, usize, usize)>, String> {
        let at = |width| -> Result<Vec<(String, usize)>, String> {
            let leaves = self.lay(&Type::ValueName(name.clone()), width, None)?.1;
            // 配列と入れ子の構造体は、最初の欄の位置が全体の位置。
            let mut outer: Vec<(String, usize)> = leaves.iter().map(|leaf| (leaf.path.trim_start_matches('.').split(['.', '[']).next().unwrap_or_default().to_owned(), leaf.offset)).collect();
            outer.dedup_by(|next, first| next.0 == first.0);
            Ok(outer)
        };
        let wide = at(Width::Wide)?;
        let narrow = at(Width::Narrow)?;
        let named = |member: &str| !member.is_empty() && !member.starts_with("Anonymous") && member != "union";
        Ok(wide.into_iter().filter(|(member, _)| named(member)).filter_map(|(member, wide)| narrow.iter().find(|(twin, _)| *twin == member).map(|(_, narrow)| (member.clone(), *narrow, wide))).collect())
    }

    /// `ty` の大きさと欄。
    fn lay(self, ty: &Type, width: Width, outer: Option<TypeDef<'a>>) -> Result<(Size, Vec<Leaf>), String> {
        if let Some(kind) = self.kind(ty, width, outer)? {
            let size = match kind {
                Kind::Same(16) => Size { bytes: 16, align: 4 },
                Kind::Same(bytes) => Size { bytes, align: bytes },
                _ => Size { bytes: width.pointer(), align: width.pointer() },
            };
            return Ok((size, vec![Leaf { path: String::new(), offset: 0, kind }]));
        }
        match ty {
            Type::ArrayFixed(item, count) => {
                let (size, leaves) = self.lay(item, width, outer)?;
                if let [Leaf { kind: Kind::Same(bytes), .. }] = leaves.as_slice()
                    && *bytes == size.bytes
                {
                    let bytes = bytes * count;
                    return Ok((Size { bytes, align: size.align }, vec![Leaf { path: String::new(), offset: 0, kind: Kind::Same(bytes) }]));
                }
                let all = (0..*count).flat_map(|at| leaves.iter().map(move |leaf| Leaf { path: format!("[{at}]{}", leaf.path), offset: at * size.bytes + leaf.offset, kind: leaf.kind.clone() }));
                Ok((Size { bytes: size.bytes * count, align: size.align }, all.collect()))
            }
            Type::ValueName(name) => self.lay_struct(self.find(name, width, outer).ok_or_else(|| format!("{name:?} の定義"))?, width),
            other => Err(format!("{other:?} の並び")),
        }
    }

    /// 構造体か共用体の大きさと欄。
    fn lay_struct(self, def: TypeDef<'a>, width: Width) -> Result<(Size, Vec<Leaf>), String> {
        let pack = def.class_layout().map(|layout| usize::from(layout.packing_size())).filter(|pack| *pack > 0).unwrap_or(usize::MAX);
        let own = def.find_attribute("StructSizeFieldAttribute").and_then(|attribute| match attribute.value().into_iter().next() {
            Some((_, Value::Utf8(name))) => Some(name),
            _ => None,
        });
        let union = def.flags().contains(TypeAttributes::ExplicitLayout);
        let (mut end, mut align, mut leaves, mut members) = (0_usize, 1_usize, Vec::new(), Vec::new());
        for field in def.fields().filter(|field| !field.flags().contains(FieldAttributes::Static)) {
            let (size, mut inner) = self.lay(&field.ty(), width, Some(def)).map_err(|why| format!("{}.{}: {why}", def.name(), field.name()))?;
            let sizes = own.as_deref().map_or(end == 0 && !union && OWN_SIZE.contains(&field.name()), |own| own == field.name());
            if sizes
                && let [Leaf { kind: kind @ Kind::Same(4), .. }] = inner.as_mut_slice()
            {
                *kind = Kind::OwnSize;
            }
            let bound = size.align.min(pack);
            align = align.max(bound);
            let at = if union { 0 } else { end.next_multiple_of(bound) };
            end = end.max(at + size.bytes);
            if union {
                members.push((size, inner));
            } else {
                leaves.extend(inner.into_iter().map(|leaf| Leaf { path: format!(".{}{}", field.name(), leaf.path), offset: at + leaf.offset, kind: leaf.kind }));
            }
        }
        let size = Size { bytes: end.next_multiple_of(align), align };
        if union {
            leaves = vec![Leaf { path: ".union".to_owned(), offset: 0, kind: overlapped(&members, size, width) }];
        }
        Ok((size, leaves))
    }
}

/// 重なった欄 `members` を一つの種類で表す。全体を占める「どちらの幅でも同じバイト列」の欄があればそのバイト列、
/// 全て番地の幅の一語なら番地の幅の整数、他は決まらない。
fn overlapped(members: &[(Size, Vec<Leaf>)], size: Size, width: Width) -> Kind {
    let plain = |leaves: &[Leaf]| leaves.iter().all(|leaf| matches!(leaf.kind, Kind::Same(_) | Kind::OwnSize));
    let word = |(size, leaves): &(Size, Vec<Leaf>)| size.bytes == width.pointer() && matches!(leaves.as_slice(), [leaf] if !matches!(leaf.kind, Kind::Same(_) | Kind::Union));
    if members.iter().all(word) {
        return Kind::Unsigned;
    }
    if members.iter().any(|(inner, leaves)| inner.bytes == size.bytes && plain(leaves)) && members.iter().all(|(_, leaves)| plain(leaves) || word(&(Size { bytes: width.pointer(), align: 1 }, leaves.clone()))) {
        return Kind::Same(size.bytes);
    }
    Kind::Union
}
