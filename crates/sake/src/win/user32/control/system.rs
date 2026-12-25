//! 手続きがホストのシステムのクラスと、クラスの表への登録。

use super::{COMBO_PROC, CONTROL_PROC};
use crate::end::End;
use crate::win::api::Dll;
use crate::win::ctx::Ctx;
use crate::win::state;
use crate::win::user32::usage::Usage;
use crate::win::user32::{Class, Encoding, User};

/// 手続きがホストのシステムのクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemClass {
    /// #32770。
    Dialog,
    /// Button。
    Button,
    /// Edit。
    Edit,
    /// Static。
    Static,
    /// ComboBox。
    ComboBox,
    /// msctls_progress32 (comctl32)。
    Progress,
    /// RICHEDIT (riched32 の RichEdit 1.0、[`crate::win::user32::richedit`])。
    RichEdit,
    /// RichEdit20A (riched32 が一緒に読み込む riched20、[`crate::win::user32::richedit`])。
    RichEdit20A,
    /// RichEdit20W (riched20 の W 版のクラス)。
    RichEdit20W,
    /// VideoRenderer (動画を映す quartz のウィンドウ、[`crate::win::user32::screen`])。
    Screen,
}

impl SystemClass {
    /// クラスの名前 (Windows の GetClassNameA の綴り)。
    ///
    /// # 契約
    /// - 後: Windows 実機 (guest/dialog.golden の class) の綴り @test(sake::guests dialog::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Dialog => b"#32770",
            Self::Button => b"Button",
            Self::Edit => b"Edit",
            Self::Static => b"Static",
            Self::ComboBox => b"ComboBox",
            Self::Progress => b"msctls_progress32",
            Self::RichEdit => b"RICHEDIT",
            Self::RichEdit20A => b"RichEdit20A",
            Self::RichEdit20W => b"RichEdit20W",
            Self::Screen => b"VideoRenderer",
        }
    }

    /// クラスのアトム (ゲストのクラスの 0xC000 からの番号と重ならない。#32770 は名前の通り 32770)。DLL が登録する大域の
    /// クラス (RICHEDIT・RichEdit20A) はゲストのクラスと同じアトムの表から登録したときに取るので `None`。
    ///
    /// # 契約
    /// - 拒む: DLL のクラスは `None`
    /// - 後: user32 のクラスは 0xC000 より小さい、クラスごとに違う番号 @kani(user_system_class_atoms_differ)
    ///
    /// 篩型で絞らない: アトムは表の定数 (証明 user_system_class_atoms_differ が範囲を確かめる)
    #[must_use]
    pub const fn atom(self) -> Option<u16> {
        match self {
            Self::Dialog => Some(0x8002),
            Self::Button => Some(0x8080),
            Self::Edit => Some(0x8081),
            Self::Static => Some(0x8082),
            Self::ComboBox => Some(0x8085),
            Self::Progress => Some(0x80A0),
            Self::RichEdit | Self::RichEdit20A | Self::RichEdit20W | Self::Screen => None,
        }
    }

    /// ウィンドウごとの追加のバイト数 (ダイアログは DLGWINDOWEXTRA。user32 のコントロールは読ませない)。
    ///
    /// # 契約
    /// - 後: ダイアログは 30 (DWLP_MSGRESULT・DWLP_DLGPROC・DWLP_USER の 3 語と Windows の内部の欄)、RICHEDIT・RichEdit20A は 4 (guest/richedit.golden の window_extra)、他は 0 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 表の定数を返すだけ
    #[must_use]
    pub const fn window_extra(self) -> u32 {
        match self {
            Self::Dialog => 30,
            Self::RichEdit | Self::RichEdit20A | Self::RichEdit20W => 4,
            Self::Button | Self::Edit | Self::Static | Self::ComboBox | Self::Progress | Self::Screen => 0,
        }
    }
}

/// クラス `class` を (無ければ) 登録し、(アトム、手続きの番地) を返す。
///
/// # 契約
/// - 拒む: 境界の入口が尽きれば内部の不変条件の違反
/// - 後: クラスの表にシステムのクラスがあり、そのアトムと手続きの番地 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<User>, SystemClass) -> Result<(u16, u32), End>)]
pub(in crate::win::user32) fn ensure_class(ctx: &mut Ctx<'_, '_, User>, class: SystemClass) -> Result<(u16, u32), End> {
    let key = crate::win::user32::class_key(class.name().to_vec());
    let found = match class.atom() {
        Some(atom) => ctx.dll().local.classes.contains_key(&atom).then_some(atom),
        None => ctx.dll().find_class(&key, 0),
    };
    if let Some(atom) = found {
        let entry = ctx.dll().local.classes.get(&atom).ok_or(state("システムのクラスが無い"))?;
        return Ok((atom, entry.proc_addr));
    }
    let proc_addr = match class {
        SystemClass::Dialog => crate::win::user32::needs::api_gate(ctx, Dll::User32, "DefDlgProcA")?,
        SystemClass::ComboBox => crate::win::user32::needs::api_gate(ctx, Dll::Sakeuser32, COMBO_PROC)?,
        SystemClass::RichEdit => crate::win::user32::needs::api_gate(ctx, Dll::Sakeuser32, crate::win::user32::derived::RICH_EDIT_PROC)?,
        SystemClass::RichEdit20A => crate::win::user32::needs::api_gate(ctx, Dll::Sakeuser32, crate::win::user32::derived::RICH_EDIT_20_PROC)?,
        SystemClass::Button => crate::win::user32::needs::api_gate(ctx, Dll::Sakeuser32, crate::win::user32::derived::BUTTON_PROC)?,
        SystemClass::Static => crate::win::user32::needs::api_gate(ctx, Dll::Sakeuser32, crate::win::user32::derived::STATIC_PROC)?,
        SystemClass::Edit => crate::win::user32::needs::api_gate(ctx, Dll::Sakeuser32, crate::win::user32::derived::EDIT_PROC)?,
        SystemClass::Progress | SystemClass::RichEdit20W | SystemClass::Screen => crate::win::user32::needs::api_gate(ctx, Dll::Sakeuser32, CONTROL_PROC)?,
    };
    let atom = match class.atom() {
        Some(atom) => atom,
        None => ctx.dll_mut().take_atom().ok_or(End::Limit(kome::Resource::HostMemory))?,
    };
    let (style, background) = match class {
        SystemClass::RichEdit | SystemClass::RichEdit20A | SystemClass::RichEdit20W => (crate::win::user32::richedit::CLASS_STYLE, crate::win::user32::richedit::CLASS_BACKGROUND),
        SystemClass::Dialog | SystemClass::Button | SystemClass::Edit | SystemClass::Static | SystemClass::ComboBox | SystemClass::Progress | SystemClass::Screen => (0, 0),
    };
    let entry = Class {
        encoding: Encoding::Ansi, key: key.into_boxed_slice(), name: class.name().to_vec(), atom, instance: 0, proc_addr,
        style, window_extra: class.window_extra(), icons: crate::win::user32::class::icon::ClassIcons::NONE, background, cursor: 0, menu_name: None, windows: Usage::default(),
    };
    ctx.dll_mut().local.classes.insert(atom, entry);
    Ok((atom, proc_addr))
}
