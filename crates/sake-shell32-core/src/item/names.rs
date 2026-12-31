//! 項目の表示名 (`IShellItem::GetDisplayName`)。

use super::Item;

/// 測った表示名の形 (SIGDN)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// SIGDN_NORMALDISPLAY。
    Normal,
    /// SIGDN_PARENTRELATIVEPARSING。
    RelativeParsing,
    /// SIGDN_DESKTOPABSOLUTEPARSING。
    AbsoluteParsing,
    /// SIGDN_PARENTRELATIVEEDITING。
    RelativeEditing,
    /// SIGDN_DESKTOPABSOLUTEEDITING。
    AbsoluteEditing,
    /// SIGDN_FILESYSPATH。
    FileSystem,
    /// SIGDN_URL。
    Url,
    /// SIGDN_PARENTRELATIVEFORADDRESSBAR。
    AddressBar,
    /// SIGDN_PARENTRELATIVE。
    Relative,
    /// SIGDN_PARENTRELATIVEFORUI。
    RelativeForUi,
}

impl Form {
    /// SIGDN の値の形。
    ///
    /// # 契約
    /// - 拒む: 測っていない値は `None`
    #[must_use]
    pub const fn of(value: u32) -> Option<Self> {
        match value {
            0 => Some(Form::Normal),
            0x8001_8001 => Some(Form::RelativeParsing),
            0x8002_8000 => Some(Form::AbsoluteParsing),
            0x8003_1001 => Some(Form::RelativeEditing),
            0x8004_C000 => Some(Form::AbsoluteEditing),
            0x8005_8000 => Some(Form::FileSystem),
            0x8006_8000 => Some(Form::Url),
            0x8007_C001 => Some(Form::AddressBar),
            0x8008_0001 => Some(Form::Relative),
            0x8009_4001 => Some(Form::RelativeForUi),
            _ => None,
        }
    }
}

/// 表示名を答えない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameError {
    /// この HRESULT を返す。
    Result(u32),
    /// 測っていない拡張子の表示。
    Extension,
    /// 測っていない形の URL の名前か、デスクトップの測っていない形。
    Unmeasured,
}

/// 表示名で隠すと測った拡張子。
pub(crate) const HIDDEN: &str = "txt log ini inf xml json htm html url lnk exe bat cmd com reg bmp png jpg jpeg gif tif wav mp3 mid avi mpg mp4 wmv \
    zip cab pdf chm hlp ttf otf ttc fon msi msp scr vbs ps1 7z rar gz tar iso img vhd theme ani wma flac m4a mkv mov svg css msc pif evtx nfo mht \
    xps dib jfif emf wmf cat cer crt pfx";
/// 表示名に出すと測った拡張子。
pub(crate) const SHOWN: &str = "dat bin tmp bak cfg csv dll sys ico ogg rtf doc sav cpl ocx drv js wsf py c h cpp md yml cur webm webp heic dmp odt \
    docx xlsx xls ppt tlb lib obj pdb manifest mui nls gmz dll2 zzq";

/// 拡張子 `extension` (点を含まない) が `list` (空白で区切る) にあるか。
pub(crate) fn listed(list: &str, extension: &[u16]) -> bool {
    list.split_ascii_whitespace().any(|known| {
        known.len() == extension.len() && extension.iter().zip(known.bytes()).all(|(&unit, byte)| u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte)))
    })
}

/// 名前 `name` の拡張子の前の点の位置 (先頭の点は拡張子にしない)。
pub(crate) fn dot(name: &[u16]) -> Option<usize> {
    name.iter().rposition(|&unit| unit == u16::from(b'.')).filter(|&at| at > 0)
}

/// 隠した後のファイル名。
pub(crate) fn file_shown(name: &[u16]) -> Result<Vec<u16>, NameError> {
    let Some(at) = dot(name) else {
        return Ok(name.to_vec());
    };
    let Some((stem, extension)) = name.split_at_checked(at) else {
        return Err(NameError::Extension);
    };
    let extension = extension.get(1..).ok_or(NameError::Extension)?;
    if listed(HIDDEN, extension) {
        Ok(stem.to_vec())
    } else if listed(SHOWN, extension) {
        Ok(name.to_vec())
    } else {
        Err(NameError::Extension)
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `C:\` に `parts` を `\` でつないだ道筋。
pub(super) fn full(parts: &[Vec<u16>]) -> Vec<u16> {
    let mut path = wide("C:\\");
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            path.push(u16::from(b'\\'));
        }
        path.extend_from_slice(part);
    }
    path
}

/// `file:///C:/…` の名前。URL で別の文字に書く文字があれば `Unmeasured`。
fn url(parts: &[Vec<u16>]) -> Result<Vec<u16>, NameError> {
    let mut url = wide("file:///C:/");
    for (index, part) in parts.iter().enumerate() {
        let plain = |&unit: &u16| u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphanumeric() || b"._-~".contains(&byte));
        if !part.iter().all(plain) {
            return Err(NameError::Unmeasured);
        }
        if index > 0 {
            url.push(u16::from(b'/'));
        }
        url.extend_from_slice(part);
    }
    Ok(url)
}

/// PC の表示名。
fn computer(form: Form) -> Result<Vec<u16>, NameError> {
    match form {
        Form::RelativeParsing | Form::AbsoluteParsing => Ok(wide(super::parse::COMPUTER)),
        Form::FileSystem => Err(NameError::Result(super::E_INVALIDARG)),
        Form::Url => Err(NameError::Result(super::E_NOTIMPL)),
        Form::Normal | Form::RelativeEditing | Form::AbsoluteEditing | Form::AddressBar | Form::Relative | Form::RelativeForUi => Ok(wide("This PC")),
    }
}

/// C: の根の表示名。
fn drive(form: Form) -> Result<Vec<u16>, NameError> {
    Ok(wide(match form {
        Form::Normal | Form::Relative | Form::RelativeForUi => "Windows (C:)",
        Form::RelativeParsing | Form::AddressBar => "C:",
        Form::RelativeEditing => "Windows",
        Form::AbsoluteParsing | Form::AbsoluteEditing | Form::FileSystem => "C:\\",
        Form::Url => "file:///C:/",
    }))
}

/// 項目 `item` の表示名。`folder` はフォルダーか、`desktop` はデスクトップのフォルダーの道筋。
///
/// # 契約
/// - 拒む: 測っていない拡張子・URL の文字・デスクトップの形は `Err`
/// - 後: ファイルは知っている種類の拡張子を隠し、解析の形は完全な道筋 @test(tests::a_name_keeps_its_stem)
pub fn display_name(item: &Item, folder: bool, desktop: &[u16], form: Form) -> Result<Vec<u16>, NameError> {
    match item {
        Item::Computer => computer(form),
        Item::Drive => drive(form),
        Item::Desktop => match form {
            Form::Normal => Ok(wide("Desktop")),
            Form::AbsoluteParsing => Ok(desktop.to_vec()),
            Form::RelativeParsing | Form::RelativeEditing | Form::AbsoluteEditing | Form::FileSystem | Form::Url | Form::AddressBar | Form::Relative | Form::RelativeForUi => Err(NameError::Unmeasured),
        },
        Item::Node(parts) => {
            let name = parts.last().ok_or(NameError::Unmeasured)?;
            match form {
                Form::Normal | Form::RelativeEditing | Form::Relative | Form::RelativeForUi => {
                    if folder {
                        Ok(name.clone())
                    } else {
                        file_shown(name)
                    }
                }
                Form::RelativeParsing | Form::AddressBar => Ok(name.clone()),
                Form::AbsoluteParsing | Form::AbsoluteEditing | Form::FileSystem => Ok(full(parts)),
                Form::Url => url(parts),
            }
        }
    }
}
