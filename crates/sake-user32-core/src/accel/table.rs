//! アクセラレータの表の覚え。

use sake_ordered::BTreeMap;
use sake_pe::Key;
use sake_save::Save;

use super::Row;

/// 最初のハンドル (ウィンドウ・アイコン・カーソルの並びと重ならない奇数)。
const FIRST_ACCEL: u32 = 0x0005_0003;
/// ハンドルの間隔。
const STEP: u32 = 4;

/// 一つの表。
#[derive(Debug, Save)]
struct AccelTable {
    rows: Vec<Row>,
    owner: Owner,
}

/// 表の持ち主: 消し方が違う。
#[derive(Debug, Save)]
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
#[derive(Debug, Default, Save)]
pub struct Accels {
    /// ハンドルから表へ。
    tables: BTreeMap<u32, AccelTable>,
    /// (モジュール, 名前) から共有のハンドルへ。
    loaded: BTreeMap<(u32, Key), u32>,
    next: u32,
}

/// DestroyAcceleratorTable の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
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
pub const fn minted(next: u32) -> Option<(u32, u32)> {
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
    #[flux_rs::spec(fn(&mut Self, &(u32, Key)) -> Option<u32>)]
    pub fn reload(&mut self, name: &(u32, Key)) -> Option<u32> {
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
    #[flux_rs::spec(fn(&mut Self, u32) -> Dropped)]
    pub fn drop_once(&mut self, handle: u32) -> Dropped {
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

    /// 資源の表を (モジュール, 名前) の共有のハンドルで覚える。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 新しい共有のハンドル。次の [`Accels::reload`] は同じハンドル @test(a_resource_table_lives_until_every_load_is_dropped)
    pub fn insert_loaded(&mut self, name: (u32, Key), rows: Vec<Row>) -> Option<u32> {
        let handle = self.insert(rows, Owner::Resource { name: (name.0, name.1.clone()), again: 0 })?;
        self.loaded.insert(name, handle);
        Some(handle)
    }

    /// CreateAcceleratorTableA・W の作る表を覚える。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 新しいハンドル。一度の [`Accels::drop_once`] で消える @test(made_tables_are_new_handles_and_one_drop_removes_them)
    pub fn insert_made(&mut self, rows: Vec<Row>) -> Option<u32> {
        self.insert(rows, Owner::Made)
    }

    /// ハンドルの表の行。
    ///
    /// # 契約
    /// - 拒む: 表でないハンドルは `None`
    /// - 後: 生きている表なら行、他は `None` @test(sake::guests accel::the_default_host_matches_windows)
    #[must_use]
    pub fn rows(&self, handle: u32) -> Option<&[Row]> {
        self.tables.get(&handle).map(|table| table.rows.as_slice())
    }
}
