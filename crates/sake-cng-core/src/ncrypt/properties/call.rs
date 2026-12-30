//! プロパティの関数の引数・答えと、ハンドルより後の引数の確かめ。

use crate::Pointers;
use super::{NULL_WITH_SIZE, PERSIST, PERSIST_ONLY, Property};
use crate::Output;
use crate::ncrypt::{BUFFER_TOO_SMALL, NOT_FOUND_PROPERTY, SILENT};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER, SUCCESS};

/// `NCryptGetProperty` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Query {
    /// プログラムの番地の幅 (ハンドルが値のプロパティの大きさ)。
    pub pointers: Pointers,
    /// pszProperty。NULL は `None`。
    pub property: Option<Property>,
    /// 出力先の大きさ。出力先が NULL なら `None`。
    pub room: Option<usize>,
    /// cbOutput。
    pub size: usize,
    /// pcbResult が NULL でないか。
    pub counted: bool,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptSetProperty` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Change<'a> {
    /// pszProperty。NULL は `None`。
    pub property: Option<Property>,
    /// pbInput。NULL は `None`。
    pub value: Option<&'a [u8]>,
    /// cbInput。
    pub size: usize,
    /// dwFlags。
    pub flags: u32,
}

/// 最後のエラーへの書き込み。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastError {
    /// ERROR_SUCCESS にする。
    Cleared,
    /// ERROR_INVALID_SECURITY_DESCR にする。
    BadSecurityDescriptor,
}

/// プロパティの関数の答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// SECURITY_STATUS と、pcbResult の大きさと出力先のバイト。
    pub output: Output,
    /// 最後のエラー (書き換えるときだけ)。
    pub last_error: Option<LastError>,
}

impl Reading {
    /// 何も書かない答え。
    pub(super) const fn status(status: u32, length: Option<usize>) -> Self {
        Self { output: Output { status, length, bytes: None }, last_error: None }
    }

    /// 値 `bytes` の、大きさ `room` の出力先への答え。
    pub(super) fn value(bytes: Vec<u8>, room: Option<usize>) -> Self {
        match room {
            Some(room) if room < bytes.len() => Self::status(BUFFER_TOO_SMALL, Some(bytes.len())),
            Some(_) => Self { output: Output { status: SUCCESS, length: Some(bytes.len()), bytes: Some(bytes) }, last_error: None },
            None => Self::status(SUCCESS, Some(bytes.len())),
        }
    }
}

/// `NCryptGetProperty` の、ハンドルより後の引数の確かめ: 断る答えか、調べるプロパティ。`None` は測っていない旗。
pub(super) const fn asked(Query { pointers: _, property, room, size, counted, flags }: Query) -> Option<Result<Property, Reading>> {
    let Some(property) = property else { return Some(Err(Reading::status(INVALID_PARAMETER, None))) };
    if !counted {
        return Some(Err(Reading::status(INVALID_PARAMETER, None)));
    }
    match flags & !SILENT {
        0 => {}
        PERSIST_ONLY => return Some(Err(Reading::status(NOT_FOUND_PROPERTY, Some(0)))),
        PERSIST | 1 => return Some(Err(Reading::status(BAD_FLAGS, Some(0)))),
        _ => return None,
    }
    if room.is_none() && size != 0 {
        return Some(Err(Reading::status(NULL_WITH_SIZE, Some(0))));
    }
    Some(Ok(property))
}

/// `NCryptSetProperty` の、ハンドルより後の引数の確かめ: 断る答えか、書くプロパティとバイト。`None` は測っていない使い方。
pub(super) fn given(Change { property, value, size, flags }: Change<'_>) -> Option<Result<(Property, &[u8]), Reading>> {
    let refused = |status| Some(Err(Reading::status(status, None)));
    let Some(property) = property else { return refused(INVALID_PARAMETER) };
    match flags & !(SILENT | PERSIST) {
        0 => {}
        1 => return refused(BAD_FLAGS),
        _ => return None,
    }
    match value {
        Some(value) => Some(Ok((property, value))),
        None if size != 0 => refused(NULL_WITH_SIZE),
        None => None,
    }
}

/// NULL のハンドルへのプロパティの関数の答え。
///
/// # 契約
/// - 後: NTE_INVALID_HANDLE で何も書かない @test(a_provider_answers_every_property) @test(sake::guests ncryptprop::the_default_host_matches_windows)
#[must_use]
pub const fn null_object() -> Reading {
    Reading::status(INVALID_HANDLE, None)
}
