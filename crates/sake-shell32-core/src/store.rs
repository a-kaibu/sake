//! ウィンドウのプロパティの保管所 (`SHGetPropertyStoreForWindow` の `IPropertyStore`) の中身 (guest/winprops.golden)。
//!
//! Windows 実機で測った規則:
//! - 中身はウィンドウのもので、保管所のオブジェクトは問うたびに新しい。壊した (か無い) ウィンドウの保管所は空に見え、
//!   書けない。ただし `GetCount`・`GetAt` は、オブジェクトが前に読んだ並びを答える。
//! - `GetCount` は空なら `E_FAIL` と 0。並びは書いた順。
//! - 空の文字列を書くと ERROR_INVALID_NAME で断るが、在る値は消える。
//! - 最後のエラーは、新しい鍵を書くと 2、無い鍵を読むか消すと 2、在る鍵を読むと 0、空でない並びを読み直すと 6、
//!   無いウィンドウなら 1400、他は変えない。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;

/// S_OK。
pub const S_OK: u32 = 0;
/// E_FAIL。
pub const E_FAIL: u32 = 0x8000_4005;
/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;
/// HRESULT_FROM_WIN32(ERROR_INVALID_NAME)。
pub const E_INVALID_NAME: u32 = 0x8007_007B;
/// HRESULT_FROM_WIN32(ERROR_INVALID_WINDOW_HANDLE)。
pub const E_INVALID_WINDOW: u32 = 0x8007_0578;

/// `PKEY_AppUserModel_*` の書式の GUID {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3} のバイト列。
pub const APP_USER_MODEL: [u8; 16] = [0x55, 0x28, 0x4C, 0x9F, 0x79, 0x9F, 0x39, 0x4B, 0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3];

/// 値の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// VT_LPWSTR。
    Text,
    /// VT_BOOL。
    Flag,
}

/// 測った鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Key {
    /// `PKEY_AppUserModel_*` の番号。
    id: u32,
}

impl Key {
    /// PROPERTYKEY の書式 `format` と番号 `id` の鍵。
    ///
    /// # 契約
    /// - 拒む: `AppUserModel` の 2・3・4・5 (文字列) と 8・9 (真偽) でなければ `None`
    #[must_use]
    pub fn of(format: [u8; 16], id: u32) -> Option<Self> {
        (format == APP_USER_MODEL && matches!(id, 2..=5 | 8 | 9)).then_some(Self { id })
    }

    /// 鍵の値の型。
    #[must_use]
    pub const fn kind(self) -> Kind {
        match self.id {
            8 | 9 => Kind::Flag,
            _ => Kind::Text,
        }
    }

    /// PROPERTYKEY の番号。
    #[must_use]
    pub const fn id(self) -> u32 {
        self.id
    }
}

/// 値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Value {
    /// 文字列 (終わりの 0 を含めない)。
    Text(Vec<u16>),
    /// VARIANT_BOOL (0 か 0xFFFF)。
    Flag(u16),
}

/// 呼び出しの答え: HRESULT と、変えるなら最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answered {
    /// HRESULT。
    pub result: u32,
    /// 最後のエラー (`None` なら変えない)。
    pub error: Option<WinError>,
}

const fn kept(result: u32) -> Answered {
    Answered { result, error: None }
}

const fn set_error(result: u32, error: WinError) -> Answered {
    Answered { result, error: Some(error) }
}

/// 新しい保管所のオブジェクトの番地と、そのウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// オブジェクトの番地。
    pub object: u32,
    /// ウィンドウ。
    pub window: u32,
}

/// 保管所の IUnknown のポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alias {
    /// 保管所のオブジェクト。
    pub object: u32,
    /// IUnknown のポインタ。
    pub pointer: u32,
}

/// 呼ばれた保管所と、そのウィンドウが在るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// 保管所のオブジェクト。
    pub object: u32,
    /// ウィンドウが在るか。
    pub alive: bool,
}

/// 保管所のオブジェクト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Store {
    references: u32,
    window: u32,
    /// IUnknown として渡すポインタ (問われるまで作らない)。IPropertyStore のポインタとは別 (guest/winprops.golden の qi unknown)。
    unknown: Option<u32>,
    /// 前に読んだ鍵の並び。
    seen: Vec<Key>,
}

/// 保管所のオブジェクトと、ウィンドウごとの中身。
#[derive(Debug, Default, Save)]
pub struct Stores {
    objects: BTreeMap<u32, Store>,
    windows: BTreeMap<u32, Vec<(Key, Value)>>,
    /// IUnknown のポインタから保管所へ。
    unknowns: BTreeMap<u32, u32>,
}

impl Stores {
    /// 番地 `object` の、ウィンドウ `window` の新しい保管所 (参照 1)。
    pub fn open(&mut self, Opened { object, window }: Opened) {
        self.objects.insert(object, Store { references: 1, window, unknown: None, seen: Vec::new() });
    }

    /// ポインタ `pointer` (IPropertyStore か IUnknown) の保管所。作っていなければ `None`。
    #[must_use]
    pub fn object_of(&self, pointer: u32) -> Option<u32> {
        let object = self.unknowns.get(&pointer).copied().absent(Absent::NotFound, pointer);
        self.objects.contains_key(&object).then_some(object)
    }

    /// 保管所 `object` の IUnknown のポインタ (作っていなければ `None`)。
    #[must_use]
    pub fn unknown_of(&self, object: u32) -> Option<u32> {
        self.objects.get(&object)?.unknown
    }

    /// 保管所の IUnknown のポインタを覚える。
    pub fn name_unknown(&mut self, Alias { object, pointer }: Alias) -> Option<()> {
        self.objects.get_mut(&object)?.unknown = Some(pointer);
        self.unknowns.insert(pointer, object);
        Some(())
    }

    /// 保管所 `object` のウィンドウ。作っていなければ `None`。
    #[must_use]
    pub fn window_of(&self, object: u32) -> Option<u32> {
        self.objects.get(&object).map(|store| store.window)
    }

    /// 参照を一つ増やし、増やした後の数。作っていないか数があふれれば `None`。
    pub fn add_reference(&mut self, object: u32) -> Option<u32> {
        let store = self.objects.get_mut(&object)?;
        store.references = store.references.checked_add(1)?;
        Some(store.references)
    }

    /// 参照を一つ減らし、残りの数と、0 になって空けるポインタ。作っていなければ `None`。
    pub fn release(&mut self, object: u32) -> Option<(u32, Vec<u32>)> {
        let store = self.objects.get_mut(&object)?;
        store.references = store.references.checked_sub(1)?;
        let (left, unknown) = (store.references, store.unknown);
        if left != 0 {
            return Some((left, Vec::new()));
        }
        self.objects.remove(&object);
        let freed = std::iter::once(object).chain(unknown).collect();
        if let Some(unknown) = unknown {
            self.unknowns.remove(&unknown);
        }
        Some((0, freed))
    }

    /// 在るウィンドウの鍵の並び。
    fn keys(&self, window: u32) -> Vec<Key> {
        self.windows.get(&window).into_iter().flatten().map(|(key, _)| *key).collect()
    }

    /// `GetCount`: 答えと数。
    pub fn count(&mut self, Target { object, alive }: Target) -> Option<(Answered, u32)> {
        let window = self.window_of(object)?;
        let keys = alive.then(|| self.keys(window));
        let store = self.objects.get_mut(&object)?;
        if let Some(keys) = keys {
            store.seen = keys;
        }
        let count = u32::try_from(store.seen.len()).ok()?;
        let answered = match (count, alive) {
            (0, true) => kept(E_FAIL),
            (0, false) => set_error(E_FAIL, WinError::INVALID_WINDOW_HANDLE),
            (_, true) => set_error(S_OK, WinError::INVALID_HANDLE),
            (_, false) => kept(S_OK),
        };
        Some((answered, count))
    }

    /// `GetAt`: 答えと、在れば `index` 番目の鍵。
    pub fn at(&mut self, Target { object, alive }: Target, index: u32) -> Option<(Answered, Option<Key>)> {
        let window = self.window_of(object)?;
        let keys = alive.then(|| self.keys(window));
        let store = self.objects.get_mut(&object)?;
        let reread = keys.is_some_and(|keys| {
            let stale = keys != store.seen;
            store.seen = keys;
            stale
        });
        if store.seen.is_empty() {
            let answered = if alive { kept(E_FAIL) } else { set_error(E_FAIL, WinError::INVALID_WINDOW_HANDLE) };
            return Some((answered, None));
        }
        let key = usize::try_from(index).ok().and_then(|index| store.seen.get(index)).copied();
        let result = if key.is_some() { S_OK } else { E_INVALIDARG };
        let answered = if reread { set_error(result, WinError::INVALID_HANDLE) } else { kept(result) };
        Some((answered, key))
    }

    /// `GetValue`: 答えと値 (`None` は `VT_EMPTY`)。
    #[must_use]
    pub fn get(&self, Target { object, alive }: Target, key: Key) -> Option<(Answered, Option<Value>)> {
        let window = self.window_of(object)?;
        if !alive {
            return Some((set_error(S_OK, WinError::INVALID_WINDOW_HANDLE), None));
        }
        let value = self.windows.get(&window).and_then(|properties| properties.iter().find(|(found, _)| *found == key)).map(|(_, value)| value.clone());
        let error = if value.is_some() { WinError::SUCCESS } else { WinError::FILE_NOT_FOUND };
        Some((set_error(S_OK, error), value))
    }

    /// `SetValue`: `value` が `None` (`VT_EMPTY`) なら消す。
    pub fn set(&mut self, Target { object, alive }: Target, key: Key, value: Option<Value>) -> Option<Answered> {
        let window = self.window_of(object)?;
        let Some(value) = value else {
            let properties = self.windows.get_mut(&window).filter(|_| alive);
            let removed = properties.and_then(|properties| properties.iter().position(|(found, _)| *found == key).map(|at| properties.remove(at)));
            return Some(if removed.is_some() { kept(S_OK) } else { set_error(S_OK, WinError::FILE_NOT_FOUND) });
        };
        if !alive {
            return Some(set_error(E_INVALID_WINDOW, WinError::INVALID_WINDOW_HANDLE));
        }
        if value == Value::Text(Vec::new()) {
            // 空の文字列は断るが、在る値は消える。
            if let Some(properties) = self.windows.get_mut(&window) {
                properties.retain(|(found, _)| *found != key);
            }
            return Some(set_error(E_INVALID_NAME, WinError::INVALID_NAME));
        }
        let properties = self.windows.entry(window).or_default();
        let held = properties.iter_mut().find(|(found, _)| *found == key);
        if let Some(held) = held {
            held.1 = value;
            return Some(kept(S_OK));
        }
        properties.push((key, value));
        Some(set_error(S_OK, WinError::FILE_NOT_FOUND))
    }
}

#[cfg(test)]
mod tests;
