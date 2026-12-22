//! アクセラレータの表を作る・読む・写す・消す: CreateAcceleratorTableA・CreateAcceleratorTableW・LoadAcceleratorsA・LoadAcceleratorsW・
//! CopyAcceleratorTableA・CopyAcceleratorTableW・DestroyAcceleratorTable。
//!
//! 全て Windows 実機 (guest/accel.golden・accelmake.golden、日本語版は accelmake.ja-golden) で測った:
//! - 表の文字の行は UTF-16 のキーを持つ。W の関数はキーをそのまま読み書きし、A の関数は作るときに下位のバイトだけを ANSI の一バイトとして
//!   読み ([`ansi_unit`])、写すときに ANSI のバイトへ戻す ([`ansi_key`])。仮想キーの行はどちらも変えない。
//! - 表の終わりの印 (fVirt の 0x80) と、fVirt の次の詰め物のバイトは残らない (写した詰め物は 0)。
//! - 作った表は作るたびに別のハンドルで、一度の DestroyAcceleratorTable で消える。資源の表は (モジュール, 名前) ごとに一つのハンドルで、
//!   読んだ回数だけ消して初めて消え (それまでは FALSE で、最後のエラーは変わらない)、その後に読むと新しいハンドルになる。

use std::collections::BTreeMap;

use super::FVIRTKEY;
use crate::end::End;
use crate::guest::Va;
use crate::pe::Key;
use crate::run::CodePage;
use crate::win::abi::{self, Guest};
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::best_fit;
use crate::win::kernel32::codepage::cp932::{self, Encoded, Invalid};
use crate::win::kernel32::codepage::western_unit;
use crate::win::user32::User;
use crate::win::user32::rescursor::{resource_key, table_bytes, wide_resource_key};
use crate::win::{Reply, state};

/// アクセラレータの表の資源の種類 (RT_ACCELERATOR)。
const RT_ACCELERATOR: u16 = 9;
/// 資源の一行の大きさ (fVirt・key・cmd・詰め物の 16 ビット 4 つ)。
const RESOURCE_ROW: usize = 8;
/// ゲストの ACCEL の一行の大きさ (fVirt のバイトと詰め物、key、cmd)。
const ACCEL_ROW: usize = 6;
/// 表の終わりの印 (資源の最後の行の fVirt)。
const LAST: u16 = 0x80;
/// 作るときに残る fVirt の印。
const KEPT_FLAGS: u8 = 0x7F;
/// 一つの表の最も多い行の数。
const MAX_ROWS: u32 = 0x7FFF;
/// 最初のハンドル (ウィンドウ・アイコン・カーソルの並びと重ならない奇数)。
const FIRST_ACCEL: u32 = 0x0005_0003;
/// ハンドルの間隔。
const STEP: u32 = 4;

/// アクセラレータの一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// FVIRTKEY・FNOINVERT・FSHIFT・FCONTROL・FALT の組 (終わりの印を除く)。
    pub flags: u8,
    /// 仮想キーか UTF-16 の文字。
    pub key: u16,
    /// WM_COMMAND の番号。
    pub cmd: u16,
}

/// 一つの表。
#[derive(Debug)]
struct AccelTable {
    rows: Vec<Row>,
    owner: Owner,
}

/// 表の持ち主: 消し方が違う。
#[derive(Debug)]
enum Owner {
    /// CreateAcceleratorTableA・W で作った (一度で消える)。
    Made,
    /// 資源の表。
    Resource {
        /// モジュールと名前。
        name: (u32, Key),
        /// 初めの一回の後に読んだ回数 (0 のときに消すと、表が消える)。
        again: u32,
    },
}

/// アクセラレータの表の集まり。
#[derive(Debug, Default)]
pub struct Accels {
    /// ハンドルから表へ。
    tables: BTreeMap<u32, AccelTable>,
    /// (モジュール, 名前) から共有のハンドルへ。
    loaded: BTreeMap<(u32, Key), u32>,
    next: u32,
}

/// DestroyAcceleratorTable の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dropped {
    /// 表でない値。
    Missing,
    /// 資源の表を読んだ回数が残っている。
    Shared,
    /// 消えた。
    Gone,
}

/// 次に作る表のハンドルの覚え `next` (0 は始め) から、渡すハンドルと次の覚え。
///
/// # 契約
/// - 拒む: 32 ビットを超えれば `None`
/// - 後: FIRST_ACCEL から STEP ずつ。次の覚えは渡すハンドルより大きい @kani(user_accel_handles)
///
/// 篩型で絞らない: 覚えはどの値でも (足すだけ)
#[flux_rs::spec(fn(u32) -> Option<(u32, u32)>)]
pub(super) const fn minted(next: u32) -> Option<(u32, u32)> {
    let handle = if next == 0 { FIRST_ACCEL } else { next };
    match handle.checked_add(STEP) {
        Some(next) => Some((handle, next)),
        None => None,
    }
}

impl Accels {
    /// 新しい表を新しいハンドルで覚える。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 前に返していないハンドル ([`minted`]) @test(sake::guests accelmake::the_default_host_matches_windows)
    /// - 変える: self.tables, self.next
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, Vec<Row>, Owner) -> Option<u32>)]
    fn insert(&mut self, rows: Vec<Row>, owner: Owner) -> Option<u32> {
        let (handle, next) = minted(self.next)?;
        self.next = next;
        self.tables.insert(handle, AccelTable { rows, owner });
        Some(handle)
    }

    /// 前に読んだ資源の表をもう一度読む。
    ///
    /// # 契約
    /// - 拒む: まだ読んでいない名前は `None`
    /// - 後: 生きている表なら、読んだ回数を増やしてその共有のハンドル @test(sake::guests accelmake::the_default_host_matches_windows)
    /// - 変える: self.tables
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &(u32, Key)) -> Option<u32>)]
    fn reload(&mut self, name: &(u32, Key)) -> Option<u32> {
        let handle = *self.loaded.get(name)?;
        if let Some(AccelTable { owner: Owner::Resource { again, .. }, .. }) = self.tables.get_mut(&handle) {
            *again = again.saturating_add(1);
        }
        Some(handle)
    }

    /// 表を一度消す。
    ///
    /// # 契約
    /// - 後: 作った表と、読んだ回数だけ消した資源の表は `Gone` で無くなる。読んだ回数の残る資源の表は `Shared`、表でない値は `Missing` @test(sake::guests accelmake::the_default_host_matches_windows)
    /// - 変える: self.tables, self.loaded
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Dropped)]
    fn drop_once(&mut self, handle: u32) -> Dropped {
        let Some(table) = self.tables.get_mut(&handle) else { return Dropped::Missing };
        if let Owner::Resource { name, again } = &mut table.owner {
            if let Some(left) = again.checked_sub(1) {
                *again = left;
                return Dropped::Shared;
            }
            self.loaded.remove(name);
        }
        self.tables.remove(&handle);
        Dropped::Gone
    }

    /// ハンドルの表の行。
    ///
    /// # 契約
    /// - 拒む: 表でないハンドルは `None`
    /// - 後: 生きている表なら行、他は `None` @test(sake::guests accel::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&[Row]>)]
    pub fn rows(&self, handle: u32) -> Option<&[Row]> {
        self.tables.get(&handle).map(|table| table.rows.as_slice())
    }
}

/// 資源の内容を行にする。
///
/// # 契約
/// - 拒む: 8 バイトの倍数でない、空、終わりの印の無い、終わりの印が最後の行だけでない内容、0x80 の他の上位のバイトの立つ fVirt は `End`
/// - 後: 各行の fVirt の下位のバイト (終わりの印を除く)・key・cmd @test(sake::guests accel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u8]) -> Result<Vec<Row>, End>)]
fn parse(api: &'static str, bytes: &[u8]) -> Result<Vec<Row>, End> {
    let (chunks, rest) = bytes.as_chunks::<RESOURCE_ROW>();
    if !rest.is_empty() || chunks.is_empty() {
        return Err(unsupported(api, User32Case::BrokenAcceleratorResource));
    }
    let mut rows = Vec::with_capacity(chunks.len());
    for (index, chunk) in chunks.iter().enumerate() {
        let [f0, f1, k0, k1, c0, c1, _, _] = *chunk;
        let flags = u16::from_le_bytes([f0, f1]);
        let last = index.saturating_add(1) == chunks.len();
        if (flags & LAST != 0) != last || flags & !(LAST | 0x7F) != 0 {
            return Err(unsupported(api, User32Case::BrokenAcceleratorResource));
        }
        let [low, _] = (flags & !LAST).to_le_bytes();
        rows.push(Row { flags: low, key: u16::from_le_bytes([k0, k1]), cmd: u16::from_le_bytes([c0, c1]) });
    }
    Ok(rows)
}

/// A と W の関数の、文字の行のキーの読み書きの違い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Text {
    /// UTF-16 のまま。
    Wide,
    /// この ANSI コードページ。
    Ansi(CodePage),
}

/// CreateAcceleratorTableA が覚える、ANSI の一バイト `byte` の文字の行のキー。
///
/// # 契約
/// - 後: 一バイトの文字列として UTF-16 にした単位 (932 の先頭のバイトは文字にならず 0) @kani(user_accel_ansi_unit) @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests accelmake_matches_japanese_windows)
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, u8) -> u16)]
pub(super) fn ansi_unit(pages: CodePage, byte: u8) -> u16 {
    match pages {
        CodePage::Western => western_unit(byte),
        CodePage::Japanese if cp932::is_lead(byte) => 0,
        CodePage::Japanese => cp932::decode_one(byte, &[], Invalid::Replace).map_or(0, |(unit, _)| unit),
    }
}

/// CopyAcceleratorTableA が書く、上位のバイトが `high` の UTF-16 の単位を ANSI にした `encoded` の、文字の行のキー。
///
/// # 契約
/// - 後: 一バイトの文字なら下位のバイトだけを替え (上位のバイトは UTF-16 のまま)、932 の二バイトの文字なら先頭のバイトを下位に置く。似た文字も無ければ `?` の一バイト @kani(user_accel_ansi_key) @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests accelmake_matches_japanese_windows)
///
/// 篩型で絞らない: バイトはどの値でも (写すだけ)
#[flux_rs::spec(fn(Encoded, u8) -> u16)]
pub(super) const fn ansi_key(encoded: Encoded, high: u8) -> u16 {
    u16::from_le_bytes(match encoded {
        Encoded::One(byte) => [byte, high],
        Encoded::Two(lead, trail) => [lead, trail],
        Encoded::Default => [b'?', high],
    })
}

/// CreateAcceleratorTableA・W が覚える文字の行のキー。
///
/// # 契約
/// - 後: UTF-16 はそのまま。ANSI は下位のバイトだけの [`ansi_unit`] @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests accelmake_matches_japanese_windows)
///
/// 篩型で絞らない: キーはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Text, u16) -> u16)]
fn stored_key(text: Text, key: u16) -> u16 {
    let [low, _] = key.to_le_bytes();
    match text {
        Text::Wide => key,
        Text::Ansi(pages) => ansi_unit(pages, low),
    }
}

/// CopyAcceleratorTableA・W が書く文字の行のキー。
///
/// # 契約
/// - 後: UTF-16 はそのまま。ANSI は最も近い文字の [`ansi_key`] @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests accelmake_matches_japanese_windows)
///
/// 篩型で絞らない: キーはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Text, u16) -> u16)]
fn copied_key(text: Text, key: u16) -> u16 {
    let [_, high] = key.to_le_bytes();
    match text {
        Text::Wide => key,
        Text::Ansi(CodePage::Western) => ansi_key(best_fit::western(key).map_or(Encoded::Default, Encoded::One), high),
        Text::Ansi(CodePage::Japanese) => ansi_key(cp932::encode(key, true), high),
    }
}

/// ゲストの ACCEL の一行から、覚える行。
///
/// # 契約
/// - 後: fVirt は終わりの印を除き、詰め物は捨てる。仮想キーの行のキーはそのまま、文字の行のキーは [`stored_key`] @kani(user_accel_row_round_trip) @test(sake::guests accelmake::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (写すだけ)
#[flux_rs::spec(fn(Text, [u8; _]) -> Row)]
pub(super) fn read_row(text: Text, [flags, _, k0, k1, c0, c1]: [u8; ACCEL_ROW]) -> Row {
    let key = u16::from_le_bytes([k0, k1]);
    let key = if flags & FVIRTKEY == 0 { stored_key(text, key) } else { key };
    Row { flags: flags & KEPT_FLAGS, key, cmd: u16::from_le_bytes([c0, c1]) }
}

/// 覚えた行の、ゲストの ACCEL の一行。
///
/// # 契約
/// - 後: 詰め物は 0。仮想キーの行のキーはそのまま、文字の行のキーは [`copied_key`] @kani(user_accel_row_round_trip) @test(sake::guests accelmake::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行はどの値でも (写すだけ)
#[flux_rs::spec(fn(Text, Row) -> [u8; _])]
pub(super) fn written_row(text: Text, row: Row) -> [u8; ACCEL_ROW] {
    let key = if row.flags & FVIRTKEY == 0 { copied_key(text, row.key) } else { row.key };
    let ([k0, k1], [c0, c1]) = (key.to_le_bytes(), row.cmd.to_le_bytes());
    [row.flags, 0, k0, k1, c0, c1]
}

/// 作る表の行の数。
///
/// # 契約
/// - 拒む: 0・負・32768 からは `None` (ERROR_INVALID_PARAMETER) @kani(user_accel_counts)
/// - 後: 1 から 32767 ならその数 @kani(user_accel_counts) @test(sake::guests accelmake::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<usize>)]
pub(super) fn row_count(count: u32) -> Option<usize> {
    if count == 0 || count > MAX_ROWS { None } else { Some(crate::guest::host_len(count)) }
}

/// ゲストの行 `bytes` から表を作る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `End`
/// - 後: 新しい表のハンドル。最後のエラーは変えない @test(sake::guests accelmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, &[u8]) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, bytes: &[u8]) -> Result<Reply, End> {
    let (rows, _) = bytes.as_chunks::<ACCEL_ROW>();
    let rows = rows.iter().map(|row| read_row(text, *row)).collect();
    let handle = ctx.dll_mut().accels.insert(rows, Owner::Made).ok_or(unsupported(api, User32Case::AcceleratorHandlesExhausted))?;
    Ok(Reply::Return(handle))
}

/// ANSI の行から表を作る。
///
/// # 契約
/// - 拒む: 負の数 (実機は行を読む途中で落ちる。読む番地は測っていない)、ハンドルが尽きれば `End`
/// - 後: 数が 0 と 32768 からは NULL と ERROR_INVALID_PARAMETER (行は読まない)。他は行を読んで新しい表のハンドルを返し、最後のエラーは変えない。読めない行は access violation @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests accelmake_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_accelerator_table_a(ctx: &mut Ctx<'_, '_, User>, (rows, count): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateAcceleratorTableA";
    let at = ctx.at();
    if count.cast_signed() < 0 {
        return Err(unsupported(API, User32Case::NegativeAcceleratorCount));
    }
    let Some(count) = row_count(count) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    let text = Text::Ansi(ctx.core().code_page);
    match abi::read_vec(ctx.process(), ctx.env(), Va::new(rows), count.saturating_mul(ACCEL_ROW)).or_raise(at)? {
        Ok(bytes) => create(ctx, API, text, &bytes),
        Err(reply) => Ok(reply),
    }
}

/// UTF-16 の行から表を作る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `End`
/// - 後: 数が 0・負・32768 からは NULL と ERROR_INVALID_PARAMETER (行は読まない)。他は行を読んで新しい表のハンドルを返し、最後のエラーは変えない。読めない行は NULL で、最後のエラーは変えない @test(sake::guests accelmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_accelerator_table_w(ctx: &mut Ctx<'_, '_, User>, (rows, count): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateAcceleratorTableW";
    let Some(count) = row_count(count) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    match abi::read_vec(ctx.process(), ctx.env(), Va::new(rows), count.saturating_mul(ACCEL_ROW)).or_none()? {
        Some(bytes) => create(ctx, API, Text::Wide, &bytes),
        None => Ok(Reply::Return(0)),
    }
}

/// 名前で引いた資源の表を読む。
///
/// # 契約
/// - 拒む: [`table_bytes`]・[`parse`] の拒むもの、ハンドルが尽きれば `End`
/// - 後: 在る表は (モジュール, 名前) ごとの共有のハンドルを返し、最後のエラーは変えない。無い表は NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests accel::the_default_host_matches_windows) @test(sake::guests accelmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 内容を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, Key)) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, User>, api: &'static str, name: (u32, Key)) -> Result<Reply, End> {
    if let Some(handle) = ctx.dll_mut().accels.reload(&name) {
        return Ok(Reply::Return(handle));
    }
    let (_, core, env) = ctx.parts();
    let Some(bytes) = table_bytes(core, env, api, name.0, RT_ACCELERATOR, &name.1)? else {
        return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0);
    };
    let rows = parse(api, &bytes)?;
    let accels = &mut ctx.dll_mut().accels;
    let handle = accels.insert(rows, Owner::Resource { name: (name.0, name.1.clone()), again: 0 }).ok_or(unsupported(api, User32Case::AcceleratorHandlesExhausted))?;
    accels.loaded.insert(name, handle);
    Ok(Reply::Return(handle))
}

/// 資源のアクセラレータの表を ANSI の名前で読む。
///
/// # 契約
/// - 拒む: [`resource_key`]・[`load`] の拒むものなら `End`
/// - 後: モジュールが NULL なら実行ファイル。在る表は (モジュール, 名前) ごとの共有のハンドルを返し、最後のエラーは変えない。無い表は NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests accel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前と内容を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn load_accelerators_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadAcceleratorsA";
    match resource_key(ctx, API, args)? {
        Ok(name) => load(ctx, API, name),
        Err(reply) => Ok(reply),
    }
}

/// 資源のアクセラレータの表を UTF-16 の名前で読む。
///
/// # 契約
/// - 拒む: [`wide_resource_key`]・[`load`] の拒むものなら `End`
/// - 後: LoadAcceleratorsA と同じ表なら同じハンドル。"#7" は番号 7 @test(sake::guests accelmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前と内容を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn load_accelerators_w(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadAcceleratorsW";
    match wide_resource_key(ctx, API, args)? {
        Ok(name) => load(ctx, API, name),
        Err(reply) => Ok(reply),
    }
}

/// 表の行を写す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 表でない値は 0 と ERROR_INVALID_ACCEL_HANDLE。入れ物が NULL なら (数に関わらず) 行の数。負の数と書けない入れ物は 0 と ERROR_NOACCESS。他は min(数, 行の数) の行を [`written_row`] の形で書いてその数を返す @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests accelmake_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Text, [u32; 3]) -> Result<Reply, End>)]
fn copy(ctx: &mut Ctx<'_, '_, User>, text: Text, [table, entries, count]: [u32; 3]) -> Result<Reply, End> {
    let (user, core, env) = ctx.parts();
    let Some(rows) = user.accels.rows(table) else {
        return ctx.fail(WinError::INVALID_ACCEL_HANDLE, 0);
    };
    let total = crate::guest::len32(rows.len()).ok_or(state("32 ビットを超えるアクセラレータの行の数"))?;
    if entries == 0 {
        return Ok(Reply::Return(total));
    }
    if count.cast_signed() < 0 {
        return ctx.fail(WinError::NEGATIVE_ACCEL_COUNT, 0);
    }
    let rows = rows.get(..crate::guest::host_len(count)).unwrap_or(rows);
    let bytes: Vec<u8> = rows.iter().flat_map(|row| written_row(text, *row)).collect();
    match abi::write_bytes(core.process, env, Va::new(entries), &bytes).or_fault()? {
        Ok(()) => Ok(Reply::Return(total.min(count))),
        Err(fault) => ctx.fail(WinError::of_buffer(fault), 0),
    }
}

/// 表の行を、文字のキーを ANSI にして写す。
///
/// # 契約
/// - 拒む: [`copy`] の拒むものなら `End`
/// - 後: [`copy`] を ANSI コードページで @test(sake::guests accel::the_default_host_matches_windows) @test(sake::guests accelmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`copy`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn copy_accelerator_table_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    let text = Text::Ansi(ctx.core().code_page);
    copy(ctx, text, args)
}

/// 表の行を、文字のキーを UTF-16 のまま写す。
///
/// # 契約
/// - 拒む: [`copy`] の拒むものなら `End`
/// - 後: [`copy`] を UTF-16 で @test(sake::guests accelmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`copy`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn copy_accelerator_table_w(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    copy(ctx, Text::Wide, args)
}

/// 表を消す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 作った表と、読んだ回数だけ消した資源の表は消えて TRUE。読んだ回数の残る資源の表は FALSE。どちらも最後のエラーは変えない。表でない値は FALSE と ERROR_INVALID_ACCEL_HANDLE @test(sake::guests accelmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn destroy_accelerator_table(ctx: &mut Ctx<'_, '_, User>, (table,): (u32,)) -> Result<Reply, End> {
    match ctx.dll_mut().accels.drop_once(table) {
        Dropped::Gone => Ok(Reply::Return(TRUE)),
        Dropped::Shared => Ok(Reply::Return(FALSE)),
        Dropped::Missing => ctx.fail(WinError::INVALID_ACCEL_HANDLE, FALSE),
    }
}

#[cfg(kani)]
mod proofs;
