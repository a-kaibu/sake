fn main() {
    let start = std::time::Instant::now();
    let sum = syncw::bench::syncw_run(10_000_000, 1227);
    println!("sum={sum} seconds={:.3}", start.elapsed().as_secs_f64());
    let start = std::time::Instant::now();
    let v = syncw::model::Philosophers { n: 6, all_at_once: true, mortal: true }.explore();
    println!("{v:?} seconds={:.3}", start.elapsed().as_secs_f64());
}
