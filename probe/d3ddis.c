/* D3DDisassemble の測定: 実機のコンパイラの作ったシェーダーの文と、旗ごとの違い。 */
#include "d3dreflect.h"
#include "d3dshaders.h"
IMPORT DWORD WINAPI D3DDisassemble(const void *, DWORD, DWORD, const char *, void **);
static void one(DWORD which, DWORD flags, const char *comments, int print) {
    DWORD size = SHADERS[which].size; const void *code = SHADERS[which].code; void *blob = NULL; DWORD result = D3DDisassemble(code, size, flags, comments, &blob), n;
    say("== shader"); hex(which); hex(flags); hex(result); 
    if (blob != NULL) { const char *t = (const char *)CALL0(blob, 3); hex(n = CALL0(blob, 4)); say("\r\n"); flush();
        if (print) { DWORD w; WriteFile(out, t, n, &w, NULL); say("|\r\n"); } CALL0(blob, 2); } else say("\r\n");
    flush();
}
void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof SHADERS / sizeof SHADERS[0]; i++) one(i, 0, NULL, 1);
    for (i = 0; i < 32; i++) one(2, 1u << i, NULL, i < 12);
    one(2, 0, "hello\nworld", 1); one(2, 0, "", 1);
    ExitProcess(42);
}
