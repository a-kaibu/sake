/*
 * ID3DXEffect の状態を保存しない Begin (D3DXFX_DONOTSAVESTATE) の後の、BeginPass と CommitChanges が装置に何を呼ぶか。
 */
#define D3DXFXAPPLY
#include "d3dxfxpass.h"

#include "d3dxfxapply.h"
#include "d3dxfxapplydata.h"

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
