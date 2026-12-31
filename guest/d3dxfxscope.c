/*
 * 状態を保存する Begin の後の End が、定数とサンプラーをどこまで戻すか。パスの状態とシェーダーの使う所を変えた効果で見る。
 * 効果の中身は実機で作ったもの (sake に D3DXCreateEffectCompiler は無い)。
 */
#include "d3dxfxsave.h"
#include "d3dxfxscopedata.h"
#include "d3dxfxrounds.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxfxscope: start\r\n");
    set_up();
    one("ps20", PS20, sizeof PS20);
    one("ps30", PS30, sizeof PS30);
    one("ps_f", PS_F, sizeof PS_F);
    one("ps_b", PS_B, sizeof PS_B);
    one("ps_after", PS_AFTER, sizeof PS_AFTER);
    one("vs30", VS30, sizeof VS30);
    one("only_states", ONLY_STATES, sizeof ONLY_STATES);
    one("sampled", SAMPLED, sizeof SAMPLED);
    one("staged", STAGED, sizeof STAGED);
    one("textured", TEXTURED, sizeof TEXTURED);
    one("samplers", SAMPLERS, sizeof SAMPLERS);
    put("d3dxfxscope: end\r\n");
    ExitProcess(42);
}
