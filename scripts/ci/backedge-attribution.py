"""Produce a throwaway Node-only loop-attribution emitter, not production code."""
import sys
from pathlib import Path

path = Path(sys.argv[1])
source = path.read_text(encoding="utf8")
anchor = "        // 繰り返さないなら DONE の局所変数は初期値 0 のまま。"
if source.count(anchor) != 1:
    raise SystemExit("Exact optimized exit anchor changed")
node = Path("node/sake.mjs").read_text(encoding="utf8")
if "const STATE_LEN = 272;" not in node or "const LINK_TAGS = 1024;" not in node:
    raise SystemExit("Diagnostic shared-page layout no longer matches Node")
addition = """
        // Diagnostic: only fully completed rounds with a taken in-module backedge.
        // Node owns this scratch range between STATE_LEN=272 and LINK_TAGS=1024.
        if self.loops {
            let round_size = i64::try_from(self.block.steps.len()).expect("checked nonempty block fits u32");
            for (offset, divide) in [(512, false), (520, true)] {
                let address = at(offset, 3);
                self.konst(0);
                self.konst(0);
                self.op(Instruction::I64Load(address));
                self.op(Instruction::LocalGet(DONE));
                if divide {
                    self.op(Instruction::I64Const(round_size));
                    self.op(Instruction::I64DivU);
                }
                self.op(Instruction::I64Add);
                self.op(Instruction::I64Store(address));
            }
        }
"""
path.write_text(source.replace(anchor, addition + anchor, 1), encoding="utf8")
