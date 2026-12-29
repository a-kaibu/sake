const fs = require('fs');
(async () => {
  const m = await WebAssembly.compile(fs.readFileSync(process.argv[2]));
  const imports = {};
  for (const i of WebAssembly.Module.imports(m)) (imports[i.module] ??= {})[i.name] = () => { throw new Error('import ' + i.name); };
  const x = (await WebAssembly.instantiate(m, imports)).exports;
  console.log('imports', WebAssembly.Module.imports(m).length, 'exports', Object.keys(x).join(','));
  let t = performance.now();
  const sum = BigInt.asUintN(64, x.syncw_run(10000000n, 1227n));
  console.log('sum', sum.toString(), ((performance.now() - t) / 1000).toFixed(3));
})();
