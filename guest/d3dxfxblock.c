/*
 * ID3DXEffect の BeginParameterBlock、EndParameterBlock、ApplyParameterBlock、DeleteParameterBlock が何を返し、
 * 引数の値と装置に何をするか。
 *
 * 装置は d3dxsprite.c の手で作った表で、呼ばれた方法を書く。効果の中身は実機で作ったもの (d3dxfxmoredata.h)。
 */
#define D3DXFXPASS
#define D3DXFXVALID
#include "d3dxfx.c"

#include "d3dxfxmoredata.h"
#include "d3dxfxvaliddata.h"

typedef HRESULT(WINAPI *VALUE_OF)(void *, D3DXHANDLE, void *, UINT);
typedef HRESULT(WINAPI *FLOAT_OF)(void *, D3DXHANDLE, float);
typedef HRESULT(WINAPI *OBJECT_SET)(void *, D3DXHANDLE, void *);
typedef HRESULT(WINAPI *RAW)(void *, D3DXHANDLE, const void *, UINT, UINT);
typedef HRESULT(WINAPI *STRING_SET)(void *, D3DXHANDLE, const char *);
typedef HRESULT(WINAPI *STRING_OF)(void *, D3DXHANDLE, const char **);
typedef D3DXHANDLE(WINAPI *ENDED)(void *);
typedef HRESULT(WINAPI *BLOCK)(void *, D3DXHANDLE);
typedef D3DXHANDLE(WINAPI *TECHNIQUE_AT)(void *, UINT);
typedef HRESULT(WINAPI *CHOOSE)(void *, D3DXHANDLE);
typedef D3DXHANDLE(WINAPI *CURRENT_OF)(void *);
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

static void values_of(const char *name, DWORD count) {
    DWORD got[40];
    DWORD i;
    for (i = 0; i < 40; i++) {
        got[i] = 0x22222222;
    }
    said("GetValue", METHOD(effect, 21, VALUE_OF)(effect, named(name), got, count * 4));
    words(name, got, count);
}

static void set_float(const char *name, float value) {
    said("SetFloat", METHOD(effect, 30, FLOAT_OF)(effect, named(name), value));
}

static void set_value(const char *name, float first, DWORD count) {
    float data[40];
    DWORD i;
    for (i = 0; i < 40; i++) {
        data[i] = first + (float)i;
    }
    said("SetValue", METHOD(effect, 20, VALUE_OF)(effect, named(name), data, count * 4));
}

static void begin_block(void) {
    said("BeginParameterBlock", METHOD(effect, 73, EFFECT_PLAIN)(effect));
}

static D3DXHANDLE end_block(const char *what) {
    D3DXHANDLE block = METHOD(effect, 74, ENDED)(effect);
    /* ハンドルの番地はヒープしだいなので、NULL でないかだけを書く。 */
    line(what, block != NULL);
    return block;
}

static void apply(const char *what, D3DXHANDLE block) {
    put(what);
    said(": ApplyParameterBlock", METHOD(effect, 75, BLOCK)(effect, block));
}

static void delete_block(const char *what, D3DXHANDLE block) {
    put(what);
    said(": DeleteParameterBlock", METHOD(effect, 76, BLOCK)(effect, block));
}

static void string_now(void) {
    const char *string = NULL;
    said("GetString", METHOD(effect, 51, STRING_OF)(effect, named("name"), &string));
    text("name", string);
}

static void basics(void) {
    seen_count = 0;
    D3DXHANDLE first, second, empty;
    UINT passes = 0;
    static const float RAW_FLOATS[4] = {601, 602, 603, 604};
    end_block("end without begin");
    apply("null", NULL);
    delete_block("null", NULL);
    apply("by name", "v");
    apply("parameter", named("v"));
    begin_block();
    begin_block();
    set_float("one", 100);
    set_value("v", 200, 16);
    set_value("f", 300, 3);
    values_of("one", 1);
    values_of("v", 16);
    values_of("f", 3);
    first = end_block("first");
    values_of("one", 1);
    begin_block();
    set_float("one", 400);
    said("SetString", METHOD(effect, 50, STRING_SET)(effect, named("name"), "blocked"));
    said("SetTexture", METHOD(effect, 52, OBJECT_SET)(effect, named("t"), &textures[0]));
    said("SetRawValue", METHOD(effect, 78, RAW)(effect, named("v"), RAW_FLOATS, 16, 16));
    said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, METHOD(effect, 12, TECHNIQUE_AT)(effect, 0)));
    string_now();
    values_of("v", 16);
    second = end_block("second");
    string_now();
    begin_block();
    empty = end_block("empty");
    apply("first", first);
    values_of("one", 1);
    values_of("v", 16);
    values_of("f", 3);
    apply("second", second);
    values_of("one", 1);
    values_of("v", 16);
    string_now();
    set_float("one", 1);
    apply("first again", first);
    values_of("one", 1);
    apply("empty", empty);
    /* 記録の中の Apply。 */
    begin_block();
    apply("inside", first);
    set_float("one", 500);
    said("BeginParameterBlock inside", METHOD(effect, 73, EFFECT_PLAIN)(effect));
    second = end_block("third");
    values_of("one", 1);
    apply("third", second);
    values_of("one", 1);
    /* パスの中。 */
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 1));
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    set_value("v", 700, 16);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    begin_block();
    set_value("v", 800, 16);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    first = end_block("fourth");
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    apply("fourth", first);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    delete_block("first", first);
    delete_block("first again", first);
    apply("deleted", first);
    delete_block("empty", empty);
    begin_block();
    set_float("one", 900);
    /* 記録を終えないで Release する。 */
}

static void begin_effect(UINT flags) {
    UINT passes = 0;
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, flags));
}

static void end_effect(void) {
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
}

static void edges(void) {
    seen_count = 0;
    D3DXHANDLE a, b, texture_block, empty;
    float one = 10;
    /*
     * 記録した SetRawValue は位置と長さを入れ替え、記録の中で適用すると入れ替えて覚え直す。位置と長さが違うと
     * 覚えた写しの外を読んで答えが走るたびに変わるので、同じにする。
     */
    static const float wide[4] = {10, 11, 12, 13};
    said("SetFloat", METHOD(effect, 30, FLOAT_OF)(effect, named("one"), one));
    begin_block();
    set_float("one", 100);
    set_value("v", 200, 16);
    said("SetValue v1", METHOD(effect, 78, RAW)(effect, named("v"), wide, 16, 16));
    set_float("one", 101);
    a = end_block("a");
    apply("a", a);
    values_of("one", 1);
    values_of("v", 16);
    /* 記録の中の Apply は値をすぐ変えるか。 */
    set_float("one", 10);
    begin_block();
    apply("inside", a);
    values_of("one", 1);
    b = end_block("b");
    values_of("one", 1);
    apply("b", b);
    values_of("one", 1);
    delete_block("b", b);
    apply("b deleted", b);
    values_of("one", 1);
    delete_block("a", a);
    delete_block("a again", a);
    apply("a deleted", a);
    begin_block();
    empty = end_block("empty");
    apply("empty", empty);
    delete_block("empty", empty);
    delete_block("empty again", empty);
    /* テクスチャの参照。 */
    said("SetTexture", METHOD(effect, 52, OBJECT_SET)(effect, named("t"), &textures[1]));
    begin_block();
    said("SetTexture", METHOD(effect, 52, OBJECT_SET)(effect, named("t"), &textures[0]));
    said("SetTexture", METHOD(effect, 52, OBJECT_SET)(effect, named("t"), &textures[0]));
    said("SetTexture null", METHOD(effect, 52, OBJECT_SET)(effect, named("t"), NULL));
    said("SetTexture", METHOD(effect, 52, OBJECT_SET)(effect, named("t"), &textures[0]));
    texture_block = end_block("texture");
    apply("texture", texture_block);
    apply("texture again", texture_block);
    delete_block("texture", texture_block);
    /* 記録の中の失敗する呼び出し。 */
    begin_block();
    said("SetFloat null", METHOD(effect, 30, FLOAT_OF)(effect, NULL, 1));
    said("SetValue short", METHOD(effect, 20, VALUE_OF)(effect, named("v"), &one, 4));
    a = end_block("failed");
    apply("failed", a);
    delete_block("failed", a);
    /* Begin とパスの中。 */
    begin_effect(1);
    begin_block();
    a = end_block("inside begin");
    end_effect();
    begin_block();
    set_float("one", 600);
    begin_effect(1);
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    end_effect();
    a = end_block("around begin");
    values_of("one", 1);
    values_of("v", 16);
    values_of("f", 3);
    begin_effect(1);
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    apply("in pass", a);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    end_effect();
    values_of("one", 1);
    /* 値が同じでも送り直すか。 */
    begin_block();
    set_value("v", 900, 16);
    b = end_block("v block");
    apply("v", b);
    begin_effect(1);
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    apply("v in pass", b);
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    end_effect();
}

static D3DXHANDLE one_block(const char *what, float value) {
    begin_block();
    set_float("one", value);
    return end_block(what);
}

static void after(const char *what, D3DXHANDLE block) {
    float zero = 0;
    said("SetFloat", METHOD(effect, 30, FLOAT_OF)(effect, named("one"), zero));
    apply(what, block);
    values_of("one", 1);
}

/* 消していないブロックは、他を消しても自分の中身のまま。 */
static void positions(void) {
    seen_count = 0;
    D3DXHANDLE a, b, c, d;
    a = one_block("a", 1);
    b = one_block("b", 2);
    c = one_block("c", 3);
    delete_block("b", b);
    after("a", a);
    after("c", c);
    d = one_block("d", 4);
    after("a", a);
    after("c", c);
    after("d", d);
    delete_block("a", a);
    after("c", c);
    after("d", d);
    delete_block("d", d);
    after("c", c);
    delete_block("c", c);
    after("c", c);
}

/* 記録の途中の Begin。 */
static void begun_while_recording(void) {
    D3DXHANDLE block, second;
    float zero = 0;
    said("SetFloat", METHOD(effect, 30, FLOAT_OF)(effect, named("one"), zero));
    begin_block();
    set_float("one", 5);
    begin_effect(1);
    set_float("one", 6);
    values_of("one", 1);
    end_effect();
    set_float("one", 7);
    values_of("one", 1);
    begin_block();
    set_float("one", 8);
    block = end_block("after begin");
    values_of("one", 1);
    apply("after begin", block);
    values_of("one", 1);
    /* Begin だけで End しない。 */
    begin_block();
    set_float("one", 9);
    begin_effect(1);
    second = end_block("ended inside");
    values_of("one", 1);
    end_effect();
    apply("ended inside", second);
    values_of("one", 1);
}

typedef HRESULT(WINAPI *FLOATS)(void *, D3DXHANDLE, const float *, UINT);

static void whole_v(const char *what) {
    put(what);
    put("\r\n");
    values_of("v", 16);
}

/* 記録は呼び出しの何を覚えるか。 */
static void what_is_kept(void) {
    static float data[16];
    D3DXHANDLE block;
    int i;
    for (i = 0; i < 16; i++) data[i] = 701.0f + i;
    set_value("v", 100, 16);
    said("SetRawValue 8 32", METHOD(effect, 78, RAW)(effect, named("v"), data, 8, 32));
    whole_v("direct");
    set_value("v", 100, 16);
    begin_block();
    /* 記録した SetRawValue は、位置と長さを入れ替えて適用される。 */
    said("SetRawValue 8 32", METHOD(effect, 78, RAW)(effect, named("v"), data, 8, 32));
    said("SetRawValue 0 16", METHOD(effect, 78, RAW)(effect, named("v"), data, 0, 16));
    block = end_block("raw");
    for (i = 0; i < 16; i++) data[i] = 801.0f + i;
    apply("raw", block);
    whole_v("raw applied");
    set_value("v", 100, 16);
    begin_block();
    said("SetFloatArray", METHOD(effect, 32, FLOATS)(effect, named("v"), data, 2));
    block = end_block("two");
    for (i = 0; i < 16; i++) data[i] = 901.0f + i;
    set_value("v", 200, 16);
    apply("two", block);
    whole_v("two applied");
    set_value("v", 100, 16);
    begin_block();
    said("SetValue", METHOD(effect, 20, VALUE_OF)(effect, named("v"), data, sizeof data));
    block = end_block("whole");
    for (i = 0; i < 16; i++) data[i] = 1001.0f + i;
    apply("whole", block);
    whole_v("whole applied");
    begin_block();
    said("SetTexture", METHOD(effect, 52, OBJECT_SET)(effect, named("t"), &textures[0]));
    begin_effect(1);
    end_effect();
}

static void strings(void) {
    D3DXHANDLE block;
    begin_block();
    said("SetString", METHOD(effect, 50, STRING_SET)(effect, named("name"), "first"));
    said("SetString", METHOD(effect, 50, STRING_SET)(effect, named("name"), "second"));
    block = end_block("string");
    string_now();
    apply("string", block);
    string_now();
    said("SetString", METHOD(effect, 50, STRING_SET)(effect, named("name"), "third"));
    apply("string", block);
    string_now();
    delete_block("string", block);
    string_now();
}

static void techniques(void) {
    seen_count = 0;
    D3DXHANDLE block, current;
    void *errors = NULL;
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, VALID_EFFECT, sizeof VALID_EFFECT, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect == NULL) {
        return;
    }
    current = METHOD(effect, 59, CURRENT_OF)(effect);
    handle("current", current);
    begin_block();
    said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, METHOD(effect, 12, TECHNIQUE_AT)(effect, 1)));
    handle("inside", METHOD(effect, 59, CURRENT_OF)(effect));
    block = end_block("technique");
    handle("after end", METHOD(effect, 59, CURRENT_OF)(effect));
    said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, current));
    apply("technique", block);
    handle("after apply", METHOD(effect, 59, CURRENT_OF)(effect));
    line("Release", METHOD(effect, 2, COUNTED)(effect));
}

void entry(void) {
    void *errors = NULL;
    (void)plain_font;
    (void)queried;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    put("d3dxfxblock: start\r\n");
    said("D3DXCreateEffect", D3DXCreateEffect(&device, MORE_EFFECT, sizeof MORE_EFFECT, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect != NULL) {
        basics();
        line("Release", METHOD(effect, 2, COUNTED)(effect));
    }
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, MORE_EFFECT, sizeof MORE_EFFECT, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect != NULL) {
        edges();
        line("Release", METHOD(effect, 2, COUNTED)(effect));
    }
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, MORE_EFFECT, sizeof MORE_EFFECT, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect != NULL) {
        positions();
        what_is_kept();
        strings();
        begun_while_recording();
        line("Release", METHOD(effect, 2, COUNTED)(effect));
    }
    techniques();
    put("d3dxfxblock: end\r\n");
    ExitProcess(42);
}
