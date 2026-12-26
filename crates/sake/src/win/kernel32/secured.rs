//! ファイルとフォルダーの DACL: 名前で引く対象を探し、開くのを断る。

use sake_advapi32_core::access::Desired;
use sake_advapi32_core::inherit::{ADD_FILE, ADD_FOLDER, Above, DELETE, DELETE_CHILD, FILES, LIST, Node, Opened};

use crate::end::End;
use crate::host::FoldedPath;
use crate::svc::files::SecurityRights;
use crate::win::Core;
use sake_num::{Absent, OrAbsent};

use crate::win::handles::{Handle, Object as Kernel};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::api::unsupported;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::cases::Kernel32Case;
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::look::{Looked, look};
use crate::win::Reply;

/// 名前の引数が指すファイルかフォルダー。
pub enum Object {
    /// 有る。
    There {
        /// 道筋。
        path: FoldedPath,
        /// 種類。
        node: Node,
    },
    /// 名前の誤りか、無い。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// 関数 `api` の名前の引数 `name` が指すもの。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: 有れば道筋と種類 @test(sake::guests namedsec::the_default_host_matches_windows)
pub fn object(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Object, End> {
    Ok(match look(ctx, api, name, chars)? {
        Looked::There(seen) => Object::There { path: seen.path.folded(), node: if seen.attributes & 0x10 != 0 { Node::Folder } else { Node::File } },
        Looked::Fail(error) => Object::Fail(error),
        Looked::Raise(reply) => Object::Raise(reply),
    })
}

/// ハンドルの指すもの (記述子を読み書きする相手)。
pub enum Held {
    /// 開いたファイルかフォルダー。
    File {
        /// 開いた (移したなら移した後の) 道筋。
        path: FoldedPath,
        /// 種類。
        node: Node,
        /// 記述子に触れる権利。
        rights: SecurityRights,
    },
    /// イベント。
    Event,
    /// ほかのもの。
    Other,
    /// 開いていない。
    Nothing,
}

/// ハンドル `handle` の指すもの。
///
/// # 契約
/// - 後: ファイルとフォルダーは道筋と開いたときの権利 @test(sake::guests handlesec::the_default_host_matches_windows)
#[must_use]
pub fn held(core: &Core, handle: Handle) -> Held {
    let files = &core.files;
    match core.handles.get(handle) {
        Some(Kernel::File(key)) => files.get(key).map(|file| Held::File { path: file.path().clone(), node: Node::File, rights: file.security_rights() }).absent(Absent::NotFound, Held::Nothing),
        Some(Kernel::Directory(key)) => files.directory(key).map(|directory| Held::File { path: directory.path().clone(), node: Node::Folder, rights: directory.security() }).absent(Absent::NotFound, Held::Nothing),
        Some(Kernel::Event(_)) => Held::Event,
        Some(_) => Held::Other,
        None => Held::Nothing,
    }
}

/// DACL が `path` を `opened` のように開くのを断るか。`node` は有る対象の種類で、`None` は作る。
///
/// # 契約
/// - 拒む: 判定や受け継ぐ中身を測っていない DACL と、DACL がファイルを足させないフォルダーへ作ることは `None`
/// - 後: CreateFile はいつも SYNCHRONIZE と属性を読む権利を足して求める。属性を読む権利は親を一覧でき、消す権利は親が子を
///   消せれば持つ (guest/namedsec.golden の empty.*・read.*)
pub(super) fn refuses(ctx: &Ctx<'_, '_, Kernel32>, path: &FoldedPath, node: Option<Node>, opened: Opened) -> Option<bool> {
    let elevated = ctx.core().start.elevated;
    let files = &ctx.core().files;
    // ゲストが DACL を置いていないフォルダーと対象は、断らない。
    let of_parent = |right: u32| match path.parent() {
        Some(parent) if files.governed(&parent) => files.security(&parent, Node::Folder).and_then(|record| record.grants(Desired(right), elevated)),
        Some(_) | None => Some(true),
    };
    let Some(node) = node else {
        return of_parent(ADD_FILE)?.then_some(false);
    };
    if !files.governed(path) {
        return Some(false);
    }
    let wanted = opened.wanted(Above { lists: of_parent(LIST)?, deletes: of_parent(DELETE_CHILD)? });
    Some(!files.security(path, node)?.grants(Desired(wanted), elevated)?)
}

/// ファイルを開かずに対象を使う操作。
#[derive(Clone, Copy, Debug)]
pub(super) enum Doing {
    /// ファイルを新しく置く。
    PutFile,
    /// フォルダーを作る。
    MakeFolder,
    /// 消すか移し出す。
    Remove(Node),
    /// 中身を写す。
    Read,
}

/// DACL が `path` に対する操作 `doing` を許すことを確かめる。
///
/// # 契約
/// - 拒む: DACL が操作を許さないときの答えは測っていないので `Unsupported`。判定や受け継ぐ中身を測っていない DACL も同じ
/// - 後: ゲストが DACL を置いていない対象は、いつも許す
/// - 変える: なし
pub(super) fn require(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, path: &FoldedPath, doing: Doing) -> Result<(), End> {
    let elevated = ctx.core().start.elevated;
    let files = &ctx.core().files;
    let has = |path: &FoldedPath, node: Node, right: u32| !files.governed(path) || files.security(path, node).and_then(|record| record.grants(Desired(right), elevated)) == Some(true);
    let of_parent = |right: u32| path.parent().is_none_or(|parent| has(&parent, Node::Folder, right));
    let permitted = match doing {
        Doing::PutFile => of_parent(ADD_FILE),
        Doing::MakeFolder => of_parent(ADD_FOLDER),
        Doing::Remove(node) => of_parent(DELETE_CHILD) || has(path, node, DELETE),
        Doing::Read => has(path, Node::File, FILES.read),
    };
    if permitted { Ok(()) } else { Err(unsupported(api, Kernel32Case::UnmeasuredSecurity)) }
}
