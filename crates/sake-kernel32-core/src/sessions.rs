//! 端末のセッション (kernel32 の `ProcessIdToSessionId` と wtsapi32 の問い合わせの答え)。
//!
//! sake は利用者がコンソールで使っている Windows と同じく、切れているサービスのセッション 0 と、つながっているコンソールの
//! セッション 1 を持ち、プロセスはセッション 1 で動く。答えの形と失敗は Windows 実機 (guest/wtsquery.golden) で測った。

use sake_winapi::word::Word;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// サービスのセッションの番号。
pub const SERVICES: u32 = 0;
/// コンソールのセッションの番号。プロセスはここで動く。
pub const CONSOLE: u32 = 1;
/// 呼んだプロセスのセッション (WTS_CURRENT_SESSION)。
pub const CURRENT: u32 = u32::MAX;
/// `System` の番号。
pub const SYSTEM_PROCESS: u32 = 4;
/// `Registry` の番号。
pub const REGISTRY_PROCESS: u32 = 0x64;
/// 画面の幅、高さ、色の深さの番号 (コンソールのセッションの答え)。
const DISPLAY: [u32; 3] = [640, 480, 2];
/// 種類の番号の数 (これ以上は ERROR_INVALID_PARAMETER)。
const KINDS: u32 = 31;

/// 在るセッション。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    /// サービスのセッション。
    Services,
    /// コンソールのセッション。
    Console,
}

impl Session {
    /// 番号 `id` のセッション。
    ///
    /// # 契約
    /// - 後: 0 はサービス、1 と [`CURRENT`] はコンソール、他は無い
    #[must_use]
    pub const fn of(id: u32) -> Option<Session> {
        match id {
            SERVICES => Some(Session::Services),
            CONSOLE | CURRENT => Some(Session::Console),
            _ => None,
        }
    }

    /// 番号。
    #[must_use]
    pub const fn id(self) -> u32 {
        match self {
            Session::Services => SERVICES,
            Session::Console => CONSOLE,
        }
    }

    /// 接続の状態 (WTSActive は 0、WTSDisconnected は 4)。
    #[must_use]
    pub const fn state(self) -> u32 {
        match self {
            Session::Services => 4,
            Session::Console => 0,
        }
    }

    /// ウィンドウ ステーションの名前。
    #[must_use]
    pub const fn station(self) -> &'static str {
        match self {
            Session::Services => "Services",
            Session::Console => "Console",
        }
    }
}

/// 利用者のプロセスの番号の一覧。
pub struct Processes<'a>(pub &'a [u32]);

impl Processes<'_> {
    /// 番号 `id` のプロセスのセッション。番号の下位 2 ビットは見ない。
    ///
    /// # 契約
    /// - 後: `System` と `Registry` は 0、一覧にあるものは 1、他 (番号 0 を含む) は無い @kani(session_of_processes)
    #[must_use]
    pub fn session_of(&self, id: u32) -> Option<u32> {
        match id & !3 {
            0 => None,
            SYSTEM_PROCESS | REGISTRY_PROCESS => Some(SERVICES),
            id => self.0.contains(&id).then_some(CONSOLE),
        }
    }
}

/// `WTSOpenServer` で開いた相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Server {
    /// この機械。
    Local,
    /// 名前 `.` (開けるが、問い合わせは失敗する)。
    Dot,
    /// 届かない機械。
    Remote,
}

impl Server {
    /// UTF-16 の名前 `name` の相手。`computer` はこの機械の名前。
    ///
    /// # 契約
    /// - 後: 空、`localhost`、`127.0.0.1`、機械の名前 (大文字小文字を区別しない) はこの機械、`.` は [`Server::Dot`]、他は届かない
    #[must_use]
    pub fn named(name: &[u16], computer: &str) -> Server {
        let same = |local: &str| local.len() == name.len() && local.bytes().zip(name).all(|(known, &unit)| u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&known)));
        if ["", "localhost", "127.0.0.1", computer].into_iter().any(same) {
            Server::Local
        } else if same(".") {
            Server::Dot
        } else {
            Server::Remote
        }
    }
}

/// 文字列の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// ANSI。
    Ansi,
    /// UTF-16。
    Wide,
}

impl Form {
    /// 一文字の単位のバイト数。
    #[must_use]
    pub const fn unit(self) -> usize {
        match self {
            Form::Ansi => 1,
            Form::Wide => 2,
        }
    }

    /// ASCII の `text` と終わりの 0。
    ///
    /// # 契約
    /// - 後: 単位ごとに一文字で、0 で終わる
    #[must_use]
    pub fn text(self, text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        for byte in text.bytes().chain([0]) {
            bytes.push(byte);
            bytes.resize(bytes.len().next_multiple_of(self.unit()), 0);
        }
        bytes
    }
}

/// 利用者と機械の名前。
pub struct Names<'a> {
    /// 利用者の名前。
    pub user: &'a str,
    /// 機械の名前。
    pub computer: &'a str,
}

/// 答えに書く時刻 (FILETIME)。
pub struct Clock {
    /// ログオンと接続の時刻。
    pub started: u64,
    /// 今の時刻。
    pub now: u64,
}

/// `WTSQuerySessionInformation` の問い合わせ。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// セッションの番号。
    pub session: u32,
    /// 種類 (WTS_INFO_CLASS)。
    pub kind: u32,
    /// 文字列の形。
    pub form: Form,
}

/// 成功した問い合わせの後の最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Told {
    /// 変えない。
    Unchanged,
    /// ERROR_SUCCESS。
    Success,
    /// ERROR_NO_TOKEN。
    NoToken,
}

/// 失敗した問い合わせの最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// ERROR_FILE_NOT_FOUND (無いセッション)。
    NotFound,
    /// ERROR_INVALID_PARAMETER。
    InvalidParameter,
    /// ERROR_NOT_SUPPORTED。
    NotSupported,
    /// RPC_S_SERVER_UNAVAILABLE。
    Unavailable,
    /// RPC_X_ENUM_VALUE_OUT_OF_RANGE。
    OutOfRange,
    /// 最後のエラーは 0 (ANSI では返せない値)。
    Silent,
}

/// 成功の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// 入れ物の中身。
    pub bytes: Vec<u8>,
    /// 最後のエラー。
    pub told: Told,
}

/// 4 バイトの語を並べる。
fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// `bytes` を `len` バイトまで 0 で延ばす (短くはしない)。
fn padded(bytes: &mut Vec<u8>, len: usize) {
    bytes.resize(len.max(bytes.len()), 0);
}

/// `len` バイトの欄の文字列を `bytes` に足す。
fn field(bytes: &mut Vec<u8>, form: Form, text: &str, chars: usize) {
    let end = bytes.len().saturating_add(chars.saturating_mul(form.unit()));
    bytes.extend(form.text(text));
    padded(bytes, end);
}

/// セッション `session` の利用者と機械の名前。サービスのセッションには利用者がいない。
const fn owner<'a>(session: Session, names: &Names<'a>) -> [&'a str; 2] {
    match session {
        Session::Services => ["", ""],
        Session::Console => [names.user, names.computer],
    }
}

/// WTSINFO (種類 24)。
fn info(session: Session, form: Form, names: &Names<'_>, clock: &Clock) -> Vec<u8> {
    let [user, domain] = owner(session, names);
    let mut bytes = words(&[session.state(), session.id(), 0, 0, 0, 0, 0, 0]);
    field(&mut bytes, form, session.station(), 32);
    field(&mut bytes, form, domain, 17);
    field(&mut bytes, form, user, 21);
    let started = match session {
        Session::Services => 0,
        Session::Console => clock.started,
    };
    // ConnectTime、DisconnectTime、LastInputTime、LogonTime、CurrentTime。
    stamp(&mut bytes, [started, 0, 0, started, clock.now]);
    bytes
}

/// 8 バイト境界から FILETIME を並べる。
fn stamp(bytes: &mut Vec<u8>, times: [u64; 5]) {
    let aligned = bytes.len().next_multiple_of(8);
    padded(bytes, aligned);
    for time in times {
        bytes.extend(time.to_le_bytes());
    }
}

/// WTSINFOEX の水準 1 (種類 25)。
fn extended(session: Session, form: Form, names: &Names<'_>, clock: &Clock) -> Vec<u8> {
    let [user, domain] = owner(session, names);
    // SessionFlags は、コンソールが施錠していない (1)、サービスは分からない (-1)。
    let (flags, started) = match session {
        Session::Services => (u32::MAX, 0),
        Session::Console => (1, clock.started),
    };
    let mut bytes = words(&[1, 0, session.id(), session.state(), flags]);
    field(&mut bytes, form, session.station(), 33);
    field(&mut bytes, form, user, 21);
    field(&mut bytes, form, domain, 18);
    // LogonTime、ConnectTime、DisconnectTime、LastInputTime、CurrentTime。
    stamp(&mut bytes, [started, started, 0, 0, clock.now]);
    let end = bytes.len().saturating_add(24);
    padded(&mut bytes, end);
    bytes
}

/// WTSCLIENT (種類 23)。コンソールは暗号の水準と画面の大きさだけを持つ。
fn client(session: Session, form: Form) -> Vec<u8> {
    // ClientName[21]、Domain[18]、UserName[21]、WorkDirectory[261]、InitialProgram[261] の後。
    let level = 582_usize.saturating_mul(form.unit());
    let mut bytes = vec![0; level];
    bytes.push(if session == Session::Console { 3 } else { 0 });
    // EncryptionLevel の後は 4 バイト境界の ClientAddressFamily と ClientAddress[31]。
    let display = bytes.len().next_multiple_of(4).saturating_add(4 + 62);
    padded(&mut bytes, display);
    if session == Session::Console {
        for value in DISPLAY {
            bytes.extend((value & 0xFFFF).to_le_bytes().into_iter().take(2));
        }
    }
    let whole = match form {
        Form::Ansi => 0x4B0,
        Form::Wide => 0x900,
    };
    padded(&mut bytes, whole);
    bytes
}

/// 在るセッションの、種類 `kind` の中身。
fn content(session: Session, kind: u32, form: Form, names: &Names<'_>, clock: &Clock) -> Result<Vec<u8>, Refusal> {
    let [user, computer] = owner(session, names);
    let console = session == Session::Console;
    Ok(match kind {
        // WTSInitialProgram と WTSApplicationName はサービスのセッションに無い。
        0 | 1 if !console => return Err(Refusal::InvalidParameter),
        0 | 1 | 2 | 3 | 10 | 11 => form.text(""),
        4 => words(&[session.id()]),
        5 => form.text(user),
        6 => form.text(session.station()),
        7 => form.text(computer),
        8 => words(&[session.state()]),
        9 | 13 => words(&[0]),
        12 | 16 => vec![0; 2],
        14 => vec![0; 24],
        15 => words(&if console { DISPLAY } else { [0; 3] }),
        23 => client(session, form),
        24 => info(session, form, names, clock),
        25 => extended(session, form, names, clock),
        // WTSCONFIGINFO の版は 1 で、他の欄は 0。
        26 => {
            let mut bytes = words(&[1]);
            let whole = match form {
                Form::Ansi => 0x350,
                Form::Wide => 0x684,
            };
            padded(&mut bytes, whole);
            bytes
        }
        29 => vec![0],
        // WTSSessionActivityId (GUID)。ANSI には写せない。
        30 if form == Form::Ansi => return Err(Refusal::Silent),
        30 => words(&[0x5A4B_0001, 0x4E57_8A7C, 0x1093_B2C4, session.id()]),
        17..=22 | 27 => return Err(Refusal::NotSupported),
        28 => return Err(Refusal::Unavailable),
        _ => return Err(Refusal::InvalidParameter),
    })
}

/// `WTSQuerySessionInformation` の答え。
///
/// # 契約
/// - 拒む: 無いセッションは、番号の 4 の他は [`Refusal::NotFound`] (種類ごとの先に決まる失敗を除く)。31 以上の種類は
///   [`Refusal::InvalidParameter`]
/// - 後: 中身と最後のエラー。呼んだプロセスのセッションの利用者と状態の問い合わせは ERROR_NO_TOKEN @test(sake::guests wtsquery::the_default_host_matches_windows)
///
/// # Errors
/// 測った Windows が失敗する問い合わせは、その最後のエラー。
pub fn query(asked: Asked, names: &Names<'_>, clock: &Clock) -> Result<Answer, Refusal> {
    let Asked { session, kind, form } = asked;
    let Some(known) = Session::of(session) else {
        return match kind {
            4 => Ok(Answer { bytes: words(&[session]), told: Told::Unchanged }),
            17..=22 | 27 => Err(Refusal::NotSupported),
            25 => Err(Refusal::OutOfRange),
            28 => Err(Refusal::Unavailable),
            _ if kind >= KINDS => Err(Refusal::InvalidParameter),
            _ => Err(Refusal::NotFound),
        };
    };
    let bytes = content(known, kind, form, names, clock)?;
    let told = match kind {
        4 => Told::Unchanged,
        5..=8 | 24 if known == Session::Console => Told::NoToken,
        _ => Told::Success,
    };
    Ok(Answer { bytes, told })
}

/// `WTSEnumerateSessions` が入れ物に書くもの。
#[derive(Clone, Copy, Debug)]
pub struct Listing {
    /// 入れ物の番地。
    pub base: u32,
    /// 名前の形。
    pub form: Form,
    /// 番地の欄の幅。
    pub width: Word,
}

impl Listing {
    /// 一覧のセッションの数。
    pub const COUNT: u32 = 2;

    /// 番地 `base` の入れ物の中身: WTS_SESSION_INFO (番号、名前の番地、状態) の並びと、続けて名前。
    ///
    /// # 契約
    /// - 後: 名前の番地は入れ物の中の、その名前の始まり
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        let sessions = [Session::Services, Session::Console];
        // x64 の WTS_SESSION_INFO は番地を 8 バイトの境に置くので、番号と状態の後ろに 4 バイトの隙間がある (24 バイト)。
        let entry: usize = match self.width {
            Word::Narrow => 12,
            Word::Wide => 24,
        };
        let head = sessions.len().saturating_mul(entry);
        let mut names = Vec::new();
        let mut entries = Vec::new();
        for session in sessions {
            let at = sake_num::len32(head.saturating_add(names.len())).absent(Absent::PastEnd, 0);
            let name = self.base.wrapping_add(at);
            entries.extend(match self.width {
                Word::Narrow => words(&[session.id(), name, session.state()]),
                Word::Wide => words(&[session.id(), 0, name, 0, session.state(), 0]),
            });
            names.extend(self.form.text(session.station()));
        }
        entries.extend(names);
        entries
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
