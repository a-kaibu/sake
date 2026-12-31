/*
 * 状態を保存する Begin の後の End が、装置のどの値を戻すか。BeginPass でシェーダーが書く所が広がると、戻す定数の範囲が
 * 増える条件を見る。Begin と End の間に全ての値を書き換え、End の後で元に戻っている値を書く。
 * 効果の中身は実機で作ったもの (sake に D3DXCreateEffectCompiler は無い)。
 */
#include "d3dxfxsave.h"
#include "d3dxfxsavedata.h"
#include "d3dxfxrounds.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxfxsave: start\r\n");
    set_up();
    one("ps20", PS20, sizeof PS20);
    one("ps30f", PS30F, sizeof PS30F);
    one("ps20b", PS20B, sizeof PS20B);
    one("ps20s", PS20S, sizeof PS20S);
    one("vs20f", VS20F, sizeof VS20F);
    one("vs30f", VS30F, sizeof VS30F);
    one("fixed_f", FIXED_F, sizeof FIXED_F);
    one("two", TWO, sizeof TWO);
    one("sampler0", SAMPLER0, sizeof SAMPLER0);
    put("d3dxfxsave: end\r\n");
    ExitProcess(42);
}
