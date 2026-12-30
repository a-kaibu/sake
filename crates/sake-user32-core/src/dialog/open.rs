//! ダイアログを作る 8 つの関数の、テンプレートを読んで開き方と持ち主を決めるところ。窓を作る手順はホストの側 ([`OpenAsk::Create`])。

use sake_save::Save;
use sake_winapi::args::{Hinstance, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::portable::MessageWparam;
use sake_winapi::step::{Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::dialog::keyboard::word;
use crate::dialog::state::Mode;
use crate::restyle::WS_CHILD;
use crate::styles::WS_VISIBLE;
use crate::template::{self, Styles, Template};

/// ダイアログを作る関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Row {
    /// DialogBoxParamA。
    BoxA,
    /// DialogBoxParamW。
    BoxW,
    /// DialogBoxIndirectParamA。
    BoxIndirectA,
    /// DialogBoxIndirectParamW。
    BoxIndirectW,
    /// CreateDialogParamA。
    CreateA,
    /// CreateDialogParamW。
    CreateW,
    /// CreateDialogIndirectParamA。
    CreateIndirectA,
    /// CreateDialogIndirectParamW。
    CreateIndirectW,
}

impl Row {
    /// 開き方。
    ///
    /// # 契約
    /// - 後: DialogBox の関数はモーダル、CreateDialog の関数はモードレス @test(dialog::open::tests::the_name_decides_the_opening)
    #[must_use]
    pub const fn mode(self) -> Mode {
        match self {
            Self::BoxA | Self::BoxW | Self::BoxIndirectA | Self::BoxIndirectW => Mode::Modal,
            Self::CreateA | Self::CreateW | Self::CreateIndirectA | Self::CreateIndirectW => Mode::Modeless,
        }
    }

    /// W 版か。
    ///
    /// # 契約
    /// - 後: 名前が W で終わる関数だけ真 @test(dialog::open::tests::the_name_decides_the_opening)
    #[must_use]
    pub const fn wide(self) -> bool {
        matches!(self, Self::BoxW | Self::BoxIndirectW | Self::CreateW | Self::CreateIndirectW)
    }

    /// 関数の名前 (扱わない使い方の報告)。
    ///
    /// # 契約
    /// - 後: 表の行の名前 @test(dialog::open::tests::the_name_decides_the_opening)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::BoxA => "DialogBoxParamA",
            Self::BoxW => "DialogBoxParamW",
            Self::BoxIndirectA => "DialogBoxIndirectParamA",
            Self::BoxIndirectW => "DialogBoxIndirectParamW",
            Self::CreateA => "CreateDialogParamA",
            Self::CreateW => "CreateDialogParamW",
            Self::CreateIndirectA => "CreateDialogIndirectParamA",
            Self::CreateIndirectW => "CreateDialogIndirectParamW",
        }
    }

    /// 無い資源の名前の答え (モーダルは -1、モードレスは NULL)。
    ///
    /// # 契約
    /// - 後: モーダルは 0xFFFFFFFF、モードレスは 0 @test(dialog::open::tests::the_name_decides_the_opening)
    #[must_use]
    pub const fn missing(self) -> u32 {
        match self.mode() {
            Mode::Modal => u32::MAX,
            Mode::Modeless => 0,
        }
    }
}

/// 作るダイアログ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    /// インスタンス。
    pub instance: u32,
    /// テンプレート。
    pub template: Template,
    /// 持ち主 (親の無いウィンドウ)。子のダイアログでは親。
    pub owner: Option<Hwnd>,
    /// ダイアログの手続き。
    pub dlgproc: u32,
    /// WM_INITDIALOG の引数。
    pub param: u32,
    /// 開き方。
    pub mode: Mode,
    /// W 版の関数で開いた。
    pub wide: bool,
}

/// 呼んだ側の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Given {
    /// 関数。
    pub row: Row,
    /// モジュール。
    pub instance: u32,
    /// hWndParent。
    pub owner: Hwnd,
    /// ダイアログの手続き。
    pub dlgproc: u32,
    /// WM_INITDIALOG の引数。
    pub param: u32,
}

/// テンプレートの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// モジュール `instance` のダイアログの資源 `name`。
    Resource {
        /// 関数。
        row: Row,
        /// モジュール。
        instance: Hinstance,
        /// 資源の名前か番号。
        name: Va,
    },
    /// ゲストのメモリのテンプレート。
    Memory(Va),
}

/// ホストへの頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenAsk {
    /// テンプレートのバイトを読む。無い名前なら、エラーを置いて関数の答え ([`Row::missing`]) にする。
    Template(Source),
    /// 持ち主を決める。子のテンプレートでなければ hWndParent の一番上の親。
    Owner(Hwnd),
    /// 子のテンプレートの親を確かめる。
    Parent {
        /// 開き方。
        mode: Mode,
        /// テンプレート。
        template: Box<Template>,
        /// hWndParent。
        parent: Hwnd,
    },
    /// 持ち主を止め、窓を作り、子を作って WM_INITDIALOG を送るところから先。答えは関数の答えになる。
    Create(Box<Opening>),
}

impl Ask for OpenAsk {
    type Reply = OpenReply;
}

/// ホストからの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenReply {
    /// テンプレートのバイト。
    Template(Vec<u8>),
    /// 持ち主。
    Owner(Option<Hwnd>),
}

/// 続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Opened {
    /// テンプレートを読んだ。
    Parsing(Given),
    /// 持ち主を決めた。
    Owning(Given, Box<Template>),
    /// 作り始めた (答えはホストがそのまま返すので、戻らない)。
    Creating,
}

/// 一手の結果。
pub type Turn = Result<Step<OpenAsk, Opened>, Halt>;

fn refused(case: User32Case) -> Halt {
    Halt::Refused(case.into())
}

/// テンプレートの読み出しを頼む。
const fn start(given: Given, source: Source) -> Turn {
    Ok(Step::Ask(OpenAsk::Template(source), Opened::Parsing(given)))
}

/// 読んだテンプレートを解き、持ち主を頼む。
fn parsed(given: Given, bytes: &[u8]) -> Turn {
    let template = template::parse(bytes).map_err(|_| refused(User32Case::MalformedDialogTemplate))?;
    let ask = if template.style & WS_CHILD == 0 {
        OpenAsk::Owner(given.owner)
    } else {
        OpenAsk::Parent { mode: given.row.mode(), template: Box::new(template.clone()), parent: given.owner }
    };
    Ok(Step::Ask(ask, Opened::Owning(given, Box::new(template))))
}

/// 持ち主の決まったダイアログの扱える形を確かめ、作るのを頼む。
fn owned(given: Given, template: Template, owner: Option<Hwnd>) -> Turn {
    let mode = given.row.mode();
    // 持ち主のある見えるモードレスの箱は、活性と表示の順を測っていない。
    if mode == Mode::Modeless && owner.is_some() && template.style & (WS_VISIBLE | WS_CHILD) == WS_VISIBLE {
        return Err(refused(User32Case::DialogOwner));
    }
    if template.menu.is_some() || template.class.is_some() {
        return Err(refused(User32Case::DialogMenuOrClass));
    }
    if template.style & WS_CHILD == 0 && !super::window::measured(Styles { style: template.style, ex_style: template.ex_style }) {
        return Err(refused(User32Case::UnmeasuredDialogStyle));
    }
    let opening = Opening { instance: given.instance, template, owner, dlgproc: given.dlgproc, param: given.param, mode, wide: given.row.wide() };
    Ok(Step::Ask(OpenAsk::Create(Box::new(opening)), Opened::Creating))
}

/// 続きを進める。
fn resumed(after: Opened, reply: OpenReply) -> Turn {
    match (after, reply) {
        (Opened::Parsing(given), OpenReply::Template(bytes)) => parsed(given, &bytes),
        (Opened::Owning(given, template), OpenReply::Owner(owner)) => owned(given, *template, owner),
        (Opened::Parsing(_) | Opened::Owning(..) | Opened::Creating, OpenReply::Template(_) | OpenReply::Owner(_)) => {
            Err(Halt::Broken(sake_core::end::Broken::State("ダイアログを開く続きに違う答えが届いた")))
        }
    }
}

macro_rules! opening {
    ($($(#[$doc:meta])* $name:ident($second:ty) = $row:ident, |$instance:ident, $second_name:ident| $source:expr;)+) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (Hinstance, $second, Hwnd, Va, MessageWparam);
            type State<'a> = ();
            type Ask = OpenAsk;
            type Next = Opened;

            fn start((): (), ($instance, $second_name, owner, dlgproc, param): Self::Args) -> Turn {
                let given = Given { row: Row::$row, instance: $instance.0, owner, dlgproc: dlgproc.get(), param: word(param.0)? };
                start(given, $source)
            }

            fn resume((): (), after: Opened, reply: OpenReply) -> Turn {
                resumed(after, reply)
            }
        }
    )+};
}

opening! {
    /// `DialogBoxParamA(hInstance, lpTemplateName, hWndParent, lpDialogFunc, dwInitParam)`。
    ///
    /// # 契約
    /// - 拒む: 壊れたテンプレート、メニューかクラスのあるテンプレート、測っていない様式、持ち主のある見えるモードレスの箱
    /// - 後: ダイアログの資源を読み、持ち主 (子のテンプレートは親) を決めて作る @test(sake::guests dialog::the_default_host_matches_windows)
    DialogBoxParamA(Va) = BoxA, |instance, name| Source::Resource { row: Row::BoxA, instance, name };
    /// `DialogBoxParamW`。
    ///
    /// # 契約
    /// - 後: [`DialogBoxParamA`] の、名前を UTF-16 で読み Unicode の窓にするもの @test(sake::guests dlgwide::the_default_host_matches_windows)
    DialogBoxParamW(Va) = BoxW, |instance, name| Source::Resource { row: Row::BoxW, instance, name };
    /// `DialogBoxIndirectParamA(hInstance, hDialogTemplate, hWndParent, lpDialogFunc, dwInitParam)`。
    ///
    /// # 契約
    /// - 後: [`DialogBoxParamA`] の、テンプレートをゲストのメモリから読むもの @test(sake::guests dlgindirect::the_default_host_matches_windows)
    DialogBoxIndirectParamA(Va) = BoxIndirectA, |_instance, template| Source::Memory(template);
    /// `DialogBoxIndirectParamW`。
    ///
    /// # 契約
    /// - 後: [`DialogBoxIndirectParamA`] の Unicode の窓のもの @test(sake::guests sheetwide::the_default_host_matches_windows)
    DialogBoxIndirectParamW(Va) = BoxIndirectW, |_instance, template| Source::Memory(template);
    /// `CreateDialogParamA`。
    ///
    /// # 契約
    /// - 後: [`DialogBoxParamA`] のモードレスのもの。持ち主は止めない @test(sake::guests dlgmodeless::the_default_host_matches_windows)
    CreateDialogParamA(Va) = CreateA, |instance, name| Source::Resource { row: Row::CreateA, instance, name };
    /// `CreateDialogParamW`。
    ///
    /// # 契約
    /// - 後: [`CreateDialogParamA`] の Unicode の窓のもの @test(sake::guests dlgwide::the_default_host_matches_windows)
    CreateDialogParamW(Va) = CreateW, |instance, name| Source::Resource { row: Row::CreateW, instance, name };
    /// `CreateDialogIndirectParamA`。
    ///
    /// # 契約
    /// - 後: [`CreateDialogParamA`] の、テンプレートをゲストのメモリから読むもの @test(sake::guests dlgcreateindirect::the_default_host_matches_windows)
    CreateDialogIndirectParamA(Va) = CreateIndirectA, |_instance, template| Source::Memory(template);
    /// `CreateDialogIndirectParamW`。
    ///
    /// # 契約
    /// - 後: [`CreateDialogIndirectParamA`] の Unicode の窓のもの @test(sake::guests sheetwide::the_default_host_matches_windows)
    CreateDialogIndirectParamW(Va) = CreateIndirectW, |_instance, template| Source::Memory(template);
}

#[cfg(test)]
mod tests;
