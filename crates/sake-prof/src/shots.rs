//! 場面の台本の報告 (`sake prof run --scenes … --shots <ディレクトリ>`): 着いた画面と最後の画面の BMP と、報告のテキスト。
//!
//! 報告 `report.txt` は scripts/ci/trial_stages.py が読む:
//!
//! ```text
//! arrive <名前> <着いたミリ秒>
//! done | late <待っていた手> | waiting <待っていた手>
//! exited | stopped <終わり方>
//! ```

use sake::end::End;
use sake::host::Frame;
use sake_host_native::scenes::{Scenes, Stand};

/// 画面 `frame` の 32 ビットの BMP (上の行から)。
///
/// # 契約
/// - 拒む: 大きさが BMP の頭に書けなければ `None`
/// - 後: 頭の 54 バイトに画素を続けたもの @test(a_shot_is_a_top_down_bitmap)
pub(crate) fn bitmap(frame: &Frame) -> Option<Vec<u8>> {
    const HEAD: u32 = 54;
    let size = u32::try_from(frame.shown.bytes()).ok()?;
    let (width, height) = (i32::try_from(frame.width).ok()?, i32::try_from(frame.height).ok()?);
    let mut out = b"BM".to_vec();
    for value in [size.checked_add(HEAD)?, 0, HEAD, 40] {
        out.extend(value.to_le_bytes());
    }
    out.extend(width.to_le_bytes());
    out.extend(height.checked_neg()?.to_le_bytes());
    out.extend(1_u16.to_le_bytes());
    out.extend(32_u16.to_le_bytes());
    for value in [0, size, 0, 0, 0, 0_u32] {
        out.extend(value.to_le_bytes());
    }
    out.extend(&*frame.shown.pixels());
    Some(out)
}

/// 報告のテキスト。
///
/// # 契約
/// - 後: 着いた画面を着いた順に、台本がどこにいるか、ゲームが自分で終わったか @test(the_report_tells_arrivals_the_stand_and_the_end)
pub(crate) fn report(scenes: &Scenes, end: &End, steps: u64) -> String {
    let mut lines: Vec<String> = scenes.arrivals().iter().map(|arrival| format!("arrive {} {}", arrival.name, arrival.at.nanos() / 1_000_000)).collect();
    lines.push(match scenes.stand() {
        Stand::Done => "done".to_owned(),
        Stand::Late(about) => format!("late {about}"),
        Stand::Waiting(about) => format!("waiting {about}"),
    });
    lines.push(if let End::Exited { .. } = end { "exited".to_owned() } else { format!("stopped {end:?} ({steps} 命令)") });
    lines.push(String::new());
    lines.join("\n")
}

/// 置くファイルの名前と中身。
///
/// # 契約
/// - 後: 報告と、着いた画面 (`<順>-<名前>.bmp`) と最後の画面 (`last.bmp`)
pub(crate) fn files(scenes: &Scenes, end: &End, steps: u64) -> Vec<(String, Vec<u8>)> {
    let mut files = vec![("report.txt".to_owned(), report(scenes, end, steps).into_bytes())];
    let arrivals = scenes.arrivals().iter().zip(1..).map(|(arrival, at): (_, u32)| (format!("{at}-{}.bmp", arrival.name), &arrival.frame));
    for (name, frame) in arrivals.chain(scenes.last().map(|frame| ("last.bmp".to_owned(), frame))) {
        files.extend(bitmap(frame).map(|bytes| (name, bytes)));
    }
    files
}

#[cfg(test)]
mod tests {
    use sake::end::End;
    use sake::host::{Clock, Frame, Shown};
    use sake_host_native::scenes::Scenes;
    use sake_host_native::{NativeHost, millis};

    use super::{bitmap, files, report};

    /// 仮想の時計の `$ms` ミリ秒。
    macro_rules! at {
        ($ms:expr) => {
            NativeHost::new(std::path::PathBuf::new()).with_virtual_clock().now().checked_add(millis($ms)).unwrap()
        };
    }

    fn frame(width: u32, height: u32, color: u8) -> Frame {
        Frame { window: 1, left: 0, top: 0, width, height, at: at!(5), shown: Shown::Pixels(vec![color; usize::try_from(width.saturating_mul(height).saturating_mul(4)).unwrap()]) }
    }

    #[test]
    fn a_shot_is_a_top_down_bitmap() {
        let bytes = bitmap(&frame(2, 3, 7)).unwrap();
        assert_eq!(bytes.len(), 54 + 24);
        assert_eq!(bytes.get(..2), Some(&b"BM"[..]));
        let word = |at: usize| i32::from_le_bytes(bytes.get(at..at.saturating_add(4)).unwrap().try_into().unwrap());
        assert_eq!((word(2), word(10), word(14), word(18), word(22), word(34)), (78, 54, 40, 2, -3, 24));
        assert_eq!(bytes.get(26..30), Some(&[1, 0, 32, 0][..]));
        assert_eq!(bytes.get(54..), Some(&[7; 24][..]));
    }

    #[test]
    fn the_report_tells_arrivals_the_stand_and_the_end() {
        let program = format!("same 0 0 0\narrive a 32x24 3 100 {}\nwait 50\n", "07".repeat(2304));
        let mut scenes = Scenes::read(&program).unwrap();
        assert_eq!(scenes.input(at!(0)), None);
        assert_eq!(report(&scenes, &End::Hung, 9), "waiting arrive a 画面が出ていない\nstopped Hung (9 命令)\n");
        scenes.frame(frame(32, 24, 7));
        assert_eq!(scenes.input(at!(8)), None);
        let left = files(&scenes, &End::Hung, 9);
        assert_eq!(left.first().map(|(_, text)| String::from_utf8_lossy(text).into_owned()).as_deref(), Some("arrive a 8\nwaiting wait\nstopped Hung (9 命令)\n"));
        assert_eq!(left.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["report.txt", "1-a.bmp", "last.bmp"]);
        assert_eq!(scenes.input(at!(58)), None);
        assert!(report(&scenes, &End::Hung, 9).contains("done"));
    }
}
