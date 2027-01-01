/*
 * 効果の文を D3DXCreateEffectCompiler で中身にして、語を書き出す。効果の残りの方法を測る効果の中身を作るための一時のゲスト。
 */
#define D3DXFXSET
#include "d3dxfx.c"

IMPORT HRESULT WINAPI D3DXCreateEffectCompiler(const char *source, UINT length, const void *defines, void *include, DWORD flags, void **compiler, void **errors);

typedef HRESULT(WINAPI *COMPILE_EFFECT)(void *, DWORD, void **, void **);
typedef const void *(WINAPI *BUFFER_POINTER)(void *);
typedef DWORD(WINAPI *BUFFER_SIZE)(void *);

static const char MORE_SOURCE[] =
    "float4 v[4] = {1,1,1,1, 2,2,2,2, 3,3,3,3, 4,4,4,4};"
    "float f[3] = {1,2,3}; int n[2] = {5,6}; bool b = true; float one = 7; float3x3 m[2];"
    "struct S { float4 a; float2 b; }; S s[2];"
    "texture t; string name = \"hello\";"
    "VertexShader vsv = asm { vs_1_1\n mov oPos, c0 };"
    "PixelShader psa[2] = { asm { ps_1_1\n def c0, 1, 0, 0, 1\n mov r0, c0 }, NULL };"
    "float4 vs(uniform float4 k) : POSITION { return v[0] + v[1] * 2 + v[2] * 3 + v[3] * 4 + f[2] + k; }"
    "technique ranged { pass p0 { VertexShader = compile vs_2_0 vs(float4(0,0,0,0)); PixelShader = <psa[0]>; } "
    "pass p1 { VertexShader = <vsv>; PixelShader = null; } }";

static void compiled(const char *name, const char *source) {
    void *compiler = NULL, *errors = NULL, *made = NULL;
    UINT length = 0, i, count;
    const DWORD *data;
    while (source[length] != 0) {
        length++;
    }
    put(name);
    put("\r\n");
    said("compiler", D3DXCreateEffectCompiler(source, length, NULL, NULL, 0, &compiler, &errors));
    if (errors != NULL) {
        put((const char *)METHOD(errors, 3, BUFFER_POINTER)(errors));
    }
    if (compiler == NULL) {
        return;
    }
    errors = NULL;
    said("CompileEffect", METHOD(compiler, 59, COMPILE_EFFECT)(compiler, 0, &made, &errors));
    if (errors != NULL) {
        put((const char *)METHOD(errors, 3, BUFFER_POINTER)(errors));
    }
    if (made == NULL) {
        return;
    }
    data = (const DWORD *)METHOD(made, 3, BUFFER_POINTER)(made);
    count = METHOD(made, 4, BUFFER_SIZE)(made) / 4;
    line("bytes", count * 4);
    for (i = 0; i < count; i++) {
        put(i % 8 == 0 ? "\r\n   " : " ");
        put_hex(data[i]);
    }
    put("\r\n");
}

void entry(void) {
    (void)plain_font;
    (void)queried;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    compiled("MORE", MORE_SOURCE);
    put("d3dxfxmoresrc: end\r\n");
    ExitProcess(42);
}
