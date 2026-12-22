/*
 * D3DReflect (d3dcompiler_47.dll): 実機のコンパイラの作ったシェーダー (guest/d3dshaders.h) の、反映の全ての答えの縦断シナリオ。
 */
#include "d3dreflect.h"
#include "d3dshaders.h"

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof SHADERS / sizeof SHADERS[0]; i++) {
        reflect(SHADERS[i].name, SHADERS[i].code, SHADERS[i].size);
    }
    flush();
    ExitProcess(42);
}
