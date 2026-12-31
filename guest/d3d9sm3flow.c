/* 3.0 の頂点シェーダーの分岐と繰り返しと述語の命令の列を `d3d9shadercheck.h` で渡す。 */
#include "d3d9target.h"
#include "d3d9check.h"
#include "d3d9shadercheck.h"
#include "d3d9sm3flowshaders.h"

void entry(void) {
    CREATEVALIDATOR create;
    static const DWORD none[] = {0};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9sm3flow: start\r\n");
    open_device(64, 48);
    create = (CREATEVALIDATOR)GetProcAddress(LoadLibraryA("d3d9.dll"), "Direct3DShaderValidatorCreate9");
    for (i = 0; i < SHADER_COUNT; i++) {
        put(SHADERS[i].name);
        put("\r\n");
        flat(SHADERS[i].code, 0);
        make();
        check(create, SHADERS[i].code, none, 0, none);
    }
    put("d3d9sm3flow: end\r\n");
    ExitProcess(42);
}
