/*
 * ID3DXEffect の ValidateTechnique、FindNextValidTechnique、IsParameterUsed が何を返し、装置に何を呼ぶか。
 *
 * 装置は d3dxsprite.c の手で作った表で、呼ばれた方法を書く。失敗させる呼び出しを選んで、戻り値の扱いを見る。
 * 効果の中身は実機で作ったもの (sake に D3DXCreateEffectCompiler は無い)。
 */
#define D3DXFXPASS
#define D3DXFXVALID
#include "d3dxfx.c"

#include "d3dxfxvaliddata.h"
#include "d3dxfxpassdata.h"
#include "d3dxfxconstdata.h"

typedef HRESULT(WINAPI *CHOOSE)(void *, D3DXHANDLE);
typedef HRESULT(WINAPI *NEXT)(void *, D3DXHANDLE, D3DXHANDLE *);
typedef D3DXHANDLE(WINAPI *CURRENT_OF)(void *);
typedef BOOL(WINAPI *USED)(void *, D3DXHANDLE, D3DXHANDLE);
typedef D3DXHANDLE(WINAPI *TECHNIQUE_AT)(void *, UINT);
typedef D3DXHANDLE(WINAPI *TECHNIQUE_NAMED)(void *, const char *);
typedef HRESULT(WINAPI *OBJECT_AT)(void *, D3DXHANDLE, void *);
typedef D3DXHANDLE(WINAPI *ELEMENT_OF)(void *, D3DXHANDLE, UINT);
typedef HRESULT(WINAPI *BEGIN)(void *, UINT *, DWORD);
typedef HRESULT(WINAPI *PASS)(void *, UINT);
typedef HRESULT(WINAPI *EFFECT_PLAIN)(void *);

int _fltused = 1;

/* 失敗させる呼び出し: 装置の方法の番号と、見る引数の番号と値。番号 0 は何も失敗させない。 */
static DWORD fail_slot, fail_argument, fail_value, fail_result;

/* BeginStateBlock の入れ子の深さ。記録の中の呼び出しの値は装置に残らないので書かない。 */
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
}

/* 二つ目の失敗させる呼び出し (引数は見ない)。 */
static DWORD second_slot, second_result;

static DWORD fx_result(DWORD slot, const DWORD *a) {
    if (slot == second_slot) {
        return second_result;
    }
    return slot == fail_slot && (fail_argument > 3 || a[fail_argument] == fail_value) ? fail_result : 0;
}

static void failing(const char *what, DWORD slot, DWORD argument, DWORD value, DWORD result) {
    put("fail ");
    put(what);
    put("\r\n");
    fail_slot = slot;
    fail_argument = argument;
    fail_value = value;
    fail_result = result;
}

static D3DXHANDLE technique_at(UINT at) {
    return METHOD(effect, 12, TECHNIQUE_AT)(effect, at);
}

static D3DXHANDLE technique_named(const char *name) {
    return METHOD(effect, 13, TECHNIQUE_NAMED)(effect, name);
}

static void validate(const char *what, D3DXHANDLE technique) {
    put(what);
    said(": Validate", METHOD(effect, 60, CHOOSE)(effect, technique));
}

static void current(void) {
    handle("current", METHOD(effect, 59, CURRENT_OF)(effect));
}

static void chain(void) {
    D3DXHANDLE technique = NULL, next;
    int i;
    for (i = 0; i < 16; i++) {
        next = technique;
        said("FindNextValidTechnique", METHOD(effect, 61, NEXT)(effect, technique, &next));
        handle("next", next);
        if (next == NULL) {
            break;
        }
        technique = next;
    }
}

static int opened(const char *name, const DWORD *data, DWORD bytes) {
    void *errors = NULL;
    put(name);
    put("\r\n");
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, data, bytes, NULL, NULL, 0, NULL, &effect, &errors));
    return effect != NULL;
}

static void validation(void) {
    static const char *const NAMES[] = {"empty", "good", "badop", "premod", "badfill", "ps3", "later", "nopass", "last"};
    D3DXHANDLE next;
    UINT passes = 0;
    DWORD i;
    if (!opened("valid", VALID_EFFECT, sizeof VALID_EFFECT)) {
        return;
    }
    for (i = 0; i < 9; i++) {
        handle(NAMES[i], technique_at(i));
    }
    current();
    for (i = 0; i < 9; i++) {
        validate(NAMES[i], technique_at(i));
    }
    current();
    chain();
    current();
    failing("ValidateDevice", 70, 4, 0, 0x88760819u);
    validate("good", technique_named("good"));
    validate("empty", technique_named("empty"));
    validate("nopass", technique_named("nopass"));
    validate("later", technique_named("later"));
    chain();
    failing("ZEnable true", 57, 1, 1, 0x8876086cu);
    validate("good", technique_named("good"));
    validate("last", technique_named("last"));
    chain();
    failing("ColorOp 100", 67, 2, 100, 0x8876086cu);
    validate("badop", technique_named("badop"));
    validate("later", technique_named("later"));
    chain();
    failing("ColorOp 100 E_FAIL", 67, 2, 100, 0x80004005u);
    validate("badop", technique_named("badop"));
    failing("ColorOp 100 positive", 67, 2, 100, 1);
    validate("badop", technique_named("badop"));
    failing("ValidateDevice E_FAIL", 70, 4, 0, 0x80004005u);
    validate("good", technique_named("good"));
    failing("ValidateDevice positive", 70, 4, 0, 1);
    validate("good", technique_named("good"));
    /* 一つのパスで二つ失敗する時の値と、その後のパス。 */
    failing("ZEnable then stage", 57, 4, 0, 0x8876086cu);
    second_slot = 67;
    second_result = 0x80004005u;
    validate("good", technique_named("good"));
    failing("stage then ValidateDevice", 67, 4, 0, 0x80004005u);
    second_slot = 70;
    second_result = 0x88760819u;
    validate("later", technique_named("later"));
    second_slot = 0;
    failing("nothing", 0, 4, 0, 0);
    validate("by name", "good");
    validate("unknown name", "nosuch");
    validate("null", NULL);
    next = technique_at(1);
    said("FindNext after last", METHOD(effect, 61, NEXT)(effect, technique_at(8), &next));
    handle("next", next);
    next = technique_at(1);
    said("FindNext by name", METHOD(effect, 61, NEXT)(effect, "empty", &next));
    handle("next", next);
    next = technique_at(1);
    said("FindNext unknown", METHOD(effect, 61, NEXT)(effect, "nosuch", &next));
    handle("next", next);
    /* 今のテクニックでないものを NULL で確かめる時、どれを通すか。 */
    said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, technique_named("badop")));
    failing("ColorOp 100 for null", 67, 2, 100, 0x8876086cu);
    validate("null is badop", NULL);
    said("FindNextValidTechnique", METHOD(effect, 61, NEXT)(effect, NULL, &next));
    handle("next", next);
    current();
    failing("nothing", 0, 4, 0, 0);
    /* パスの途中で確かめる。 */
    said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, technique_named("good")));
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 0));
    validate("inside begin", technique_named("last"));
    said("FindNextValidTechnique", METHOD(effect, 61, NEXT)(effect, NULL, &next));
    handle("next", next);
    said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
    validate("inside pass", technique_named("last"));
    current();
    said("CommitChanges", METHOD(effect, 65, EFFECT_PLAIN)(effect));
    said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    said("Begin DONOTSAVESTATE", METHOD(effect, 63, BEGIN)(effect, &passes, 1));
    validate("inside unsaved begin", technique_named("last"));
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

static void used(const char *what, D3DXHANDLE parameter_of, D3DXHANDLE technique) {
    put(what);
    line("", (DWORD)METHOD(effect, 62, USED)(effect, parameter_of, technique));
}

static void usage(void) {
    static const char *const PARAMETERS[] = {"tex", "tex2", "world", "color", "unused", "mode", "arr", "st", "st.a", "st.b",
                                             "flag", "power", "samp", "arr[0]", "arr[2]"};
    static const char *const TECHNIQUES[] = {"used", "states", "nothing"};
    DWORD i, j;
    D3DXHANDLE technique;
    UINT passes = 0;
    if (!opened("usage", USAGE_EFFECT, sizeof USAGE_EFFECT)) {
        return;
    }
    for (i = 0; i < sizeof PARAMETERS / sizeof *PARAMETERS; i++) {
        D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, PARAMETERS[i]);
        for (j = 0; j < 3; j++) {
            put(TECHNIQUES[j]);
            put(" ");
            used(PARAMETERS[i], at, technique_named(TECHNIQUES[j]));
        }
    }
    used("by name", "world", "used");
    used("unknown parameter", "nosuch", technique_named("used"));
    used("unknown technique", "world", "nosuch");
    used("null parameter", NULL, technique_named("used"));
    used("null technique", "world", NULL);
    used("technique as parameter", technique_named("used"), technique_named("used"));
    for (j = 0; j < 3; j++) {
        said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, technique_named(TECHNIQUES[j])));
        used("null technique world", "world", NULL);
        used("null technique power", "power", NULL);
        used("null technique unused", "unused", NULL);
    }
    /* ValidateTechnique の前に、状態を保存する Begin がパスで呼ぶものを見る。 */
    for (j = 0; j < 2; j++) {
        technique = technique_named(TECHNIQUES[j]);
        said("SetTechnique", METHOD(effect, 58, CHOOSE)(effect, technique));
        said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, 0));
        said("BeginPass", METHOD(effect, 64, PASS)(effect, 0));
        said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
        said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    }
    for (j = 0; j < 3; j++) {
        validate(TECHNIQUES[j], technique_named(TECHNIQUES[j]));
    }
    for (j = 0; j < 2; j++) {
        validate(TECHNIQUES[j], technique_named(TECHNIQUES[j]));
    }
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

/* プレシェーダー、サンプラーの状態、式の参照を持つ効果 (d3dxfxpass.h の記録) の引数の使われ方。 */
static void referenced(const char *name, const DWORD *data, DWORD bytes) {
    DWORD i, j;
    if (!opened(name, data, bytes)) {
        return;
    }
    for (i = 0; i < 40; i++) {
        D3DXHANDLE at = METHOD(effect, 8, ELEMENT_OF)(effect, NULL, i);
        if (at == NULL) {
            break;
        }
        for (j = 0; j < 4; j++) {
            D3DXHANDLE technique = technique_at(j);
            if (technique == NULL) {
                break;
            }
            line("used", (DWORD)METHOD(effect, 62, USED)(effect, at, technique));
        }
    }
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

/* 頂点シェーダーの入力の宣言と、テクスチャを書くパスで、ValidateTechnique が装置に呼ぶもの。 */
static void declarations(const char *name, const DWORD *data, DWORD bytes) {
    DWORD i;
    if (!opened(name, data, bytes)) {
        return;
    }
    for (i = 0; i < 2; i++) {
        const char *const names[] = {"t0", "t1"};
        D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, names[i]);
        if (at != NULL) {
            said("SetTexture", METHOD(effect, 52, OBJECT_AT)(effect, at, &textures[i]));
        }
    }
    for (i = 0; i < 4; i++) {
        D3DXHANDLE technique = technique_at(i);
        if (technique == NULL) {
            break;
        }
        validate(name, technique);
    }
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

static void inputs(void) {
    declarations("all", ALL_EFFECT, sizeof ALL_EFFECT);
    declarations("mixed", MIXED_EFFECT, sizeof MIXED_EFFECT);
    declarations("positiont", POSITIONT_EFFECT, sizeof POSITIONT_EFFECT);
    declarations("two", TWO_EFFECT, sizeof TWO_EFFECT);
    declarations("textures", TEXTURES_EFFECT, sizeof TEXTURES_EFFECT);
    declarations("pass states", PASS_STATES, sizeof PASS_STATES);
    declarations("pass fixed", PASS_FIXED, sizeof PASS_FIXED);
    declarations("pass shaders", PASS_SHADERS, sizeof PASS_SHADERS);
}

/* プレシェーダーの出力と定数を渡す並びを、確かめない BeginPass でも見る。 */
static void passes_of(DWORD flags) {
    UINT passes = 0, i;
    if (!opened("shaders passes", PASS_SHADERS, sizeof PASS_SHADERS)) {
        return;
    }
    said("Begin", METHOD(effect, 63, BEGIN)(effect, &passes, flags));
    for (i = 0; i < passes; i++) {
        said("BeginPass", METHOD(effect, 64, PASS)(effect, i));
        said("EndPass", METHOD(effect, 66, EFFECT_PLAIN)(effect));
    }
    said("End", METHOD(effect, 67, EFFECT_PLAIN)(effect));
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

/* プレシェーダーの出力と定数の置き場の並び方ごと (d3dxfxconstdata.h)。 */
static void arrangements(void) {
    declarations("registers", REGISTERS, sizeof REGISTERS);
    declarations("dense", DENSE, sizeof DENSE);
    declarations("below", BELOW, sizeof BELOW);
    declarations("middle", MIDDLE, sizeof MIDDLE);
    declarations("pair", PAIR, sizeof PAIR);
    declarations("split", SPLIT, sizeof SPLIT);
    declarations("above", ABOVE, sizeof ABOVE);
    declarations("kinds", KINDS, sizeof KINDS);
    declarations("arrays", ARRAYS, sizeof ARRAYS);
    declarations("source", SOURCE, sizeof SOURCE);
}

static void shared_effects(void) {
    referenced("states", PASS_STATES, sizeof PASS_STATES);
    referenced("fixed", PASS_FIXED, sizeof PASS_FIXED);
    referenced("shaders", PASS_SHADERS, sizeof PASS_SHADERS);
}

void entry(void) {
    (void)plain_font;
    (void)queried;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    put("d3dxfxvalid: start\r\n");
    usage();
    validation();
    shared_effects();
    inputs();
    passes_of(0);
    passes_of(1);
    arrangements();
    put("d3dxfxvalid: end\r\n");
    ExitProcess(42);
}
