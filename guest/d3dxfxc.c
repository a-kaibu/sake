/*
 * D3DXCreateEffectCompiler の CompileEffect で、効果の文をコンパイル済みの効果にして、その語の列を書き出す。
 *
 * コンパイル済みの効果を読むゲストの入力を作るための測定で、出力は実機の記録から写す。
 */
#include "out.h"

typedef long HRESULT;
IMPORT HRESULT WINAPI D3DXCreateEffectCompiler(const char *, DWORD, const void *, void *, DWORD, void **, void **);

typedef const void *(WINAPI *POINTER_OF)(void *);
typedef DWORD(WINAPI *SIZE_OF)(void *);
typedef HRESULT(WINAPI *COMPILE)(void *, DWORD, void **, void **);

#define METHOD(object, slot, type) ((type)(*(void ***)(object))[slot])
/* ID3DXEffectCompiler の表の CompileEffect の欄 (IUnknown の 3 個と ID3DXBaseEffect の 54 個の後の、SetLiteral と GetLiteral の次)。 */
#define COMPILE_EFFECT 59

static void words(const char *name, const DWORD *data, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(i % 8 == 0 ? "\r\n   " : " ");
        put_hex(data[i]);
    }
    put("\r\n");
}

static void compiled(const char *name, const char *source) {
    void *compiler = NULL, *errors = NULL, *effect = NULL;
    DWORD length = 0;
    HRESULT made;
    while (source[length] != 0) {
        length++;
    }
    put(name);
    put("\r\n");
    made = D3DXCreateEffectCompiler(source, length, NULL, NULL, 0, &compiler, &errors);
    words("  create", (const DWORD *)&made, 1);
    if (compiler == NULL) {
        if (errors != NULL) {
            put((const char *)METHOD(errors, 3, POINTER_OF)(errors));
        }
        return;
    }
    errors = NULL;
    made = METHOD(compiler, COMPILE_EFFECT, COMPILE)(compiler, 0, &effect, &errors);
    words("  compile", (const DWORD *)&made, 1);
    if (effect != NULL) {
        words("  effect", (const DWORD *)METHOD(effect, 3, POINTER_OF)(effect), METHOD(effect, 4, SIZE_OF)(effect) / 4);
    } else if (errors != NULL) {
        put((const char *)METHOD(errors, 3, POINTER_OF)(errors));
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    compiled("values", "float one = 2.5; float4 four = {1,2,3,4}; int3 ints = {5,6,7}; bool flag = true; float4x4 world; float4 list[2];"
                       "string name = \"sake\"; float annotated <string ui = \"slider\"; int max = 9;> = 1.0;"
                       "struct Light { float3 dir; float power; }; Light light;"
                       "technique t0 <int level = 3;> { pass p0 <float w = 0.5;> { ZEnable = true; CullMode = CCW; AlphaBlendEnable = one > 1; } pass { } }"
                       "technique t1 { pass p0 { FillMode = WIREFRAME; } }");
    compiled("shaders", "float4x4 wvp; float4 tint; texture image; sampler s = sampler_state { Texture = <image>; MinFilter = LINEAR; AddressU = CLAMP; };"
                        "float4 vs(float4 p : POSITION) : POSITION { return mul(p, wvp); }"
                        "float4 ps(float2 uv : TEXCOORD0) : COLOR { return tex2D(s, uv) * tint; }"
                        "technique t { pass p { VertexShader = compile vs_2_0 vs(); PixelShader = compile ps_2_0 ps(); } }");
    put("d3dxfxc: end\r\n");
    ExitProcess(42);
}
