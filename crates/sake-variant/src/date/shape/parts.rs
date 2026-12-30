//! 日付と時刻の部分の読み方。

use super::*;

impl Shape {
    /// 付く字の在る数を足す。
    ///
    /// # 契約
    /// - 拒む: 同じ字が二度か、付かない日と混ざるか、時刻の後の日か、元号の後の年でない数なら DISP_E_TYPEMISMATCH
    /// - 後: 時分秒を足せば日は閉じる @test(sake::guests varjapan::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 元号を消した後で止まる
    #[flux_rs::spec(fn(&mut Self, Part, u32) -> Result<(), Refused>)]
    pub(super) fn part(&mut self, part: Part, number: u32) -> Result<(), Refused> {
        let era = self.era.take();
        if era.is_some() && (part != Part::Year || number == 0) {
            return Err(Refused::Mismatch);
        }
        let [year, month, day] = &mut self.parts;
        let [hour, minute, second] = &mut self.clock;
        let (place, date) = match part {
            Part::Year => (year, true),
            Part::Month => (month, true),
            Part::Day => (day, true),
            Part::Hour => (hour, false),
            Part::Minute => (minute, false),
            Part::Second => (second, false),
        };
        if if date { self.closed || !self.pieces.is_empty() } else { self.time.is_some() } {
            return Err(Refused::Mismatch);
        }
        put(place, match (part, era) {
            (Part::Year, Some(base)) => base.saturating_add(number),
            (Part::Year, None) => century(number & 0xFFFF),
            _ => number & 0xFFFF,
        })?;
        self.closed = self.closed || !date;
        Ok(())
    }

    /// 印を足す。`before` は一つ前のもの。
    ///
    /// # 契約
    /// - 拒む: 置けない所の印と、日本語の二つ目の印は DISP_E_TYPEMISMATCH
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varday::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Half, Before) -> Result<(), Refused>)]
    pub(super) const fn half(&mut self, half: Half, before: Before) -> Result<(), Refused> {
        let placed = match self.locale {
            Locale::English => matches!(before, Before::Start | Before::Time),
            Locale::Japanese => self.half.is_none() && self.era.is_none(),
        };
        if !placed {
            return Err(Refused::Mismatch);
        }
        self.half = Some(half);
        self.half_inside = !self.pieces.is_empty();
        Ok(())
    }

    /// 区切りか印で書いた時刻を足す。
    ///
    /// # 契約
    /// - 拒む: 二つ目の時刻か、四つ以上の数か、元号の後なら DISP_E_TYPEMISMATCH
    /// - 後: 前に二つの部分の日が在れば、区切りの在る時刻は前の印を忘れさせる @test(sake::guests varday::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Result<(), Refused>)]
    pub(super) fn time(&mut self, run: &[u32]) -> Result<(), Refused> {
        if self.time.is_some() || self.clock.iter().any(Option::is_some) || self.era.is_some() || run.len() > CLOCK {
            return Err(Refused::Mismatch);
        }
        let at = |index: usize| run.get(index).copied().absent(Absent::PastEnd, 0) & 0xFFFF;
        self.time = Some([at(0), at(1), at(2)]);
        if self.pieces.len() == 2 && run.len() > 1 {
            self.half = None;
        }
        self.closed = !self.pieces.is_empty() || self.parts.iter().any(Option::is_some);
        Ok(())
    }

    /// 日の部分から決まる日。
    ///
    /// # 契約
    /// - 拒む: 部分の数が合わないか、どの順でも暦に無ければ `None`
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varday::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
    pub(super) fn days(&self, today: u32) -> Option<i64> {
        if self.pieces.len() > 3 {
            return None;
        }
        let kind = |at: usize| self.pieces.get(at).map(|piece| piece.kind);
        let value = |at: usize| self.pieces.get(at).map(|piece| piece.value).absent(Absent::PastEnd, 0);
        let (a, b, c) = (value(0), value(1), value(2));
        // 月の名前のある三つの、月と、残りの二つ (書いた順)。英語は日を先に、日本語は年を先に試す。
        let named = |month: u32, first: u32, second: u32| {
            let (day_first, year_first) = ((century(second), month, first), (century(first), month, second));
            if self.locale == Locale::English { vec![day_first, year_first] } else { vec![year_first, day_first] }
        };
        // (年, 月, 日) の候補を、試す順に並べる。
        let tries: Vec<(u32, u32, u32)> = match (kind(0), kind(1), kind(2)) {
            (None, _, _) => {
                let [year, month, day] = self.parts;
                match (year, month, day) {
                    (Some(year), Some(month), day) => vec![(year, month, day.absent(Absent::Omitted, 1))],
                    (None, Some(month), Some(day)) => vec![(today, month, day)],
                    _ => return None,
                }
            }
            (Some(Kind::Year), Some(Kind::Number | Kind::Month), None) => vec![(a, b, 1)],
            (Some(Kind::Year), Some(Kind::Number | Kind::Month), Some(Kind::Number)) => vec![(a, b, c)],
            (Some(Kind::Year), Some(Kind::Number), Some(Kind::Month)) => vec![(a, c, b)],
            (Some(Kind::Month), Some(Kind::Number), None) => vec![(today, a, b), (century(b), a, 1)],
            (Some(Kind::Number), Some(Kind::Month), None) => vec![(today, b, a), (century(a), b, 1)],
            (Some(Kind::Number), Some(Kind::Number), None) => vec![(today, a, b), (today, b, a), (century(b), a, 1), (century(a), b, 1)],
            (Some(Kind::Month), Some(Kind::Number), Some(Kind::Number)) => named(a, b, c),
            (Some(Kind::Number), Some(Kind::Month), Some(Kind::Number)) => named(b, a, c),
            (Some(Kind::Number), Some(Kind::Number), Some(Kind::Month)) => named(c, a, b),
            (Some(Kind::Number), Some(Kind::Number), Some(Kind::Number)) => {
                let (month_first, year_first, day_first) = ((century(c), a, b), (century(a), b, c), (century(c), b, a));
                if self.locale == Locale::English { vec![month_first, year_first, day_first] } else { vec![year_first, month_first, day_first] }
            }
            _ => return None,
        };
        tries.iter().find_map(|&(year, month, date)| day(u64::from(year), u64::from(month), u64::from(date)))
    }
}

/// 二桁の年の世紀を補う。
///
/// # 契約
/// - 後: 0 から 49 は 2000 年代、50 から 99 は 1900 年代、100 からはそのまま @kani(oleaut_date_century)
pub(super) const fn century(year: u32) -> u32 {
    match year {
        0..=49 => year.saturating_add(2000),
        50..=99 => year.saturating_add(1900),
        _ => year,
    }
}

/// 時・分・秒の、0 時からの秒。
///
/// # 契約
/// - 拒む: 時計に無ければ `None`
/// - 後: 午前の 12 時は 0 時、午後の 12 時より前は 12 を足す。13 時からは印を見ない @kani(oleaut_date_seconds)
pub(super) const fn seconds([hour, minute, second]: [u32; 3], half: Option<Half>) -> Option<u32> {
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let hour = match (half, hour) {
        (Some(Half::Morning), 12) => 0,
        (Some(Half::Afternoon), 0..12) => hour.saturating_add(12),
        _ => hour,
    };
    Some(hour.saturating_mul(3600).saturating_add(minute.saturating_mul(60)).saturating_add(second))
}
