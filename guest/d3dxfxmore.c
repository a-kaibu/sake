/*
 * ID3DXEffect の QueryInterface、GetPool、GetPixelShader、GetVertexShader、GetFunction 系、SetRawValue、SetArrayRange が
 * 何を返し、装置に何を呼ぶか。
 *
 * 装置は d3dxsprite.c の手で作った表で、呼ばれた方法を書く。効果の中身は実機で作ったもの
 * (sake に D3DXCreateEffectCompiler は無い)。
 */
#define D3DXFXPASS
#define D3DXFXVALID
#include "d3dxfx.c"

#include "d3dxfxmoredata.h"

typedef HRESULT(WINAPI *QUERY)(void *, const DWORD *, void **);
typedef HRESULT(WINAPI *POOL_OF)(void *, void **);
typedef HRESULT(WINAPI *SHADER_OF)(void *, D3DXHANDLE, void **);
typedef HRESULT(WINAPI *FUNCTION_DESC)(void *, D3DXHANDLE, void *);
typedef D3DXHANDLE(WINAPI *FUNCTION_AT)(void *, UINT);
typedef D3DXHANDLE(WINAPI *FUNCTION_NAMED)(void *, const char *);
typedef HRESULT(WINAPI *POOL_OF_HANDLE)(void *, D3DXHANDLE, void **);
typedef HRESULT(WINAPI *STRING_OF)(void *, D3DXHANDLE, const char **);
typedef HRESULT(WINAPI *RAW)(void *, D3DXHANDLE, const void *, UINT, UINT);
typedef HRESULT(WINAPI *VALUE_OF)(void *, D3DXHANDLE, void *, UINT);
typedef HRESULT(WINAPI *RANGE)(void *, D3DXHANDLE, UINT, UINT);
typedef D3DXHANDLE(WINAPI *ELEMENT_OF)(void *, D3DXHANDLE, UINT);
typedef D3DXHANDLE(WINAPI *TECHNIQUE_AT)(void *, UINT);
typedef HRESULT(WINAPI *BEGIN)(void *, UINT *, DWORD);
typedef HRESULT(WINAPI *PASS)(void *, UINT);
typedef HRESULT(WINAPI *EFFECT_PLAIN)(void *);
typedef DWORD(WINAPI *COUNTED)(void *);

int _fltused = 1;

static DWORD recording;

static DWORD fx_hidden(DWORD slot) {
    if (slot == 60) {
        recording++;
        return 1;
    }
    if (slot == 61) {
        recording--;
        return 1;
    }
    return recording != 0;
}

static void fx_data(DWORD slot, const DWORD *a) {
    if (slot == 70) { /* ValidateDevice */
        *(DWORD *)a[0] = 1;
    }
    if (slot == 94 || slot == 109) { /* 定数の中身 */
        words("constants", (const DWORD *)a[1], a[2] < 8 ? a[2] * 4 : 32);
    }
}

static DWORD fx_result(DWORD slot, const DWORD *a) {
    (void)slot;
    (void)a;
    return 0;
}

static D3DXHANDLE named(const char *name) {
    return METHOD(effect, 9, NAMED_OF)(effect, NULL, name);
}

static void unreferenced(void *object) {
    line("Release object", METHOD(object, 2, COUNTED)(object));
}

static void queries(void) {
    static const DWORD IIDS[][4] = {
        {0, 0, 0xc0, 0x46000000},
        {0x017c18ac, 0x4417103f, 0xf66b518c, 0xbe561eef},
        {0xd165ccb1, 0x4a3362b0, 0x23a9fab3, 0x115a3000},
        {0xc7b17651, 0x490e5420, 0x36927f8a, 0x87d6a275},
        {0xf6ceb4b3, 0x40dd4e4c, 0x8d8d83b8, 0xd50ceae5},
        {0xb589b04a, 0x4516293d, 0x7d3d0baf, 0x54acf5bc},
        {0x9537ab04, 0x412e3250, 0xd2fc1382, 0x337967f8},
    };
    DWORD i;
    for (i = 0; i < sizeof IIDS / sizeof *IIDS; i++) {
        void *got = (void *)0x12345678;
        said("QueryInterface", METHOD(effect, 0, QUERY)(effect, IIDS[i], &got));
        line("got", got == effect ? 1 : got == NULL ? 0 : got == (void *)0x12345678 ? 2 : 3);
        if (got == effect) {
            unreferenced(effect);
        }
    }
}

static void pool(void) {
    void *got = (void *)0x12345678;
    said("GetPool", METHOD(effect, 57, POOL_OF)(effect, &got));
    line("pool", got == NULL ? 0 : got == (void *)0x12345678 ? 2 : 3);
    said("GetPool null", METHOD(effect, 57, POOL_OF)(effect, NULL));
}

static void shader_getters(const char *what, D3DXHANDLE of) {
    DWORD slot;
    for (slot = 54; slot <= 55; slot++) {
        void *got = (void *)0x12345678;
        put(what);
        said(slot == 54 ? " GetPixelShader" : " GetVertexShader", METHOD(effect, slot, SHADER_OF)(effect, of, &got));
        if (got == NULL || got == (void *)0x12345678) {
            line("shader", got == NULL ? 0 : 1);
        } else {
            Shader *shader = got;
            text("shader", shader->name);
            line("made", (DWORD)(shader - made_shaders) + 1);
            unreferenced(got);
        }
    }
}

static void shaders(void) {
    D3DXHANDLE psa = named("psa");
    D3DXHANDLE technique = METHOD(effect, 12, TECHNIQUE_AT)(effect, 0);
    shader_getters("vsv", named("vsv"));
    shader_getters("psa", psa);
    shader_getters("psa0", METHOD(effect, 11, ELEMENT_OF)(effect, psa, 0));
    shader_getters("psa1", METHOD(effect, 11, ELEMENT_OF)(effect, psa, 1));
    shader_getters("v", named("v"));
    shader_getters("t", named("t"));
    shader_getters("by name", "vsv");
    shader_getters("unknown", "nosuch");
    shader_getters("null", NULL);
    shader_getters("technique", technique);
    shader_getters("pass", METHOD(effect, 14, CHILD_OF)(effect, technique, 0));
    said("GetPixelShader null out", METHOD(effect, 54, SHADER_OF)(effect, named("psa"), NULL));
    said("GetVertexShader null out", METHOD(effect, 55, SHADER_OF)(effect, named("vsv"), NULL));
}

static void functions(void) {
    struct {
        const char *creator;
        DWORD parameters, techniques, functions;
    } desc;
    DWORD out[4];
    said("GetDesc", METHOD(effect, 3, EFFECT_DESC_OF)(effect, &desc));
    words("counts", &desc.parameters, 3);
    handle("GetFunction 0", METHOD(effect, 16, FUNCTION_AT)(effect, 0));
    handle("GetFunction 1", METHOD(effect, 16, FUNCTION_AT)(effect, 1));
    handle("GetFunctionByName vs", METHOD(effect, 17, FUNCTION_NAMED)(effect, "vs"));
    handle("GetFunctionByName null", METHOD(effect, 17, FUNCTION_NAMED)(effect, NULL));
    out[0] = out[1] = out[2] = out[3] = 0x11111111;
    said("GetFunctionDesc null", METHOD(effect, 7, FUNCTION_DESC)(effect, NULL, out));
    words("desc", out, 4);
    said("GetFunctionDesc name", METHOD(effect, 7, FUNCTION_DESC)(effect, "vs", out));
    words("desc", out, 4);
    said("GetFunctionDesc technique", METHOD(effect, 7, FUNCTION_DESC)(effect, METHOD(effect, 12, TECHNIQUE_AT)(effect, 0), out));
    words("desc", out, 4);
    said("GetFunctionDesc null out", METHOD(effect, 7, FUNCTION_DESC)(effect, NULL, NULL));
}

static void values_of(const char *name, DWORD count) {
    DWORD got[40];
    DWORD i;
    for (i = 0; i < 40; i++) {
        got[i] = 0x22222222;
    }
    said("GetValue", METHOD(effect, 21, VALUE_OF)(effect, named(name), got, count * 4));
    words(name, got, count);
}

static void raw_to(const char *name, D3DXHANDLE of, const void *data, UINT offset, UINT bytes) {
    put(name);
    line(" offset", offset);
    line("bytes", bytes);
    said("SetRawValue", METHOD(effect, 78, RAW)(effect, of, data, offset, bytes));
}

static void raws(void) {
    static const float FLOATS[24] = {101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112,
                                     113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124};
    static const DWORD INTS[4] = {0x80000001, 2, 3, 4};
    raw_to("v", named("v"), FLOATS, 0, 16);
    values_of("v", 16);
    raw_to("v", named("v"), FLOATS, 16, 8);
    values_of("v", 16);
    raw_to("v", named("v"), INTS, 36, 6);
    values_of("v", 16);
    raw_to("v", named("v"), FLOATS, 3, 5);
    values_of("v", 16);
    raw_to("v", named("v"), FLOATS, 56, 16);
    values_of("v", 16);
    raw_to("v", named("v"), FLOATS, 64, 4);
    raw_to("v", named("v"), FLOATS, 0, 68);
    values_of("v", 16);
    raw_to("v", named("v"), FLOATS, 0, 0);
    raw_to("by name", "v", FLOATS + 8, 0, 16);
    values_of("v", 16);
    raw_to("null", NULL, FLOATS, 0, 4);
    raw_to("unknown", "nosuch", FLOATS, 0, 4);
    raw_to("f", named("f"), FLOATS, 0, 12);
    values_of("f", 3);
    raw_to("f", named("f"), FLOATS, 4, 4);
    values_of("f", 3);
    raw_to("one", named("one"), INTS, 0, 4);
    values_of("one", 1);
    raw_to("n", named("n"), FLOATS, 0, 8);
    values_of("n", 2);
    raw_to("b", named("b"), INTS + 1, 0, 4);
    values_of("b", 1);
    raw_to("m", named("m"), FLOATS, 0, 72);
    values_of("m", 18);
    raw_to("m", named("m"), FLOATS + 10, 4, 16);
    values_of("m", 18);
    raw_to("s", named("s"), FLOATS, 0, 48);
    values_of("s", 12);
    raw_to("s", named("s"), FLOATS + 12, 12, 12);
    values_of("s", 12);
    raw_to("t", named("t"), INTS, 0, 4);
    raw_to("name", named("name"), INTS, 0, 4);
    raw_to("vsv", named("vsv"), INTS, 0, 4);
}

/* オブジェクトの引数に中身を書いた時に、取り出せるものが変わるか。 */
static void objects(void) {
    static const char *const OTHER = "other";
    void *texture = &textures[0];
    const char *word = OTHER;
    void *shader = &vertex_shader;
    void *got = (void *)0x12345678;
    const char *string = NULL;
    raw_to("name object", named("name"), &word, 0, 4);
    said("GetString", METHOD(effect, 51, STRING_OF)(effect, named("name"), &string));
    text("string", string);
    raw_to("vsv object", named("vsv"), &shader, 0, 4);
    got = (void *)0x12345678;
    said("GetVertexShader", METHOD(effect, 55, SHADER_OF)(effect, named("vsv"), &got));
    line("shader", got == shader ? 1 : got == NULL ? 0 : 2);
    if (got != NULL && got != (void *)0x12345678) {
        unreferenced(got);
    }
    raw_to("t object", named("t"), &texture, 0, 4);
    said("GetTexture", METHOD(effect, 53, POOL_OF_HANDLE)(effect, named("t"), &got));
    line("texture", got == texture ? 1 : got == NULL ? 0 : 2);
    if (got == texture) {
        unreferenced(got);
    }
}

static void pass_over(const char *what) {
    UINT passes = 0;
    put(what);
    put("\r\n");
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 1));
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
}

static void range(const char *name, D3DXHANDLE of, UINT start, UINT end) {
    put(name);
    line(" start", start);
    line("end", end);
    said("SetArrayRange", METHOD(effect, 56, RANGE)(effect, of, start, end));
}

static void ranges(void) {
    static const UINT PAIRS[][2] = {{0, 3}, {1, 2}, {2, 2}, {2, 1}, {0, 4}, {3, 3}, {4, 4}, {5, 6}, {0, 0}, {0, 0xffffffffu}};
    DWORD i;
    float data[16];
    for (i = 0; i < sizeof PAIRS / sizeof *PAIRS; i++) {
        range("v", named("v"), PAIRS[i][0], PAIRS[i][1]);
        pass_over("after v");
    }
    range("v", named("v"), 1, 2);
    values_of("v", 16);
    for (i = 0; i < 16; i++) {
        data[i] = (float)(200 + i);
    }
    said("SetValue", METHOD(effect, 20, VALUE_OF)(effect, named("v"), data, 64));
    values_of("v", 16);
    pass_over("after SetValue");
    range("v back", named("v"), 0, 3);
    pass_over("after back");
    range("f", named("f"), 1, 1);
    range("m", named("m"), 1, 1);
    range("s", named("s"), 1, 1);
    range("psa", named("psa"), 1, 1);
    range("one", named("one"), 0, 0);
    range("one", named("one"), 1, 1);
    range("t", named("t"), 0, 0);
    range("null", NULL, 0, 0);
    range("unknown", "nosuch", 0, 0);
    /* テクニックのハンドルを渡すと実機は落ちる。 */
    range("by name", "f", 0, 2);
    pass_over("after f");
}

static void upload(const char *what, UINT start, UINT end) {
    range(what, named("v"), start, end);
    pass_over(what);
}

static void shaped(void) {
    static const float FLOATS[40] = {101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120,
                                     121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140};
    static const struct {
        const char *name;
        UINT values, bytes;
    } SHAPES[] = {{"mc", 12, 128}, {"mr", 12, 128}, {"r3", 9, 64}, {"iv", 8, 32}, {"bv", 3, 16}, {"s", 12, 96}, {"w", 6, 48}};
    float data[16];
    UINT passes = 0;
    DWORD i;
    pass_over("shaped first");
    upload("range 1 2", 1, 2);
    upload("range 2 1", 2, 1);
    upload("range 0 0", 0, 0);
    upload("range 3 3", 3, 3);
    upload("range 4 4", 4, 4);
    upload("range 4 0", 4, 0);
    range("v", named("v"), 5, 0);
    range("v", named("v"), 0, 5);
    range("v", named("v"), 4, 5);
    range("v", named("v"), 5, 5);
    range("r3", named("r3"), 1, 0);
    range("r3", named("r3"), 0, 1);
    range("v", named("v"), 1, 2);
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 1));
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    for (i = 0; i < 16; i++) {
        data[i] = (float)(200 + i);
    }
    said("SetValue", METHOD(effect, 20, VALUE_OF)(effect, named("v"), data, 64));
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    raw_to("inside", named("v"), FLOATS, 0, 4);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("CommitChanges again", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    raw_to("inside zero", named("v"), FLOATS, 0, 0);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    raw_to("inside past", named("v"), FLOATS, 64, 4);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    range("inside", named("v"), 0, 3);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    for (i = 0; i < sizeof SHAPES / sizeof *SHAPES; i++) {
        raw_to(SHAPES[i].name, named(SHAPES[i].name), FLOATS, 0, SHAPES[i].bytes);
        values_of(SHAPES[i].name, SHAPES[i].values);
        raw_to(SHAPES[i].name, named(SHAPES[i].name), FLOATS + 20, 20, 24);
        values_of(SHAPES[i].name, SHAPES[i].values);
    }
    raw_to("mc1", METHOD(effect, 11, ELEMENT_OF)(effect, named("mc"), 1), FLOATS + 30, 0, 20);
    values_of("mc", 12);
}

void entry(void) {
    void *errors = NULL;
    (void)plain_font;
    (void)queried;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    put("d3dxfxmore: start\r\n");
    said("D3DXCreateEffect", D3DXCreateEffect(&device, MORE_EFFECT, sizeof MORE_EFFECT, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect != NULL) {
        queries();
        pool();
        functions();
        shaders();
        pass_over("first");
        raws();
        pass_over("after raw");
        ranges();
        line("Release", METHOD(effect, 2, COUNTED)(effect));
    }
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, SHAPED_EFFECT, sizeof SHAPED_EFFECT, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect != NULL) {
        shaped();
        line("Release", METHOD(effect, 2, COUNTED)(effect));
    }
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, MORE_EFFECT, sizeof MORE_EFFECT, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect != NULL) {
        objects();
    }
    put("d3dxfxmore: end\r\n");
    ExitProcess(42);
}
