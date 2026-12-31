/* guest/d3dxfxconst.c の、置き場と定数の種類ごとの試し。 */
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

/* 整数と BOOL の定数、サンプラーの配列、描画の状態と同じ引数を使うシェーダー。 */
static const char KINDS[] =
    "int n1 = 2; int n2 = 3; float bound = 2.75; bool one = true;\n"
    "float r = 5; float4 step_by = {0.5,0.25,0.125,0.0625};\n"
    "texture tex; texture tex2;\n"
    "sampler samps[2] = { sampler_state { Texture = <tex>; },\n"
    "  sampler_state { MinFilter = Point; Texture = <tex2>; MagFilter = Linear; } };\n"
    "float4 v(float4 p : POSITION) : POSITION {\n"
    "  float4 o = p + r;\n"
    "  [loop] for (int i = 0; i < n2; i++) o += step_by;\n"
    "  [branch] if (one) o *= 2;\n"
    "  return o; }\n"
    "float4 c(float2 t : TEXCOORD0) : COLOR {\n"
    "  float4 o = tex2D(samps[0], t) + tex2D(samps[1], t) + r;\n"
    "  [loop] for (int i = 0; i < n1; i++) o += step_by;\n"
    "  [loop] for (int j = 0; j < bound; j++) o *= step_by;\n"
      "  [branch] if (three.z) o *= 3;\n"
    "  [branch] if (one) o *= 5;\n"
    "  return o; }\n"
    "technique t { pass p {\n"
    "  AlphaRef = (r);\n"
    "  VertexShader = compile vs_3_0 v(); PixelShader = compile ps_3_0 c();\n"
    "  ZFunc = (n1); } }\n";

/* BOOL と整数の配列、サンプラーの配列のテクスチャの書き直し。 */
static const char ARRAYS[] =
    "bool many[3] = {true, false, true}; int counts[2] = {4, 5}; int k = 6;\n"
    "texture tex; texture tex2;\n"
    "sampler samps[2] = { sampler_state { Texture = <tex>; }, sampler_state { Texture = <tex2>; } };\n"
    "float4 c(float2 t : TEXCOORD0) : COLOR {\n"
    "  float4 o = tex2D(samps[0], t) + tex2D(samps[1], t);\n"
    "  [loop] for (int i = 0; i < counts[0]; i++) o += 0.5;\n"
    "  [loop] for (int j = 0; j < counts[1]; j++) o *= 0.5;\n"
    "  [loop] for (int m = 0; m < k; m++) o += 0.25;\n"
    "  [branch] if (many[0]) o += 1;\n"
    "  [branch] if (many[1]) o *= 3;\n"
    "  [branch] if (many[2]) o *= 5;\n"
    "  return o; }\n"
    "technique t { pass p { PixelShader = compile ps_3_0 c(); } }\n";

static void arrays(void) {
    static const DWORD flags[3] = {0, 1, 0}, counts[2] = {8, 9};
    DWORD bytes = compile(ARRAYS, sizeof ARRAYS - 1, "arrays effect");
    if (bytes == 0 || !created("arrays", effect_data, bytes))
        return;
    begin("Begin", 1);
    pass(0);
    write_words("many", flags, 3);
    plain("CommitChanges", 65);
    write_words("counts", counts, 2);
    plain("CommitChanges", 65);
    set_texture("tex2", 0);
    plain("CommitChanges", 65);
    set_texture("tex", 1);
    plain("CommitChanges", 65);
    set_texture("tex2", 1);
    plain("CommitChanges", 65);
    set_texture("tex2", 1);
    plain("CommitChanges same texture", 65);
    plain("EndPass", 66);
    plain("End", 67);
    release();
}

static void kinds(void) {
    static const DWORD seven = 7, no = 0;
    DWORD bytes = compile(KINDS, sizeof KINDS - 1, "kinds effect");
    if (bytes == 0 || !created("kinds", effect_data, bytes))
        return;
    every_pass();
    begin("Begin", 1);
    pass(0);
    write_floats("r", 1, 9.0f);
    plain("CommitChanges", 65);
    write_words("n1", &seven, 1);
    plain("CommitChanges", 65);
    write_words("one", &no, 1);
    plain("CommitChanges", 65);
    write_floats("bound", 1, 4.5f);
    plain("CommitChanges", 65);
    write_floats("step_by", 4, 2.0f);
    plain("CommitChanges", 65);
    set_texture("tex2", 1);
    plain("CommitChanges", 65);
    set_texture("tex2", 1);
    plain("CommitChanges same texture", 65);
    plain("EndPass", 66);
    plain("End", 67);
    release();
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
