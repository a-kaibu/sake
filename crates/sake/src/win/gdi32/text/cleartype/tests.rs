use super::*;
use crate::win::gdi32::text::sysface::FontFile;

#[test]
fn probe_compare() {
    use std::collections::BTreeMap;
    let fonts = sake_testkit::machine_fonts().unwrap();
    let (_, bytes) = fonts.into_iter().find(|(name, _)| *name == "msgothic.ttc").unwrap();
    let d = std::fs::read("/tmp/p3/out.bin").unwrap();
    const LEV: [u8; 7] = [0, 58, 102, 144, 182, 219, 255];
    let w16 = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]);
    let mut i = 0;
    let mut sets = Vec::new();
    while i < d.len() {
        let (h, wt, n, w, hh) = (w16(i), w16(i + 2), w16(i + 6) as usize, w16(i + 8) as usize, w16(i + 10) as usize);
        i += 12;
        sets.push((h, wt, n, w, hh, i));
        i += n * (2 + w * hh * 3);
    }
    let only = std::env::var("ONLY").ok();
    let out = std::sync::Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| { let file = FontFile::parse(&bytes).unwrap(); let face = &file.faces[0]; let cmap: BTreeMap<u32, u16> = face.cmap.iter().copied().collect(); loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(h, wt, n, w, hh, at)) = sets.get(k) else { break };
                if only.as_ref().is_some_and(|o| *o != format!("{h}/{wt}")) { continue; }
                let (mut badg, mut badp, mut missing, mut lines) = (0, 0, 0, Vec::new());
                let mut trip: BTreeMap<([u8; 3], [u8; 3]), usize> = BTreeMap::new();
                for g in 0..n {
                    let p = at + g * (2 + w * hh * 3);
                    let code = w16(p);
                    let b = if code > 255 { vec![(code >> 8) as u8, code as u8] } else { vec![code as u8] };
                    let Some(u) = crate::win::kernel32::codepage::wide(&b, crate::run::CodePage::Japanese) else { missing += 1; continue };
                    let Some(&gl) = cmap.get(&u32::from(u[0])) else { missing += 1; continue };
                    let im = image(&file.contours(face, gl).unwrap(), face.upm, u32::from(h), wt == 700, |p| if p <= 64 { Dropout::WithoutStubs } else { Dropout::Off }).expect("draw");
                    let asc = (220 * i64::from(h) + 128) / 256;
                    let mut m = vec![[0u8; 3]; w * hh];
                    for ((x, y), l) in im.lit() {
                        let (x, y) = (x + 5, y + asc);
                        if y < 0 || y >= asc + (36 * i64::from(h) + 128) / 256 { continue; }
                        if x >= 0 && (x as usize) < w { m[(y as usize + 4) * w + x as usize] = l; }
                    }
                    let px = &d[p + 2..p + 2 + w * hh * 3];
                    let mut bad = 0;
                    for (q, (l, o)) in m.iter().zip(px.chunks(3)).enumerate() {
                        let ol = [0, 1, 2].map(|c| LEV.iter().position(|v| *v == o[c]).unwrap_or(9) as u8);
                        *trip.entry((*l, ol)).or_default() += 1;
                        if *l != ol { bad += 1; if lines.len() < 6 { lines.push(format!("{code:04x} ({},{}) {l:?} {ol:?}", q % w, q / w)); } }
                    }
                    if bad > 0 { badg += 1; badp += bad; }
                }
                let off: Vec<_> = trip.iter().filter(|((a, b), _)| a != b).map(|(k, n)| (k.0, k.1, *n)).take(400).collect();
                let kinds: std::collections::BTreeSet<_> = trip.keys().map(|k| k.0).collect();
                out.lock().unwrap().push((h, wt, n, missing, badg, badp, lines, off, kinds));
            }});
        }
    });
    let mut o = out.into_inner().unwrap();
    o.sort_by_key(|x| (x.1, x.0));
    let mut all = std::collections::BTreeSet::new();
    for (h, wt, n, missing, badg, badp, lines, off, kinds) in o {
        if h <= 100 || wt == 400 { all.extend(kinds); }
        if badg > 0 || missing > 0 || n > 100 { println!("SET {h}/{wt} n={n} missing={missing} badg={badg} badp={badp} {lines:?} {:?}", &off[..off.len().min(12)]); }
    }
    println!("KINDS {} {all:?}", all.len());
}
