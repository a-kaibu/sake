/*
 * 状態を保存しない Begin の後、コンパイル済みシェーダーを持つパスの BeginPass と CommitChanges が、定数のレジスタに何を書くか。
 */
#define D3DXFXAPPLY
#include "d3dxfxpass.h"

#include "d3dxfxapply.h"

IMPORT HRESULT WINAPI D3DXCreateEffectCompiler(const char *, DWORD, const void *, void *, DWORD, void **, void **);

typedef const void *(WINAPI *POINTER_OF)(void *);
typedef DWORD(WINAPI *SIZE_OF)(void *);
typedef HRESULT(WINAPI *COMPILE)(void *, DWORD, void **, void **);

static const char SOURCE[] =
    "float4x4 wvp = {1,2,3,4, 5,6,7,8, 9,10,11,12, 13,14,15,16};\n"
    "row_major float4x3 rm = {1,2,3, 4,5,6, 7,8,9, 10,11,12};\n"
    "float4 high : register(c20) = {1,1,1,1};\n"
    "float3 low = {2,3,4};\n"
    "float2 arr[3] = {1,2, 3,4, 5,6};\n"
    "struct L { float3 dir; float power; };\n"
    "L lights[2] = {1,2,3,4, 5,6,7,8};\n"
    "bool flag : register(b0) = true;\n"
    "bool other : register(b3) = false;\n"
    "int n = 2;\n"
    "int4 m = {3,4,5,6};\n"
    "float s = 2;\n"
    "int plain = 7;\n"
    "bool quiet = true;\n"
    "texture tex; texture tex2;\n"
    "sampler s0 = sampler_state { Texture = <tex>; MinFilter = Linear; MagFilter = Linear; };\n"
    "sampler s1 = sampler_state { Texture = <tex2>; MagFilter = Point; };\n"
    "struct V { float4 p : POSITION; float2 t : TEXCOORD0; float4 c : COLOR0; };\n"
    "V vs(float4 p : POSITION, float2 t : TEXCOORD0, uniform bool u) {\n"
    "  V o; o.p = mul(p, wvp) + float4(mul(p, rm), 0) + high + float4(low * (s * 2 + 1), 0);\n"
    "  o.t = t + arr[1] + arr[2]; o.c = tex2Dlod(s0, float4(t, 0, 0));\n"
    "  for (int k = 0; k < n; k++) o.c += float4(lights[k].dir, lights[k].power);\n"
    "  if (flag) o.c += m; if (other) o.c += plain; if (quiet) o.c.x += 1; return o; }\n"
    "float4 ps(V i) : COLOR { float4 c = tex2D(s1, i.t) + tex2D(s0, i.t * sin(s)) + i.c;\n"
    "  c += high; c.rgb += low; if (flag) c *= m; return c + arr[0].x + plain; }\n"
    "technique t { pass p0 { VertexShader = compile vs_3_0 vs(true); PixelShader = compile ps_3_0 ps(); }\n"
    "  pass p1 { VertexShader = compile vs_3_0 vs(false); PixelShader = NULL; } }\n";

/* レジスタの詰まり方と前処理の置き場を変えたシェーダー。 */
static const char REGISTERS[] =
    "float4 a : register(c0) = {1,2,3,4}; float4 b : register(c1) = {2,3,4,5};\n"
    "float4 c : register(c3) = {3,4,5,6}; float4 d : register(c1) = {4,5,6,7};\n"
    "float4 e : register(c2) = {5,6,7,8}; float4 f : register(c0) = {6,7,8,9};\n"
    "bool x : register(b0) = true; bool y : register(b1) = false; float s = 2; int n = 3;\n"
    "float4 dense(float4 p : POSITION) : POSITION { return p + a + b; }\n"
    "float4 gap(float4 p : POSITION) : POSITION { return p + a + c; }\n"
    "float4 late(float4 p : POSITION) : POSITION { return p + a + d + s * 3; }\n"
    "float4 middle(float4 p : POSITION) : POSITION { return p + f + e + s * 3; }\n"
    "float4 late_gap(float4 p : POSITION) : POSITION { return p + f + c + s * 3; }\n"
    "float4 offset(float4 p : POSITION) : POSITION { return p + d + e; }\n"
    "float4 two(float4 p : POSITION) : POSITION { float4 o = p; if (x) o += a; if (y) o += b; return o; }\n"
    "float4 loop() : COLOR { float4 o = 0; [loop] for (int k = 0; k < n; k++) o += a; return o; }\n"
    "technique t {\n"
    "  pass dense { VertexShader = compile vs_3_0 dense(); PixelShader = NULL; }\n"
    "  pass gap { VertexShader = compile vs_3_0 gap(); }\n"
    "  pass late { VertexShader = compile vs_3_0 late(); }\n"
    "  pass middle { VertexShader = compile vs_3_0 middle(); }\n"
    "  pass late_gap { VertexShader = compile vs_3_0 late_gap(); }\n"
    "  pass offset { VertexShader = compile vs_3_0 offset(); }\n"
    "  pass two { VertexShader = compile vs_3_0 two(); }\n"
    "  pass loop { VertexShader = NULL; PixelShader = compile ps_3_0 loop(); } }\n";

/* 定数が詰まっていて、前処理の置き場が隣り合う形。 */
static const char DENSE[] =
    "float4 a : register(c0) = {1,2,3,4}; float4 b : register(c1) = {2,3,4,5};\n"
    "float4 c : register(c2) = {3,4,5,6}; float4 d : register(c3) = {4,5,6,7};\n"
    "float4 e : register(c4) = {5,6,7,8}; float4 f : register(c5) = {6,7,8,9}; float s = 2;\n"
    "float4 after(float4 p : POSITION) : POSITION { return p + a + b + c + d + s * 3; }\n"
    "float4 before(float4 p : POSITION) : POSITION { return p + e + f + s * 3; }\n"
    "technique t {\n"
    "  pass after { VertexShader = compile vs_3_0 after(); }\n"
    "  pass before { VertexShader = compile vs_3_0 before(); } }\n";

/* 前処理の置き場が、定数の下、間、両側に来る形。 */
#define PLACED(regs, body) \
    regs " float s = 2;\n" \
    "float4 f(float4 p : POSITION) : POSITION { return " body "; }\n" \
    "technique t { pass p { VertexShader = compile vs_3_0 f(); } }\n"
#define A(n) "float4 a : register(c" #n ") = {1,2,3,4};"
#define B(n) "float4 b : register(c" #n ") = {2,3,4,5};"
#define CC(n) "float4 c : register(c" #n ") = {3,4,5,6};"
static const char BELOW[] = PLACED(A(1) B(2), "p + a + b + s * 3");
static const char MIDDLE[] = PLACED(A(0) B(2), "p + a + b + s * 3");
static const char PAIR[] = PLACED(A(0) B(3), "p * (s * 3) + a + b + s * 5");
static const char SPLIT[] = PLACED(A(1) B(4), "p * (s * 3) + a + b + s * 5");
static const char ABOVE[] = PLACED(A(0) B(1) CC(5), "p + a + b + c + s * 3");

static DWORD effect_data[8192];

static void dump(const char *name, const DWORD *data, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(i % 8 == 0 ? "\r\n   " : " ");
        put_hex(data[i]);
    }
    put("\r\n");
}

static void failed(void *errors) {
    if (errors != NULL) {
        put((const char *)METHOD(errors, 3, POINTER_OF)(errors));
        put("\r\n");
    }
}

static DWORD compile(const char *source, DWORD length, const char *name) {
    void *compiler = NULL, *errors = NULL, *made = NULL;
    DWORD i, count;
    const DWORD *from;
    said("compiler", D3DXCreateEffectCompiler(source, length, NULL, NULL, 0, &compiler, &errors));
    if (compiler == NULL) {
        failed(errors);
        return 0;
    }
    errors = NULL;
    said("compile", METHOD(compiler, 59, COMPILE)(compiler, 0, &made, &errors));
    if (made == NULL) {
        failed(errors);
        return 0;
    }
    count = METHOD(made, 4, SIZE_OF)(made) / 4;
    from = METHOD(made, 3, POINTER_OF)(made);
    for (i = 0; i < count && i < 8192; i++) {
        effect_data[i] = from[i];
    }
    dump(name, effect_data, count);
    return count * 4;
}

/* `count` 個の語を書く。整数と BOOL の引数には、浮動小数のビットでなく数を書く。 */
static void write_words(const char *name, const DWORD *words, DWORD count) {
    D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, name);
    put("set ");
    put(name);
    put("\r\n");
    METHOD(effect, 20, BYTES_AT)(effect, at, words, count * 4);
}

static void write_floats(const char *name, DWORD count, float first) {
    float words[16];
    DWORD i;
    for (i = 0; i < count; i++) {
        words[i] = first + (float)i;
    }
    write_words(name, (const DWORD *)words, count);
}

static void write_numbers(const char *name, DWORD count, DWORD first) {
    DWORD words[4], i;
    for (i = 0; i < count; i++) {
        words[i] = first + i;
    }
    write_words(name, words, count);
}

/* 一つの呼び出しにまとまる定数のうち、一つだけを書いて CommitChanges。 */
static void dense_changes(void) {
    begin("Begin", 1);
    pass(0);
    write_floats("b", 4, 20.0f);
    plain("CommitChanges", 65);
    write_floats("s", 1, 30.0f);
    plain("CommitChanges", 65);
    plain("EndPass", 66);
    plain("End", 67);
}

static void placed(const char *source, DWORD size, const char *label) {
    DWORD bytes = compile(source, size, label);
    if (bytes == 0 || !created(label, effect_data, bytes))
        return;
    begin("Begin", 1);
    pass(0);
    write_floats("a", 4, 10.0f);
    plain("CommitChanges", 65);
    write_floats("b", 4, 20.0f);
    plain("CommitChanges", 65);
    write_floats("s", 1, 30.0f);
    plain("CommitChanges", 65);
    plain("EndPass", 66);
    plain("End", 67);
    release();
}

/* 引数を一つ書くごとに、CommitChanges が何を送り直すか。 */
static void changes(void) {
    begin("Begin", 1);
    pass(0);
    write_floats("wvp", 16, 100.0f);
    plain("CommitChanges", 65);
    write_floats("rm", 12, 200.0f);
    plain("CommitChanges", 65);
    write_floats("high", 4, 300.0f);
    plain("CommitChanges", 65);
    write_floats("low", 3, 400.0f);
    plain("CommitChanges", 65);
    write_floats("arr", 6, 500.0f);
    plain("CommitChanges", 65);
    write_floats("lights", 8, 600.0f);
    plain("CommitChanges", 65);
    write_numbers("flag", 1, 0);
    plain("CommitChanges", 65);
    write_numbers("other", 1, 1);
    plain("CommitChanges", 65);
    write_numbers("quiet", 1, 0);
    plain("CommitChanges", 65);
    write_numbers("n", 1, 1);
    plain("CommitChanges", 65);
    write_numbers("m", 4, 9);
    plain("CommitChanges", 65);
    write_numbers("plain", 1, 11);
    plain("CommitChanges", 65);
    write_floats("s", 1, 700.0f);
    plain("CommitChanges", 65);
    set_texture("tex", 1);
    plain("CommitChanges", 65);
    write_floats("low", 3, 800.0f);
    write_floats("wvp", 16, 900.0f);
    plain("CommitChanges two", 65);
    write_floats("high", 4, 1000.0f);
    write_floats("s", 1, 3.0f);
    plain("CommitChanges two", 65);
    plain("EndPass", 66);
    pass(1);
    write_floats("low", 3, 4.0f);
    plain("CommitChanges", 65);
    plain("EndPass", 66);
    plain("End", 67);
}

void entry(void) {
    DWORD bytes;
    (void)plain_font;
    (void)parameter;
    (void)queried;
    (void)scenes;
    (void)set_whole;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    bytes = compile(REGISTERS, sizeof REGISTERS - 1, "register effect");
    if (bytes != 0 && created("registers", effect_data, bytes)) {
        every_pass();
        release();
    }
    bytes = compile(DENSE, sizeof DENSE - 1, "dense effect");
    if (bytes != 0 && created("dense", effect_data, bytes)) {
        every_pass();
        dense_changes();
        release();
    }
    placed(BELOW, sizeof BELOW - 1, "below");
    placed(MIDDLE, sizeof MIDDLE - 1, "middle");
    placed(PAIR, sizeof PAIR - 1, "pair");
    placed(SPLIT, sizeof SPLIT - 1, "split");
    placed(ABOVE, sizeof ABOVE - 1, "above");
    bytes = compile(SOURCE, sizeof SOURCE - 1, "shader effect");
    if (bytes != 0 && created("shaders", effect_data, bytes)) {
        every_pass();
        every_pass();
        changes();
        release();
    }
    put("d3dxfxconst: end\r\n");
    ExitProcess(42);
}
