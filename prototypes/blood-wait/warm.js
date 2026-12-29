// 同じ wasm を 5 回呼ぶ。1 回目は V8 の最適化前のコードでループが回るので、2 回目以降と分けて見る。
const fs = require('fs');
(async () => {
  const x = (await WebAssembly.instantiate(fs.readFileSync(process.argv[2]), {})).instance.exports;
  for (let i = 0; i < 5; i++) {
    const t = performance.now();
    const sum = BigInt.asUintN(64, x.syncw_run(10000000n, 1227n));
    console.log(i, sum.toString(), ((performance.now() - t) / 1000).toFixed(3));
  }
})();
