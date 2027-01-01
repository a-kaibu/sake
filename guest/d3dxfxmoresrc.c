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
    "column_major float2x3 mc[2]; row_major float2x3 mr[2]; row_major float3x3 r3; int4 iv[2]; bool3 bv;"
    "struct S { float3x3 m; float a; int2 i; } s; float2 w[3];"
    "float4 vs(float4 p : POSITION) : POSITION { return p.x * v[0] + p.y * v[1] + p.z * v[2] + p.w * v[3]; }"
    "technique t { pass p0 { VertexShader = compile vs_2_0 vs(); } }";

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
