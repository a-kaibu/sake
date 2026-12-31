/*
 * ID3DXEffect の状態を保存しない Begin (D3DXFX_DONOTSAVESTATE) の後の、BeginPass と CommitChanges が装置に何を呼ぶか。
 */
#define D3DXFXAPPLY
#include "d3dxfxpass.h"

typedef struct {
    const char *name;
    const DWORD *words;
    DWORD bytes;
} Compiled;

#include "d3dxfxapplydata.h"

static int created(const char *name, const DWORD *data, DWORD bytes) {
    void *errors = NULL;
    DWORD i;
    put(name);
    put("\r\n");
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, bytes, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect == NULL) {
        return 0;
    }
    for (i = 0; i < 2; i++) {
        const char *const names[] = {"tex", "tex2"};
        D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, names[i]);
        if (at != NULL) {
            METHOD(effect, 52, OBJECT_AT)(effect, at, &textures[i]);
        }
    }
    return 1;
}

static void release(void) {
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

/* テクニックの全てのパスを順に通す。 */
static void every_pass(void) {
    UINT count = begin("Begin", 1), i;
    for (i = 0; i < count; i++) {
        pass(i);
        plain("CommitChanges same", 65);
        plain("EndPass", 66);
    }
    plain("End", 67);
}

/* パスの中で、同じ値、違う値、使っていない引数を書いての CommitChanges。 */
static void commits(const char *changed, const char *unused) {
    begin("Begin", 1);
    pass(0);
    set_float(changed, 0.5f);
    plain("CommitChanges changed", 65);
    set_float(changed, 0.5f);
    plain("CommitChanges same value", 65);
    if (unused != NULL) {
        set_float(unused, 7.0f);
        plain("CommitChanges unused", 65);
    }
    plain("EndPass", 66);
    set_float(changed, 0.25f);
    plain("CommitChanges outside", 65);
    pass(0);
    plain("CommitChanges after pass", 65);
    plain("EndPass", 66);
    plain("End", 67);
}

static void fixed_function(const char *name, const DWORD *data, DWORD bytes, const char *changed, const char *unused) {
    if (!created(name, data, bytes)) {
        return;
    }
    plain("End early", 67);
    plain("EndPass early", 66);
    plain("CommitChanges early", 65);
    said("BeginPass early", METHOD(effect, 64, PASS)(effect, 0));
    every_pass();
    every_pass();
    commits(changed, unused);
    begin("Begin", 1);
    begin("Begin twice", 1);
    pass(0);
    said("BeginPass twice", METHOD(effect, 64, PASS)(effect, 0));
    said("BeginPass past", METHOD(effect, 64, PASS)(effect, 9));
    plain("End inside", 67);
    plain("EndPass after End", 66);
    said("BeginPass after End", METHOD(effect, 64, PASS)(effect, 0));
    begin("Begin null", 1);
    said("BeginPass past", METHOD(effect, 64, PASS)(effect, 9));
    plain("End", 67);
    release();
}

/* 状態の名前ごとの番号と、呼び出しの先。 */
static void every_state(const Compiled *effect_of) {
    if (!created(effect_of->name, effect_of->words, effect_of->bytes)) {
        return;
    }
    every_pass();
    release();
}

/* 引数の大きさいっぱいを書く。 */
static void set_whole(const char *name, float value, UINT bytes) {
    float words[4] = {value, value + 1.0f, value + 2.0f, value + 3.0f};
    D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, name);
    put("set ");
    put(name);
    put("\r\n");
    METHOD(effect, 20, BYTES_AT)(effect, at, words, bytes);
}

static void set_texture(const char *name, int which) {
    D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, name);
    put("set ");
    put(name);
    put("\r\n");
    METHOD(effect, 52, OBJECT_AT)(effect, at, &textures[which]);
}

/* 引数を二つか三つ書くごとに、CommitChanges が何をどの順に送り直すか。 */
static void changes(void) {
    static const char *const NAMES[] = {"color", "size", "flag", "low"};
    static const UINT BYTES[] = {16, 4, 4, 4};
    DWORD i, j;
    if (!created(COMMIT.name, COMMIT.words, COMMIT.bytes)) {
        return;
    }
    begin("Begin", 1);
    pass(0);
    for (i = 0; i < 4; i++) {
        set_whole(NAMES[i], 1.5f, BYTES[i]);
        plain("CommitChanges one", 65);
        for (j = 0; j < 4; j++) {
            if (i != j) {
                set_whole(NAMES[i], 0.5f, BYTES[i]);
                set_whole(NAMES[j], 0.25f, BYTES[j]);
                plain("CommitChanges two", 65);
            }
        }
    }
    set_whole(NAMES[3], 0.75f, BYTES[3]);
    set_whole(NAMES[0], 0.75f, BYTES[0]);
    set_whole(NAMES[2], 0.75f, BYTES[2]);
    plain("CommitChanges three", 65);
    set_whole(NAMES[2], 0.125f, BYTES[2]);
    set_whole(NAMES[2], 0.625f, BYTES[2]);
    set_whole(NAMES[0], 0.125f, BYTES[0]);
    plain("CommitChanges again", 65);
    set_texture("tex", 1);
    set_whole(NAMES[1], 0.5f, BYTES[1]);
    plain("CommitChanges texture", 65);
    set_texture("tex2", 0);
    plain("CommitChanges texture unused", 65);
    plain("EndPass", 66);
    pass(0);
    plain("EndPass", 66);
    plain("End", 67);
    release();
}

void entry(void) {
    DWORD i;
    (void)plain_font;
    (void)parameter;
    (void)queried;
    (void)scenes;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    for (i = 0; i < sizeof EFFECTS / sizeof EFFECTS[0]; i++) {
        every_state(&EFFECTS[i]);
    }
    changes();
    fixed_function("states", PASS_STATES, sizeof PASS_STATES, "fog", "stencil");
    fixed_function("fixed", PASS_FIXED, sizeof PASS_FIXED, "fog", NULL);
    put("d3dxfxapply: end\r\n");
    ExitProcess(42);
}
