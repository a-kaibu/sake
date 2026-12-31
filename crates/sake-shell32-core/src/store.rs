//! ウィンドウのプロパティの保管所 (`SHGetPropertyStoreForWindow` の `IPropertyStore`) の中身 (guest/winprops.golden)。
//!
//! Windows 実機で測った規則:
//! - 中身はウィンドウのもので、保管所のオブジェクトは問うたびに新しい。壊した (か無い) ウィンドウの保管所は空に見え、
//!   書けない。ただし `GetCount`・`GetAt` は、オブジェクトが前に読んだ並びを答える。
//! - `GetCount` は空なら `E_FAIL` と 0。並びは書いた順。
//! - 空の文字列を書くと ERROR_INVALID_NAME で断るが、在る値は消える。
//! - 最後のエラーは、新しい鍵を書くと 2、無い鍵を読むか消すと 2、在る鍵を読むと 0、空でない並びを読み直すと 6、
//!   無いウィンドウなら 1400、他は変えない。

pub mod calls;

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use crate::objects::Objects;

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

/// `PKEY_AppUserModel_*` の書式の GUID {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3} の 4 語。
pub const APP_USER_MODEL: [u32; 4] = [0x9F4C_2855, 0x4B39_9F79, 0xD4E1_D0A8, 0xF3D5_E12D];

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
    pub fn of(format: [u32; 4], id: u32) -> Option<Self> {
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
pub struct Store {
    window: u32,
    /// 前に読んだ鍵の並び。
    seen: Vec<Key>,
}

impl Store {
    /// ウィンドウ `window` の新しい保管所。
    #[must_use]
    pub const fn of(window: u32) -> Self {
        Self { window, seen: Vec::new() }
    }
}

/// 保管所のオブジェクトと、ウィンドウごとの中身。
#[derive(Debug, Default, Save)]
pub struct Stores {
    /// 保管所のオブジェクト。IUnknown のポインタは IPropertyStore のポインタとは別 (guest/winprops.golden の qi unknown)。
    pub objects: Objects<Store>,
    windows: BTreeMap<u32, Vec<(Key, Value)>>,
}

impl Stores {
    /// 保管所 `object` のウィンドウ。作っていなければ `None`。
    #[must_use]
    pub fn window_of(&self, object: u32) -> Option<u32> {
        self.objects.get(object).map(|store| store.window)
    }

    /// 在るウィンドウの鍵の並び。
    fn keys(&self, window: u32) -> Vec<Key> {
        self.windows.get(&window).into_iter().flatten().map(|(key, _)| *key).collect()
    }

    /// `GetCount`: 答えと数。
    pub fn count(&mut self, Target { object, alive }: Target) -> Option<(Answer, u32)> {
        let window = self.window_of(object)?;
        let keys = alive.then(|| self.keys(window));
        let store = self.objects.get_mut(object)?;
        if let Some(keys) = keys {
            store.seen = keys;
        }
        let count = u32::try_from(store.seen.len()).ok()?;
        let answered = match (count, alive) {
            (0, true) => Answer::new(E_FAIL),
            (0, false) => Answer::fail(WinError::INVALID_WINDOW_HANDLE, E_FAIL),
            (_, true) => Answer::fail(WinError::INVALID_HANDLE, S_OK),
            (_, false) => Answer::new(S_OK),
        };
        Some((answered, count))
    }

    /// `GetAt`: 答えと、在れば `index` 番目の鍵。
    pub fn at(&mut self, Target { object, alive }: Target, index: u32) -> Option<(Answer, Option<Key>)> {
        let window = self.window_of(object)?;
        let keys = alive.then(|| self.keys(window));
        let store = self.objects.get_mut(object)?;
        let reread = keys.is_some_and(|keys| {
            let stale = keys != store.seen;
            store.seen = keys;
            stale
        });
        if store.seen.is_empty() {
            let answered = if alive { Answer::new(E_FAIL) } else { Answer::fail(WinError::INVALID_WINDOW_HANDLE, E_FAIL) };
            return Some((answered, None));
        }
        let key = usize::try_from(index).ok().and_then(|index| store.seen.get(index)).copied();
        let result = if key.is_some() { S_OK } else { E_INVALIDARG };
        let answered = if reread { Answer::fail(WinError::INVALID_HANDLE, result) } else { Answer::new(result) };
        Some((answered, key))
    }

    /// `GetValue`: 答えと値 (`None` は `VT_EMPTY`)。
    #[must_use]
    pub fn get(&self, Target { object, alive }: Target, key: Key) -> Option<(Answer, Option<Value>)> {
        let window = self.window_of(object)?;
        if !alive {
            return Some((Answer::fail(WinError::INVALID_WINDOW_HANDLE, S_OK), None));
        }
        let value = self.windows.get(&window).and_then(|properties| properties.iter().find(|(found, _)| *found == key)).map(|(_, value)| value.clone());
        let error = if value.is_some() { WinError::SUCCESS } else { WinError::FILE_NOT_FOUND };
        Some((Answer::fail(error, S_OK), value))
    }

    /// `SetValue`: `value` が `None` (`VT_EMPTY`) なら消す。
    pub fn set(&mut self, Target { object, alive }: Target, key: Key, value: Option<Value>) -> Option<Answer> {
        let window = self.window_of(object)?;
        let Some(value) = value else {
            let properties = self.windows.get_mut(&window).filter(|_| alive);
            let removed = properties.and_then(|properties| properties.iter().position(|(found, _)| *found == key).map(|at| properties.remove(at)));
            return Some(if removed.is_some() { Answer::new(S_OK) } else { Answer::fail(WinError::FILE_NOT_FOUND, S_OK) });
        };
        if !alive {
            return Some(Answer::fail(WinError::INVALID_WINDOW_HANDLE, E_INVALID_WINDOW));
        }
        if value == Value::Text(Vec::new()) {
            // 空の文字列は断るが、在る値は消える。
            if let Some(properties) = self.windows.get_mut(&window) {
                properties.retain(|(found, _)| *found != key);
            }
            return Some(Answer::fail(WinError::INVALID_NAME, E_INVALID_NAME));
        }
        let properties = self.windows.entry(window).or_default();
        let held = properties.iter_mut().find(|(found, _)| *found == key);
        if let Some(held) = held {
            held.1 = value;
            return Some(Answer::new(S_OK));
        }
        properties.push((key, value));
        Some(Answer::fail(WinError::FILE_NOT_FOUND, S_OK))
    }
}

#[cfg(test)]
mod tests;
