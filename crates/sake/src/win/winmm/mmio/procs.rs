//! mmio の手続きの選び方: 据えた手続き (`mmioInstallIOProcA`・`mmioInstallIOProcW`) と、名前の拡張子。

/// 手続きの符号 'DOS '・'MEM '。
pub(super) const DISK: u32 = u32::from_le_bytes(*b"DOS ");
pub(super) const MEMORY: u32 = u32::from_le_bytes(*b"MEM ");

/// mmioInstallIOProc の MMIO_INSTALLPROC・MMIO_REMOVEPROC・MMIO_FINDPROC と、動きを変えない MMIO_GLOBALPROC。
const INSTALL: u32 = 0x1_0000;
const REMOVE: u32 = 0x2_0000;
const FIND: u32 = 0x4_0000;
const GLOBAL: u32 = 0x1000_0000;

/// mmioInstallIOProc の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    /// 据える。
    Install,
    /// 外す。
    Remove,
    /// 探す。
    Find,
    /// 何もしない (0 の旗)。
    Nothing,
}

impl Request {
    /// 旗 `flags` の頼み。
    ///
    /// # 契約
    /// - 拒む: 測っていない旗は `None`
    /// - 後: 0 は何もしない。据える・外す・探すは一つずつで、据えるときの MMIO_GLOBALPROC は動きを変えない @kani(winmm_mmio_requests) @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Request>)]
    pub(super) const fn of(flags: u32) -> Option<Request> {
        const GLOBAL_INSTALL: u32 = INSTALL | GLOBAL;
        match flags {
            0 => Some(Request::Nothing),
            INSTALL | GLOBAL_INSTALL => Some(Request::Install),
            REMOVE => Some(Request::Remove),
            FIND => Some(Request::Find),
            _ => None,
        }
    }
}

/// 据えた手続き。
#[derive(Debug, Default)]
pub(super) struct Procedures {
    /// 符号と手続き (据えた順)。同じ符号を重ねて据えられ、新しいものを先に使う。
    installed: Vec<(u32, u32)>,
}

impl Procedures {
    /// 符号 `code` に手続き `procedure` を据える。
    ///
    /// # 契約
    /// - 後: 同じ符号の前の手続きの上に重なる @test(sake::guests mmioname::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (置くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32))]
    pub(super) fn install(&mut self, code: u32, procedure: u32) {
        self.installed.push((code, procedure));
    }

    /// 符号 `code` の一番新しい手続きを外す。
    ///
    /// # 契約
    /// - 拒む: 据えていなければ `None`
    /// - 後: 外した手続き。重ねた前のものは残る @test(sake::guests mmioname::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 符号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    pub(super) fn remove(&mut self, code: u32) -> Option<u32> {
        let at = self.installed.iter().rposition(|(held, _)| *held == code)?;
        let (_, procedure) = self.installed.remove(at);
        Some(procedure)
    }

    /// 符号 `code` の一番新しい手続き。
    ///
    /// # 契約
    /// - 拒む: 据えていなければ `None`
    /// - 後: 一番新しく据えた手続き @test(sake::guests mmioname::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 符号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    pub(super) fn find(&self, code: u32) -> Option<u32> {
        self.installed.iter().rfind(|(held, _)| *held == code).map(|(_, procedure)| *procedure)
    }
}

/// 名前 `name` の、最後の `+` の前の部分の拡張子 (`pack.arc+inside.wav` の `arc`)。
///
/// # 契約
/// - 拒む: `+` が無いか、その前に `.` が無いか、拡張子が空か 4 バイトより長ければ `None`
/// - 後: 最後の `+` の前の、最後の `.` の後のバイト @test(extensions_come_from_before_the_last_plus) @test(sake::guests mmioname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (区切りを探すだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<&[u8]>)]
pub(super) fn extension(name: &[u8]) -> Option<&[u8]> {
    let plus = name.iter().rposition(|byte| *byte == b'+')?;
    let (outer, _) = name.split_at_checked(plus)?;
    let dot = outer.iter().rposition(|byte| *byte == b'.')?;
    let extension = outer.get(dot.saturating_add(1)..)?;
    if extension.is_empty() || extension.len() > 4 { None } else { Some(extension) }
}

#[cfg(test)]
mod tests {
    use super::{Procedures, extension};

    #[test]
    fn extensions_come_from_before_the_last_plus() {
        for (name, want) in [
            (&b"pack.arc+inside.wav"[..], Some(&b"arc"[..])),
            (b"a.xyz+b.tmp+c", Some(b"tmp")),
            (b"a.b\\c.tmp+d.e", Some(b"tmp")),
            (b"mmioname.tmp", None),
            (b"mmioname+x", None),
            (b"a.+x", None),
            (b"a.abcde+x", None),
            (b"+", None),
            (b"", None),
        ] {
            assert_eq!(extension(name), want, "{name:?}");
        }
    }

    #[test]
    fn the_newest_procedure_of_a_code_wins() {
        let mut procedures = Procedures::default();
        procedures.install(1, 10);
        procedures.install(2, 20);
        procedures.install(1, 11);
        assert_eq!(procedures.find(1), Some(11));
        assert_eq!(procedures.remove(1), Some(11));
        assert_eq!(procedures.find(1), Some(10));
        assert_eq!(procedures.remove(1), Some(10));
        assert_eq!(procedures.remove(1), None);
        assert_eq!(procedures.find(2), Some(20));
    }
}
