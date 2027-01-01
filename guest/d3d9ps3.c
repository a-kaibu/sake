/* 3.0 のピクセルシェーダーの命令の列を `d3d9shadercheck.h` で渡す。 */
#include "d3d9target.h"
#include "d3d9check.h"
#include "d3d9shadercheck.h"
#include "d3d9ps3shaders.h"

void entry(void) {
    CREATEVALIDATOR create;
    static const DWORD none[] = {0};
    DWORD i, k, at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9ps3: start\r\n");
    open_device(64, 48);
    create = (CREATEVALIDATOR)GetProcAddress(LoadLibraryA("d3d9.dll"), "Direct3DShaderValidatorCreate9");
    for (i = 0; i < SHADER_COUNT; i++) {
        put(SHADERS[i].name);
        put("\r\n");
        flat(SHADERS[i].code, 0);
        make();
        check(create, SHADERS[i].code, none, 0, none);
    }
    for (i = 0; i < LONG_COUNT; i++) {
        put(LONG_SHADERS[i].name);
        put("\r\n");
        at = flat(fill_head, 0);
        for (k = 0; k < LONG_SHADERS[i].times; k++) {
            at = flat(fill_body, at);
        }
        flat(LONG_SHADERS[i].tail, at);
        make();
        check(create, fill_head, fill_body, LONG_SHADERS[i].times, LONG_SHADERS[i].tail);
    }
    put("d3d9ps3: end\r\n");
    ExitProcess(42);
}
