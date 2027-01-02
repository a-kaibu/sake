//! `CreateFileA`・`CreateFileW`・`CreateFile2`。

use sake_advapi32_core::inherit::{Node, Opened as Wanted};
use sake_host::{FoldedPath, HostPath, OpenHow, Opened, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::{Attributes, Marks};
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::files::open::{Asked, BACKUP_SEMANTICS, CREATE_ALWAYS, DELETE_ON_CLOSE, OPEN_ALWAYS, OPEN_EXISTING, OVERLAPPED, TRUNCATE_EXISTING, marks_after, plain_attributes, refused as marks_refuse, rights, undeletable};
use sake_kernel32_core::pipe::naming::open::{PipeOpen};
use sake_winapi::args::{AccessMask, Flags, Handle, Number};
use sake_winapi::error::{INVALID_HANDLE_VALUE, WinError};
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::security::inherits;
use sake_winapi::step::{Answer, Halt};

use super::rules::{DEVICE_ACCESS, DEVICE_SHARES, disposition, open_error, refuses, sharing};
use super::{Creating, Entering};
use crate::files::{Opening, obstacle_error};
use crate::path::absent_device;
use crate::path::reading::read_path;
use crate::path::MAX_PATH_CHARS;
use crate::relocating::rules::USER_MAPPED_FILE;
use crate::relocating::{length_before, length_of};
use crate::stamps::{Entry, Pinned};
use crate::volume::Kind;
use crate::watches::{Kinds, emptied};

/// CREATEFILE2_EXTENDED_PARAMETERS のバイト数。これより小さい大きさを言う引数は断る (guest/create2.golden の size)。
const EXTENDED_SIZE: u32 = 24;

/// CreateFileA と W の引数: 名前・権利・共有・安全性・開き方・旗・テンプレート。
pub type CreateArgs = (Va, AccessMask, Flags, SecurityIn, Number, Flags, Handle);

const fn invalid(error: WinError) -> Answer {
    Answer::fail(error, INVALID_HANDLE_VALUE)
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 開くと決まったファイル。
struct Plan {
    path: HostPath,
    folded: FoldedPath,
    opening: Opening,
    how: OpenHow,
    asked: Asked,
    before: Option<Marks>,
}

/// `CreateFile2(名前, 権利, 共有, 開き方, 余分の引数)`。余分の引数 (CREATEFILE2_EXTENDED_PARAMETERS、NULL なら無し) の属性と旗を
/// 一つにし、CreateFileW と同じに開く。
///
/// # Errors
/// [`create_file`] の拒むもの。
pub fn create_file_2(state: &mut dyn Creating, (name, access, share, how, extended): (Va, AccessMask, Flags, Number, Va)) -> Result<Answer, Halt> {
    let [size, attributes, flags, _quality, security, template] = if extended.get() == 0 { [EXTENDED_SIZE, 0, 0, 0, 0, 0] } else { state.guest().words::<6>(extended)? };
    if size < EXTENDED_SIZE {
        return Ok(invalid(WinError::INVALID_PARAMETER));
    }
    create_file(state, Encoding::Wide, (name, access, share, SecurityIn::narrow(Va::new(security)), how, Flags(attributes | flags), Handle(template)))
}

/// `CreateFileA` (名前は既定の ANSI コードページ)。
///
/// # Errors
/// [`create_file`] の拒むもの。
pub fn create_file_a(state: &mut dyn Creating, args: CreateArgs) -> Result<Answer, Halt> {
    create_file(state, Encoding::Ansi, args)
}

/// `CreateFileW`。
///
/// # Errors
/// [`create_file`] の拒むもの。
pub fn create_file_w(state: &mut dyn Creating, args: CreateArgs) -> Result<Answer, Halt> {
    create_file(state, Encoding::Wide, args)
}

/// A 版か W 版の CreateFile。
///
/// SECURITY_ATTRIBUTES の継承の印を作ったハンドルに付ける (他は NULL と同じ、guest/filesec.golden)。A 版で、共有の読み書きか
/// 読み込みだけと OPEN_EXISTING で読み書き・読むだけ・権利 0 で開く、無いと測ったデバイス (`\\\\.\\SICE` など) は
/// INVALID_HANDLE_VALUE と ERROR_FILE_NOT_FOUND (guest/devopen.golden・guest/devshare.golden)。読み取り専用のファイルを
/// 書くか置き換える、隠しかシステムのファイルをその属性を渡さずに CREATE_ALWAYS で開くなら ERROR_ACCESS_DENIED (共有の
/// 衝突より先、guest/fileattr.golden)。写像の残るファイルを CREATE_ALWAYS・TRUNCATE_EXISTING で開くなら
/// ERROR_USER_MAPPED_FILE (guest/filemapro.golden)。消えるのを待つファイルか、閉じると消えるファイルとして読み取り専用の
/// ものを開くか作るなら ERROR_ACCESS_DENIED (guest/closedel.golden)。不正な開き方・道筋・共有の衝突・開けない記憶域の答えは
/// Windows と同じ最後のエラーで INVALID_HANDLE_VALUE。他はファイルを開いて表とハンドルに登録し、前からあれば
/// ERROR_ALREADY_EXISTS (CREATE_ALWAYS・OPEN_ALWAYS)、他は 0 を最後のエラーにしてハンドルを返す。名前を読み、共有の衝突を
/// 確かめてから記憶域で開き、表に登録してからハンドルを作る。
///
/// # Errors
/// 読めない SECURITY_ATTRIBUTES、テンプレート、測った属性と旗以外、拒む権利と共有、書けない TRUNCATE_EXISTING、
/// [`read_path`] の拒む名前、写さない記憶域の失敗、ハンドルが尽きること。
pub fn create_file(state: &mut dyn Creating, chars: Encoding, (name, access, share, security, how, flags, template): CreateArgs) -> Result<Answer, Halt> {
    let inherit = !security.is_null() && inherits(state.guest(), security)?;
    if template.0 != 0 {
        return Err(refused(Kernel32Case::TemplateFile));
    }
    let asked = PipeOpen { name, access, inherit, how, flags };
    if let Some(answer) = state.open_pipe(chars, asked)? {
        return Ok(answer);
    }
    if !plain_attributes(flags.0) {
        return Err(refused(Kernel32Case::OtherFileAttributes));
    }
    if name.get() == 0 {
        return Ok(invalid(WinError::PATH_NOT_FOUND));
    }
    // 無いデバイスは、権利 0 でも開き方を確かめる前に ERROR_FILE_NOT_FOUND (guest/devopen.golden・guest/devshare.golden)。
    // 測ったのは A 版の読み書き・読むだけ・権利 0 を、共有の読み書きか読み込みだけと OPEN_EXISTING で開くとき。
    if chars == Encoding::Ansi && how.0 == OPEN_EXISTING && DEVICE_SHARES.contains(&share.0) && DEVICE_ACCESS.contains(&access.0) {
        let bytes = state.guest().short_c_string(name, MAX_PATH_CHARS)?.ok_or_else(|| refused(Kernel32Case::NameOverMaxPath))?;
        if absent_device(&bytes) {
            return Ok(invalid(WinError::FILE_NOT_FOUND));
        }
    }
    let vanishes = flags.0 & DELETE_ON_CLOSE != 0;
    let desired = access.0;
    let access = rights(desired, vanishes).ok_or_else(|| refused(Kernel32Case::OtherAccess))?;
    let share = sharing(share.0).ok_or_else(|| refused(Kernel32Case::OtherShareMode))?;
    let Some((create, truncate)) = disposition(how.0) else {
        return Ok(invalid(WinError::INVALID_PARAMETER));
    };
    if how.0 == TRUNCATE_EXISTING && !access.write {
        return Err(refused(Kernel32Case::TruncateWithoutWrite));
    }
    let path = match read_path(state, name, chars)? {
        Ok((path, _)) => path,
        Err(error) => return Ok(invalid(error)),
    };
    let folded = path.folded();
    let before = state.remembered(&folded);
    let asked = Asked { how: how.0, flags: flags.0 };
    if marks_refuse(before, access.write, asked) {
        return Ok(invalid(WinError::ACCESS_DENIED));
    }
    if vanishes && undeletable(before, length_of(state, &path).is_err(), asked) {
        return Ok(invalid(WinError::ACCESS_DENIED));
    }
    if state.table().secured() && denied(state, &path, Wanted { desired, vanishes, truncates: truncate })? {
        return Ok(invalid(WinError::ACCESS_DENIED));
    }
    let opening = Opening { access, share, vanishes };
    if let Some(obstacle) = state.obstacle(&folded, opening) {
        return Ok(invalid(obstacle_error(obstacle)));
    }
    let how = OpenHow { read: opening.reads_host(), write: access.write, create, truncate };
    let answer = open_planned(state, Plan { path, folded, opening, how, asked, before })?;
    Ok(match answer {
        Ok((handle, key, reopened)) => {
            if flags.0 & OVERLAPPED != 0 {
                state.made_overlapped(key)?;
            }
            state.inherit(handle, inherit);
            let error = if reopened { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
            Answer { error: Some(error), ..Answer::new(handle.0) }
        }
        Err(answer) => answer,
    })
}

/// DACL が開くのを断るか。
fn denied(state: &mut dyn Creating, path: &HostPath, wanted: Wanted) -> Result<bool, Halt> {
    let node = match length_of(state, path) {
        Ok(_) => Some(Node::File),
        Err(StorageError::IsDirectory) => Some(Node::Folder),
        Err(_) => None,
    };
    let elevated = state.elevated();
    refuses(state.table(), elevated, &path.folded(), node, wanted).ok_or_else(|| refused(Kernel32Case::UnmeasuredSecurity))
}

/// 開いたハンドルと表の鍵と、前から在ったものを開き直したか。開けなければ答え。
type Entered = Result<(Handle, crate::files::FileKey, bool), Answer>;

/// 確かめを終えたファイルを記憶域で開き、印と通知と時刻を直して登録する。
fn open_planned(state: &mut dyn Creating, plan: Plan) -> Result<Entered, Halt> {
    let Plan { path, folded, opening, how, asked, before } = plan;
    // TRUNCATE_EXISTING は、もう空のファイルの時刻を動かさない (guest/filetimes.golden の truncate_existing)。
    let stamped = asked.how != TRUNCATE_EXISTING || length_of(state, &path) != Ok(0);
    // 写像の残るファイルは切り詰めない (guest/filemapro.golden の always・truncate)。
    if how.truncate && state.mapped(&folded).is_some() {
        return Ok(Err(invalid(USER_MAPPED_FILE)));
    }
    let length = if how.truncate { length_before(state, &path)? } else { None };
    let opened = match state.open_stored(&path, how) {
        Ok(opened) => opened,
        // FILE_FLAG_BACKUP_SEMANTICS を付けると、開くか開くか作るならディレクトリのハンドルになり、
        // 作り直しは在ると答え、切り詰めは引数の誤りになる (guest/dirhandle.golden の how・truncate)。
        Err(StorageError::IsDirectory) if asked.flags & BACKUP_SEMANTICS != 0 => return directory(state, folded, opening, asked.how),
        Err(error) => return match open_error(error) {
            Some(guest) => Ok(Err(invalid(guest))),
            None => Err(Halt::Storage(error)),
        },
    };
    marked(state, &folded, (before, length), &opened, asked)?;
    if stamped && (!opened.existed || how.truncate) {
        // 作ったか切り詰めたファイルの時刻は今 (CREATE_ALWAYS は前の作った時刻を残す、guest/filetimes.golden)。
        let now = state.clock();
        if opened.existed {
            state.table().wrote(&folded, now, Pinned::default());
        } else {
            state.table().born(folded.clone(), Entry::File, now);
        }
    }
    if opened.linked {
        // 前の実行で作られたリンクも、他の名前で開くか聞くときに見分けられるようにする。
        state.met_link(&folded, opened.len);
    }
    let (handle, key) = state.register(Entering { file: opened.file, len: opened.len }, folded, opening)?;
    let reopened = opened.existed && (asked.how == CREATE_ALWAYS || asked.how == OPEN_ALWAYS);
    Ok(Ok((handle, key, reopened)))
}

/// ディレクトリを開くときの答え。
fn directory(state: &mut dyn Creating, folded: FoldedPath, opening: Opening, how: u32) -> Result<Entered, Halt> {
    let error = match how {
        OPEN_EXISTING | OPEN_ALWAYS => {
            if opening.vanishes {
                return Err(refused(Kernel32Case::DirectoryHandle));
            }
            let handle = state.directory_handle(folded, opening)?;
            let error = if how == OPEN_ALWAYS { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
            return Ok(Err(Answer { error: Some(error), ..Answer::new(handle.0) }));
        }
        TRUNCATE_EXISTING => WinError::INVALID_PARAMETER,
        _ => WinError::FILE_EXISTS,
    };
    Ok(Err(invalid(error)))
}

/// 開いた後の印を付けて、変化を知らせる。
fn marked(state: &mut dyn Creating, folded: &FoldedPath, (before, length): (Option<Marks>, Option<u64>), opened: &Opened, asked: Asked) -> Result<(), Halt> {
    let Some(marks) = marks_after(before, opened.existed, asked) else { return Ok(()) };
    state.keep(folded.clone(), Marks::File(marks));
    if !opened.existed {
        return state.created(folded, Kind::File);
    }
    let Some(length) = length else { return Ok(()) };
    let kinds = if asked.how == CREATE_ALWAYS {
        emptied(length)
    } else {
        // 空のファイルの切り詰めは何も変えない (guest/chgkinds.golden の open.truncate.empty・open.truncate)。
        let archived = marks != Marks::file_or(before, Attributes::FRESH_FILE);
        Kinds::SIZE.with(Kinds::LAST_WRITE).when(length > 0).with(Kinds::ATTRIBUTES.when(archived))
    };
    state.changed(folded, kinds)
}
