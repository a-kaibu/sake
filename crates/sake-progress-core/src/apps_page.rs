//! 実際のアプリが使う関数の節 (Markdown と HTML)。

use crate::apps::{Missing, Used};
use crate::page::share;

/// まだ無い関数を出す数。
const TOP: usize = 40;

fn rows(used: &Used) -> impl Iterator<Item = &Missing> {
    used.missing.iter().take(TOP)
}

/// Markdown の節。
#[must_use]
pub fn markdown(used: &Used) -> String {
    let mut out = format!(
        "\n## 実際のアプリが使う関数\n\n許可された体験版と普通のアプリ {} 本の import 表と、GetProcAddress で引くと見える名前から数えた。一覧は docs/app-imports。\n\n\
         | 数え方 | ある | 分母 | 割合 |\n|---|---:|---:|---:|\n| 使うアプリの数で重み付け (主な数) | {} | {} | {} |\n| 使われる関数の種類 | {} | {} | {} |\n| 公開の説明がある関数 | {} | {} | {} |\n",
        used.apps,
        used.weighted_have,
        used.weighted_of,
        share(used.weighted_have, used.weighted_of),
        used.have,
        used.of,
        share(used.have, used.of),
        used.documented_have,
        used.documented_of,
        share(used.documented_have, used.documented_of)
    );
    out.push_str(&format!("\n### 使うのに、まだ無い関数 (全 {} 個のうち上から {TOP} 個)\n\n| DLL | 関数 | 使うアプリ |\n|---|---|---|\n", used.missing.len()));
    out.extend(rows(used).map(|one| format!("| {} | {} | {} ({}) |\n", one.dll, one.name, one.apps.len(), one.apps.join(", "))));
    out
}

/// HTML の節。名前は DLL とソースの識別子だけなので、`escape` を通して書く。
#[must_use]
pub fn html(used: &Used, escape: impl Fn(&str) -> String) -> String {
    let mut out = format!(
        "<h2>使うのに、まだ無い関数</h2><p>体験版と普通のアプリ {} 本が使う関数。全 {} 個のうち、使うアプリの多い順に {TOP} 個。</p><div class=\"card\"><table><tr><th>関数</th><th>DLL</th><th>使うアプリ</th></tr>",
        used.apps,
        used.missing.len()
    );
    out.extend(rows(used).map(|one| {
        format!("<tr><td>{}</td><td>{}</td><td title=\"{}\">{}</td></tr>", escape(&one.name), escape(&one.dll), escape(&one.apps.join(", ")), one.apps.len())
    }));
    out.push_str("</table></div>");
    out
}
