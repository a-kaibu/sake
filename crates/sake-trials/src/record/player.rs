//! 実機の画面を見ながら台本を進める。

use super::*;

/// 台本を動かし、着いた画面を集める。
pub(super) struct Player {
    pub(super) desktop: Desktop,
    pub(super) start: Instant,
    pub(super) last: Option<Seen>,
    pub(super) games: u32,
    pub(super) filmed: Vec<Grid>,
    pub(super) film: File,
    pub(super) log: File,
    pub(super) record: Record,
}

impl Player {
    fn say(&mut self, text: &str) -> Result<(), String> {
        let line = format!("{:8.2} {text}", self.start.elapsed().as_secs_f64());
        println!("{line}");
        writeln!(self.log, "{line}").map_err(|error| format!("log.txt: {error}"))
    }

    /// 今の画面を見る。変わっていれば film.txt に升の色を足す。
    fn look(&mut self) -> Result<Option<Grid>, String> {
        (self.games, self.last) = self.desktop.look()?;
        let Some(Seen { size, cells, .. }) = &self.last else { return Ok(None) };
        if self.filmed.len() < FILMED && self.filmed.last().is_none_or(|before| before.difference(cells, &Part::whole(), SAME.gap).cells > FILM_CELLS) {
            writeln!(self.film, "{} {size} {}", self.start.elapsed().as_millis(), cells.hex()).map_err(|error| format!("film.txt: {error}"))?;
            self.filmed.push(cells.clone());
        }
        Ok(Some(cells.clone()))
    }

    fn act(&mut self, act: Act) -> Result<(), String> {
        let (press, release) = match (act, &self.last) {
            (Act::Key { vk, scan }, _) => (format!("key {vk} {scan} 0"), format!("key {vk} {scan} {KEY_UP}")),
            (Act::Click { x, y }, Some(seen)) => {
                let place = |edge: i32, inside: u32| edge.saturating_add_unsigned(inside).cast_unsigned();
                self.desktop.ask(&format!("move {} {}", place(seen.left, x), place(seen.top, y)))?;
                (format!("button {LEFT_DOWN}"), format!("button {LEFT_UP}"))
            }
            (Act::Click { .. }, None) => return Ok(()),
        };
        self.desktop.ask(&press)?;
        thread::sleep(HOLD);
        self.desktop.ask(&release).map(drop)
    }

    /// 画面に着くまで見る (繰り返す操作があれば入れる)。着かなければ理由。
    fn arrive(&mut self, goal: &Goal, before: Option<Grid>) -> Result<Option<String>, String> {
        let millis = |count: u32| Duration::from_millis(u64::from(count));
        let (mut arrival, begun) = (Arrival::new(before, goal.still), Instant::now());
        let mut next = Duration::ZERO;
        while begun.elapsed() < millis(goal.within) {
            if let Some((every, act)) = goal.every
                && begun.elapsed() >= next
            {
                next = begun.elapsed().saturating_add(millis(every.get()));
                self.act(act)?;
            }
            let grid = self.look()?;
            if self.games == 0 {
                return Ok(Some("ゲームが終わった".to_owned()));
            }
            if arrival.see(u32::try_from(begun.elapsed().as_millis()).map_err(|_| "時間が長すぎる")?, grid.as_ref()) {
                let over = self.desktop.ask("over")?;
                if !over.is_empty() {
                    return Ok(Some(format!("ダイアログが出ている: {over}")));
                }
                if let Some(seen) = &self.last {
                    self.record.screens.insert(goal.name.clone(), Screen { size: seen.size.clone(), cells: seen.cells.clone() });
                }
                return Ok(None);
            }
            thread::sleep(POLL);
        }
        Ok(Some(format!("時間までに着かない{}", if arrival.moved() { "" } else { " (画面が変わらない)" })))
    }

    /// 台本を動かし、全て終われば真。
    pub(super) fn play(&mut self, steps: &[Step]) -> Result<bool, String> {
        let mut before = None;
        for step in steps {
            let why = match step {
                Step::Wait(ms) => {
                    let begun = Instant::now();
                    while begun.elapsed() < Duration::from_millis(u64::from(*ms)) {
                        self.look()?;
                        thread::sleep(POLL);
                    }
                    None
                }
                Step::Act(act) => {
                    before = self.look()?;
                    self.act(*act)?;
                    None
                }
                Step::Arrive(goal) => {
                    let from = if goal.every.is_some() { self.look()? } else { before.take() };
                    let why = self.arrive(goal, from)?;
                    before = self.last.as_ref().map(|seen| seen.cells.clone());
                    why
                }
            };
            let about = match step {
                Step::Wait(ms) => format!("wait {ms}"),
                Step::Act(act) => act.to_string(),
                Step::Arrive(goal) => format!("arrive {}", goal.name),
            };
            self.say(&format!("{about}: {}", why.as_deref().unwrap_or("済み")))?;
            if why.is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
