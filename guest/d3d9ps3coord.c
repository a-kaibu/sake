/* 標本の命令が座標のどの成分の宣言を求めるかを、標本の種類と命令ごとに `d3d9shadercheck.h` で渡して測る。 */
#include "d3d9target.h"
#include "d3d9check.h"
#include "d3d9shadercheck.h"
#include "d3d9ps3coordshaders.h"

void entry(void) {
    CREATEVALIDATOR create;
    static const DWORD none[] = {0};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9ps3coord: start\r\n");
    open_device(64, 48);
    create = (CREATEVALIDATOR)GetProcAddress(LoadLibraryA("d3d9.dll"), "Direct3DShaderValidatorCreate9");
    for (i = 0; i < SHADER_COUNT; i++) {
        put(SHADERS[i].name);
        put("\r\n");
        flat(SHADERS[i].code, 0);
        make();
        check(create, SHADERS[i].code, none, 0, none);
    }
    put("d3d9ps3coord: end\r\n");
    ExitProcess(42);
}
