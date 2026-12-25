//! COM の仮想関数の表の並びを、SDK の宣言を写したゲストのヘッダと比べる。

/// 比べるための名前 (小文字、下線なし)。
fn normal(name: &str) -> String {
    name.replace('_', "").to_ascii_lowercase()
}

/// 行 `line` が関数の表 (`UNKNOWN(..)`・`METHOD(名前, ..)`) か番号の列挙 (`頭_名前,`) に足す方法。列挙の頭は最初の名前が決める。
fn declared<'h>(line: &'h str, head: &mut Option<&'h str>) -> Vec<String> {
    if line.starts_with("UNKNOWN(") {
        return ["queryinterface", "addref", "release"].map(str::to_owned).to_vec();
    }
    if let Some(method) = line.strip_prefix("METHOD(") {
        return method.split(',').next().map(normal).into_iter().collect();
    }
    let Some(name) = line.strip_suffix(',') else { return Vec::new() };
    *head = head.or_else(|| name.strip_suffix("QUERY_INTERFACE"));
    head.map_or_else(Vec::new, |head| vec![normal(name.strip_prefix(head).unwrap_or(name))])
}

/// ヘッダ `header` の宣言するどのインターフェイスも `tables` (名前と、方法の名前の並び) にあり、方法の並びの頭が宣言の順と同じことを確かめる。
/// ずれると、ゲストの呼んだ方法と違う方法が動く。
///
/// # Panics
///
/// 表が無いか、並びが違うか、比べるものが一つも無い。
pub fn same_order(header: &str, tables: &[(&str, Vec<&str>)]) {
    let (mut methods, mut head, mut compared) = (Vec::new(), None, 0_u32);
    for line in header.lines().map(str::trim) {
        if line == "typedef struct {" || line == "enum {" {
            (methods, head) = (Vec::new(), None);
        } else if line.starts_with('}') && let Some((_, name)) = line.split_once("/* ") {
            let name = name.trim_end_matches(" */");
            let mut same = tables.iter().filter(|(table, _)| *table == name).peekable();
            assert!(same.peek().is_some() || methods.is_empty(), "{name} の表が無い");
            for (_, table) in same {
                let table: Vec<String> = table.iter().map(|method| normal(method)).collect();
                assert_eq!(table.get(..methods.len()), Some(methods.as_slice()), "{name}");
                compared = compared.saturating_add(1);
            }
        } else {
            methods.extend(declared(line, &mut head));
        }
    }
    assert_ne!(compared, 0, "比べるインターフェイスが無い");
}

#[cfg(test)]
mod tests {
    use super::same_order;

    const HEADER: &str = "typedef struct {\n    UNKNOWN(IThing)\n    METHOD(Draw, int)\n} IThingVtbl; /* IThing */\n";

    #[test]
    fn the_declared_order_passes() {
        same_order(HEADER, &[("IThing", vec!["QueryInterface", "AddRef", "Release", "Draw", "Later"])]);
    }

    #[test]
    #[should_panic(expected = "IThing")]
    fn a_swapped_method_is_found() {
        same_order(HEADER, &[("IThing", vec!["QueryInterface", "AddRef", "Draw", "Release"])]);
    }

    #[test]
    #[should_panic(expected = "IThing の表が無い")]
    fn a_missing_table_is_found() {
        same_order(HEADER, &[("IOther", vec!["QueryInterface"])]);
    }
}
