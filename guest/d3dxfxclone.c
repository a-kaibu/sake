/*
 * ID3DXEffect の CloneEffect が何を返し、複製が何を持ち、装置に何をするか。
 *
 * 装置は d3dxsprite.c の手で作った表で、呼ばれた方法を書く。効果の中身は実機で作ったもの (d3dxfxmoredata.h)。
 */
#define D3DXFXPASS
#define D3DXFXVALID
#define D3DXFXCLONE
#include "d3dxfx.c"

#include "d3dxfxmoredata.h"
#include "d3dxfxvaliddata.h"
#include "d3dxfxshapedata.h"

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
    DWORD got[64];
    DWORD i;
    for (i = 0; i < 64; i++) {
        got[i] = 0x22222222;
    }
    said("GetValue", METHOD(effect, 21, VALUE_OF)(effect, named(name), got, count * 4));
    words(name, got, count);
}

static void set_float(const char *name, float value) {
    said("SetFloat", METHOD(effect, 30, FLOAT_OF)(effect, named(name), value));
}

static void set_value(const char *name, float first, DWORD count) {
    float data[64];
    DWORD i;
    for (i = 0; i < 64; i++) {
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

typedef HRESULT(WINAPI *VALUE_GET)(void *, D3DXHANDLE, void *);
typedef HRESULT(WINAPI *CLONE)(void *, void *, void **);
typedef HRESULT(WINAPI *OBJECT_OF)(void *, D3DXHANDLE, void **);
typedef HRESULT(WINAPI *MANAGER_SET)(void *, void *);
typedef HRESULT(WINAPI *MANAGER_GET)(void *, void **);

/* もう一つの装置。呼ばれた方法の前に [other] を書く。 */
static Object other = {device_table, 0};

static DWORD WINAPI manager_query(void *self, const void *iid, void **out_object) {
    (void)self;
    (void)iid;
    *out_object = NULL;
    return 0x80004002u;
}

static DWORD WINAPI manager_add(void *self) {
    (void)self;
    put("  manager AddRef\r\n");
    return 2;
}

static DWORD WINAPI manager_release(void *self) {
    (void)self;
    put("  manager Release\r\n");
    return 1;
}

static void *manager_table[] = {(void *)manager_query, (void *)manager_add, (void *)manager_release};
static Object manager = {manager_table, 0};

static void begin_effect(UINT flags) {
    UINT passes = 0;
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, flags));
}

static void end_effect(void) {
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
}

static void *clone_of(const char *what, void *from, void *device_of) {
    void *made = (void *)0x11111111;
    put(what);
    said(": CloneEffect", METHOD(from, 77, CLONE)(from, device_of, &made));
    if (made == (void *)0x11111111) {
        put("out untouched\r\n");
        return NULL;
    }
    line("out", made != NULL);
    return made;
}

static void released(const char *what, void *object) {
    put(what);
    put("\r\n");
    line("Release", METHOD(object, 2, COUNTED)(object));
}

/* 効果 `of` の値と状態。`effect` を一時に替えて調べる。 */
static void state_of(const char *what, void *of) {
    void *held = effect;
    void *texture = NULL, *set = NULL;
    const char *string = NULL;
    D3DXHANDLE current;
    put(what);
    put(":\r\n");
    effect = of;
    values_of("one", 1);
    values_of("v", 16);
    values_of("f", 3);
    said("GetString", METHOD(effect, 51, STRING_OF)(effect, named("name"), &string));
    text("name", string);
    said("GetTexture", METHOD(effect, 53, OBJECT_OF)(effect, named("t"), &texture));
    line("texture 0", texture == (void *)&textures[0]);
    line("texture 1", texture == (void *)&textures[1]);
    if (texture != NULL) {
        METHOD(texture, 2, COUNTED)(texture);
    }
    current = METHOD(effect, 59, CURRENT_OF)(effect);
    line("technique 0", current == METHOD(effect, 12, TECHNIQUE_AT)(effect, 0));
    line("technique 1", current != NULL && current == METHOD(effect, 12, TECHNIQUE_AT)(effect, 1));
    said("GetStateManager", METHOD(effect, 72, MANAGER_GET)(effect, &set));
    line("manager", set == (void *)&manager);
    if (set != NULL) {
        METHOD(set, 2, COUNTED)(set);
    }
    effect = held;
}

static void passes_of(const char *what, void *of) {
    void *held = effect;
    put(what);
    put(":\r\n");
    effect = of;
    begin_effect(0);
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    end_effect();
    effect = held;
}

static void *created(DWORD flags) {
    void *made = NULL, *errors = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, MORE_EFFECT, sizeof MORE_EFFECT, NULL, NULL, flags, NULL, &made, &errors));
    return made;
}

static void written(void) {
    set_float("one", 100);
    set_value("v", 200, 16);
    set_value("f", 300, 3);
    said("SetString", METHOD(effect, 50, STRING_SET)(effect, named("name"), "cloned"));
    said("SetTexture", METHOD(effect, 52, OBJECT_SET)(effect, named("t"), &textures[1]));
    said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, METHOD(effect, 12, TECHNIQUE_AT)(effect, 1)));
    said("SetStateManager", METHOD(effect, 71, MANAGER_SET)(effect, &manager));
}

static void copies(void) {
    void *first, *second;
    D3DXHANDLE block, one;
    float got = 0;
    seen_count = 0;
    effect = created(0);
    if (effect == NULL) {
        return;
    }
    line("null device", 0);
    clone_of("null device", effect, NULL);
    said("null out", METHOD(effect, 77, CLONE)(effect, &device, NULL));
    first = clone_of("fresh", effect, &device);
    if (first == NULL) {
        return;
    }
    line("same object", first == effect);
    state_of("fresh clone", first);
    released("fresh", first);
    written();
    begin_block();
    set_float("one", 400);
    block = end_block("block");
    one = named("one");
    first = clone_of("written", effect, &device);
    if (first == NULL) {
        return;
    }
    state_of("source", effect);
    state_of("clone", first);
    {
        void *held = effect;
        effect = first;
        line("same handle", named("one") == one);
        said("GetFloat by source handle", METHOD(effect, 31, VALUE_GET)(effect, one, &got));
        line("got", *(DWORD *)&got);
        apply("source block on clone", block);
        set_float("one", 500);
        effect = held;
    }
    values_of("one", 1);
    set_float("one", 600);
    {
        void *held = effect;
        effect = first;
        values_of("one", 1);
        effect = held;
    }
    /* 手で作ったマネージャーは状態の方法を持たないので外す。 */
    said("SetStateManager null", METHOD(effect, 71, MANAGER_SET)(effect, NULL));
    passes_of("source passes", effect);
    passes_of("clone passes", first);
    passes_of("clone passes again", first);
    released("source", effect);
    effect = NULL;
    state_of("clone after source", first);
    second = clone_of("clone of clone", first, &device);
    released("clone", first);
    if (second != NULL) {
        state_of("second", second);
        released("second", second);
    }
}

/* Begin の中、パラメーターブロックの記録の中、別の装置。 */
static void moments(void) {
    void *first;
    D3DXHANDLE block;
    seen_count = 0;
    effect = created(0);
    if (effect == NULL) {
        return;
    }
    begin_effect(0);
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    first = clone_of("inside pass", effect, &device);
    if (first != NULL) {
        void *held = effect;
        effect = first;
        said("clone CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
        said("clone EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
        end_effect();
        effect = held;
        released("inside pass clone", first);
    }
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    end_effect();
    begin_block();
    set_float("one", 700);
    first = clone_of("recording", effect, &device);
    if (first != NULL) {
        void *held = effect;
        effect = first;
        values_of("one", 1);
        set_float("one", 800);
        values_of("one", 1);
        block = end_block("clone end");
        effect = held;
        released("recording clone", first);
    }
    block = end_block("source end");
    apply("source", block);
    first = clone_of("other device", effect, &other);
    released("source", effect);
    if (first != NULL) {
        effect = first;
        passes_of("other passes", first);
        released("other", first);
    }
    effect = NULL;
}

static void refused(DWORD flags) {
    void *first;
    seen_count = 0;
    line("flags", flags);
    effect = created(flags);
    if (effect == NULL) {
        return;
    }
    first = clone_of("flagged", effect, &device);
    if (first != NULL) {
        state_of("flagged clone", first);
        passes_of("flagged passes", first);
        released("flagged clone", first);
    }
    released("flagged", effect);
    effect = NULL;
}

/* 引数の型ごとに、複製がどの値を持つか。 */
typedef struct {
    const char *name;
    DWORD words;
} Typed;

static void each_value(const Typed *list, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        values_of(list[i].name, list[i].words);
    }
}

static void typed(const char *what, const DWORD *data, DWORD length, const Typed *list, DWORD count, DWORD technique) {
    void *made = NULL, *errors = NULL, *first, *source;
    D3DXHANDLE handle;
    float one = 900;
    DWORD i, got[40];
    seen_count = 0;
    put(what);
    put(":\r\n");
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, length, NULL, NULL, 0, NULL, &made, &errors));
    if (made == NULL) {
        return;
    }
    effect = made;
    for (i = 0; i < count; i++) {
        set_value(list[i].name, (float)(100 * (i + 1)), list[i].words);
    }
    said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, METHOD(effect, 12, TECHNIQUE_AT)(effect, technique)));
    put("source:\r\n");
    each_value(list, count);
    first = clone_of("typed", effect, &device);
    if (first == NULL) {
        return;
    }
    handle = named(list[0].name);
    source = effect;
    effect = first;
    put("clone:\r\n");
    each_value(list, count);
    line("current", METHOD(effect, 59, CURRENT_OF)(effect) == METHOD(effect, 12, TECHNIQUE_AT)(effect, technique));
    line("current 0", METHOD(effect, 59, CURRENT_OF)(effect) == METHOD(effect, 12, TECHNIQUE_AT)(effect, 0));
    /* 元のハンドルは、複製のどちらの値を読み書きするか。 */
    said("SetValue by source handle", METHOD(effect, 20, VALUE_OF)(effect, handle, &one, 4));
    got[0] = 0x22222222;
    said("GetValue by source handle", METHOD(effect, 21, VALUE_OF)(effect, handle, got, 4));
    words("got", got, 1);
    values_of(list[0].name, 1);
    effect = source;
    values_of(list[0].name, 1);
    released("typed source", source);
    released("typed clone", first);
    effect = NULL;
}


static void shapes(void) {
    static const Typed LIST[] = {{"a", 5}, {"c", 6}, {"d", 9}, {"e", 8}, {"g", 8}, {"h", 32}, {"i2", 12}, {"j", 12}, {"k", 4}, {"l", 9},
                                 {"m3", 12}, {"n3", 12}, {"p", 2}, {"q", 6}, {"qs", 12}, {"iv", 8}, {"bs", 3}, {"rm", 18}, {"cm", 18}, {"r", 14},
                                 {"v3", 3}, {"v2", 2}, {"big", 16}, {"tail", 3}, {"ts", 9}, {"us", 34}};
    typed("shapes", SHAPES_EFFECT, sizeof SHAPES_EFFECT, LIST, sizeof LIST / sizeof LIST[0], 0);
}


typedef HRESULT(WINAPI *DESC_OF)(void *, D3DXHANDLE, void *);

/* 別の効果のハンドルを渡した時に、どちらの効果が変わるか。 */
static void foreign(const char *what, const DWORD *data, DWORD length, const char *name) {
    void *first = NULL, *second = NULL, *errors = NULL;
    D3DXHANDLE handle, technique, pass, later, recorded;
    DWORD desc[11], i;
    seen_count = 0;
    put(what);
    put(":\r\n");
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, length, NULL, NULL, 0, NULL, &first, &errors));
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, length, NULL, NULL, 0, NULL, &second, &errors));
    if (first == NULL || second == NULL) {
        return;
    }
    effect = first;
    handle = named(name);
    technique = METHOD(effect, 12, TECHNIQUE_AT)(effect, 0);
    pass = METHOD(effect, 14, CHILD_OF)(effect, technique, 0);
    effect = second;
    for (i = 0; i < 11; i++) {
        desc[i] = 0x22222222;
    }
    said("GetParameterDesc", METHOD(effect, 4, DESC_OF)(effect, handle, desc));
    words("class type rows columns elements", desc + 2, 5);
    said("SetFloat", METHOD(effect, 30, FLOAT_OF)(effect, handle, 55));
    {
        float got = 0;
        said("GetFloat", METHOD(effect, 31, VALUE_GET)(effect, handle, &got));
        line("got", *(DWORD *)&got);
    }
    values_of(name, 1);
    effect = first;
    values_of(name, 1);
    effect = second;
    said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, technique));
    line("current is own 0", METHOD(effect, 59, CURRENT_OF)(effect) == METHOD(effect, 12, TECHNIQUE_AT)(effect, 0));
    line("current is other", METHOD(effect, 59, CURRENT_OF)(effect) == technique);
    for (i = 0; i < 11; i++) {
        desc[i] = 0x22222222;
    }
    said("GetPassDesc", METHOD(effect, 6, DESC_OF)(effect, pass, desc));
    line("annotations", desc[1]);
    effect = first;
    later = METHOD(effect, 12, TECHNIQUE_AT)(effect, 1);
    effect = second;
    said("SetTechnique later", METHOD(effect, 58, CHOOSE)(effect, later));
    for (i = 0; i < 3; i++) {
        line("current is own", METHOD(effect, 59, CURRENT_OF)(effect) == METHOD(effect, 12, TECHNIQUE_AT)(effect, i));
    }
    /* 片方が記録している時に、もう片方のハンドルで書く。 */
    begin_block();
    said("SetFloat while second records", METHOD(effect, 30, FLOAT_OF)(effect, handle, 66));
    effect = first;
    values_of(name, 1);
    effect = second;
    recorded = end_block("second block");
    /* 記録した呼び出しは、どちらの効果に当てるとどちらを変えるか。 */
    effect = first;
    set_float(name, 11);
    apply("second block on first", recorded);
    values_of(name, 1);
    effect = second;
    apply("second block on second", recorded);
    values_of(name, 1);
    effect = first;
    values_of(name, 1);
    /* 中身の違う効果のテクニックのハンドルは、何を選ぶか。 */
    {
        void *third = NULL;
        D3DXHANDLE good;
        said("D3DXCreateEffect", D3DXCreateEffect(&device, VALID_EFFECT, sizeof VALID_EFFECT, NULL, NULL, 0, NULL, &third, &errors));
        effect = third;
        good = METHOD(effect, 12, TECHNIQUE_AT)(effect, 1);
        effect = second;
        said("SetTechnique 0", METHOD(effect, 58, CHOOSE)(effect, METHOD(effect, 12, TECHNIQUE_AT)(effect, 0)));
        said("SetTechnique other", METHOD(effect, 58, CHOOSE)(effect, good));
        for (i = 0; i < 3; i++) {
            line("current is own", METHOD(effect, 59, CURRENT_OF)(effect) == METHOD(effect, 12, TECHNIQUE_AT)(effect, i));
        }
        line("current is third", METHOD(effect, 59, CURRENT_OF)(effect) == good);
        released("third", third);
        effect = first;
    }
    begin_block();
    effect = second;
    said("SetFloat while first records", METHOD(effect, 30, FLOAT_OF)(effect, handle, 77));
    effect = first;
    values_of(name, 1);
    end_block("first block");
    values_of(name, 1);
    /* テクスチャ二つを持つ効果の複製が、参照を増やす順。 */
    said("SetTexture tex", METHOD(effect, 52, OBJECT_SET)(effect, named("tex"), &textures[0]));
    said("SetTexture tex2", METHOD(effect, 52, OBJECT_SET)(effect, named("tex2"), &textures[1]));
    {
        void *made = clone_of("textured", first, &device);
        if (made != NULL) {
            released("textured clone", made);
        }
    }
    released("second", second);
    released("first", first);
    effect = NULL;
}

void entry(void) {
    (void)plain_font;
    (void)queried;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    put("d3dxfxclone: start\r\n");
    {
        static const Typed MORE[] = {{"one", 1}, {"v", 16}, {"f", 3}, {"n", 2}, {"b", 1}, {"m", 18}, {"s", 12}};
        static const Typed USAGE[] = {{"world", 16}, {"color", 4}, {"unused", 4}, {"mode", 1}, {"arr", 16}, {"st", 8}, {"flag", 1}, {"power", 1}};
        foreign("foreign", USAGE_EFFECT, sizeof USAGE_EFFECT, "power");
        shapes();
        typed("more", MORE_EFFECT, sizeof MORE_EFFECT, MORE, 7, 0);
        typed("usage", USAGE_EFFECT, sizeof USAGE_EFFECT, USAGE, 8, 1);
    }
    copies();
    moments();
    refused(1u << 11); /* D3DXFX_NOT_CLONEABLE */
    put("d3dxfxclone: end\r\n");
    ExitProcess(42);
}
