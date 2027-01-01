/*
 * 効果の文を D3DXCreateEffectCompiler で中身にして、語を書き出す。d3dxfxvalid の効果の中身を作るための一時のゲスト。
 */
#define D3DXFXSET
#include "d3dxfx.c"

IMPORT HRESULT WINAPI D3DXCreateEffectCompiler(const char *source, UINT length, const void *defines, void *include, DWORD flags, void **compiler, void **errors);

typedef HRESULT(WINAPI *COMPILE_EFFECT)(void *, DWORD, void **, void **);
typedef const void *(WINAPI *BUFFER_POINTER)(void *);
typedef DWORD(WINAPI *BUFFER_SIZE)(void *);

static const char USAGE[] =
    "texture tex; texture tex2; float4x4 world; float4 color; float4 unused; int mode; float4 arr[4];"
    "struct S { float4 a; float4 b; }; S st; bool flag; float power;"
    "sampler samp = sampler_state { Texture = <tex>; MinFilter = Linear; };"
    "float4 vs_main(float4 p : POSITION) : POSITION { return mul(p, world); }"
    "float4 ps_main(float2 uv : TEXCOORD0) : COLOR { return tex2D(samp, uv) * color + st.a; }"
    "technique used { pass p0 { ZEnable = true; VertexShader = compile vs_2_0 vs_main(); PixelShader = compile ps_2_0 ps_main(); } }"
    "technique states { pass p0 { MaterialDiffuse = <color>; Texture[1] = <tex2>; FogStart = <power>; ZEnable = <flag>;"
    " FillMode = (mode + 1); LightDiffuse[0] = <arr[2]>; } }"
    "technique nothing { pass p {} }";

static const char VALID[] =
    "technique empty { pass p {} }"
    "technique good { pass p { ZEnable = true; ColorOp[0] = SelectArg1; ColorArg1[0] = Diffuse; } }"
    "technique badop { pass p { ColorOp[0] = 100; } }"
    "technique premod { pass p { ColorOp[0] = PreModulate; } }"
    "technique badfill { pass p { FillMode = 99; } }"
    "technique ps3 { pass p { PixelShader = asm { ps_3_0 mov oC0, c0 }; } }"
    "technique later { pass p0 { } pass p1 { ColorOp[0] = 100; } }"
    "technique nopass { }"
    "technique last { pass p { ZEnable = false; } }";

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
    compiled("USAGE", USAGE);
    compiled("VALID", VALID);
    put("d3dxfxvalidsrc: end\r\n");
    ExitProcess(42);
}
