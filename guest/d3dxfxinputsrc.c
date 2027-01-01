/*
 * 効果の文を D3DXCreateEffectCompiler で中身にして、語を書き出す。d3dxfxvalid の効果の中身を作るための一時のゲスト。
 */
#define D3DXFXSET
#include "d3dxfx.c"

IMPORT HRESULT WINAPI D3DXCreateEffectCompiler(const char *source, UINT length, const void *defines, void *include, DWORD flags, void **compiler, void **errors);

typedef HRESULT(WINAPI *COMPILE_EFFECT)(void *, DWORD, void **, void **);
typedef const void *(WINAPI *BUFFER_POINTER)(void *);
typedef DWORD(WINAPI *BUFFER_SIZE)(void *);

static const char ALL_SOURCE[] =
    "technique all { pass p { VertexShader = asm { vs_1_1 dcl_position v0\ndcl_normal v1\ndcl_color v2\ndcl_color1 v3\ndcl_texcoord v4\ndcl_texcoord3 v5\ndcl_blendweight v6\ndcl_blendindices v7\ndcl_psize v8\ndcl_tangent v9\ndcl_binormal v10\ndcl_fog v11\ndcl_depth v12\ndcl_position1 v13\ndcl_normal1 v14\nmov oPos, v0 }; } }";
static const char MIXED_SOURCE[] =
    "technique mixed { pass p { VertexShader = asm { vs_3_0 dcl_texcoord2 v5\ndcl_normal v3.xy\ndcl_position v1.xyz\ndcl_color v0.x\ndcl_tessfactor v2\ndcl_sample v4\ndcl_position o0\ndef c0, 0, 0, 0, 1\nmov o0, c0 }; } }";
static const char POSITIONT_SOURCE[] =
    "technique positiont { pass p { VertexShader = asm { vs_1_1 dcl_positiont1 v0\nmov oPos, v0 }; } }";
static const char NONE_SOURCE[] =
    "technique none { pass p { VertexShader = asm { vs_1_1 def c0, 0, 0, 0, 1\nmov oPos, c0 }; } }";
static const char TWO_SOURCE[] =
    "technique two { pass p0 { VertexShader = asm { vs_1_1 dcl_position v0\nmov oPos, v0 }; } pass p1 { VertexShader = asm { vs_1_1 dcl_normal v1\ndcl_position v0\nmov oPos, v0 }; } pass p2 { VertexShader = null; } }";
static const char TEXTURES_SOURCE[] =
    "texture t0; texture t1;technique textures { pass p0 { Texture[0] = <t0>; Texture[3] = <t1>; } pass p1 { Texture[1] = <t1>; } }";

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
    compiled("ALL", ALL_SOURCE);
    compiled("MIXED", MIXED_SOURCE);
    compiled("POSITIONT", POSITIONT_SOURCE);
    compiled("NONE", NONE_SOURCE);
    compiled("TWO", TWO_SOURCE);
    compiled("TEXTURES", TEXTURES_SOURCE);
    put("d3dxfxinputsrc: end\r\n");
    ExitProcess(42);
}
