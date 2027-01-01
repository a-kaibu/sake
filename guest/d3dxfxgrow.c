/*
 * 状態を保存する Begin が、全てのパスの書く所まで覚える効果 (ps_3_0 の整数の定数とサンプラー) で、本物の装置の何を
 * 変えて何を戻すか。D3DX は Begin の中で残りの組を記録している間にブロックを広げる。
 */
#include "d3dxfxsave.h"
#include "d3dxfxpassdata.h"
#include "d3dxfxrounds.h"

/* Begin だけで装置の値が変わるか。 */
static void begun_only(void *effect) {
    UINT count = 0;
    give_all(0);
    line("values", take_all(values[0]));
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, 0));
    line("passes", count);
    take_all(values[1]);
    same_as("begun", values[0], values[1]);
    line("BeginStateBlock", SLOT(PLAIN, dev, 60)(dev));
    line("EndStateBlock", call1(61, (DWORD)&count));
    line("End", SLOT(PLAIN, effect, 67)(effect));
    take_all(values[1]);
    same_as("ended", values[0], values[1]);
}

void entry(void) {
    void *effect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxfxgrow: start\r\n");
    set_up();
    effect_data = PASS_SHADERS;
    if ((effect = created_effect(sizeof PASS_SHADERS)) != NULL) {
        begun_only(effect);
        round_of(effect, "first", 0);
        round_of(effect, "passed", 1);
        round_of(effect, "again", 0);
        line("Release", SLOT(CALL0, effect, D3D9_RELEASE)(effect));
    }
    one("shaders", PASS_SHADERS, sizeof PASS_SHADERS);
    put("d3dxfxgrow: end\r\n");
    ExitProcess(42);
}
