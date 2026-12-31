/*
 * Begin のフラグごとに、End が装置のどの値を戻すかと、参照の数。フラグを変えて二度目の Begin をするときも見る。
 * 効果の中身は実機で作ったもの (sake に D3DXCreateEffectCompiler は無い)。
 */
#include "d3dxfxsave.h"
#include "d3dxfxflagsdata.h"

/* フラグ `flags` の Begin と End の間に全ての値を書き換え、次に全てのパスを通す。 */
static void restored(DWORD bytes, DWORD flags) {
    void *effect = NULL, *errors = NULL;
    UINT count = 0;
    line("flags", flags);
    give_all(0);
    outside(0);
    line("create", D3DXCreateEffect(dev, effect_data, bytes, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect == NULL) {
        return;
    }
    SLOT(OBJECT, effect, 52)(effect, "tex", textures[0]);
    SLOT(OBJECT, effect, 52)(effect, "tex2", textures[1]);
    refs("made");
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, flags));
    refs("begun");
    give_all(1);
    outside(1);
    line("End", SLOT(PLAIN, effect, 67)(effect));
    same_as("untouched", values[0], values[1]);
    outside_after("untouched.outside");
    give_all(0);
    outside(0);
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, flags));
    passes(effect, count);
    line("End", SLOT(PLAIN, effect, 67)(effect));
    same_as("passed", values[0], values[1]);
    outside_after("passed.outside");
    refs("ended");
    line("Release", SLOT(CALL0, effect, D3D9_RELEASE)(effect));
    refs("released");
}

/* 一度目の Begin が状態を保存しないときと、二度目で変えるとき。 */
static void changed_flags(DWORD bytes, DWORD first, DWORD second) {
    void *effect = NULL, *errors = NULL;
    UINT count = 0;
    line("first", first);
    line("second", second);
    give_all(0);
    outside(0);
    D3DXCreateEffect(dev, effect_data, bytes, NULL, NULL, 0, NULL, &effect, &errors);
    if (effect == NULL) {
        return;
    }
    SLOT(OBJECT, effect, 52)(effect, "tex", textures[0]);
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, first));
    line("End", SLOT(PLAIN, effect, 67)(effect));
    refs("first.refs");
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, second));
    give_all(1);
    outside(1);
    line("End", SLOT(PLAIN, effect, 67)(effect));
    same_as("second", values[0], values[1]);
    outside_after("second.outside");
    refs("second.refs");
    line("Release", SLOT(CALL0, effect, D3D9_RELEASE)(effect));
}

static void one(const char *name, const DWORD *words, DWORD bytes) {
    static const DWORD flags[] = {0, 1, 2, 4, 6};
    DWORD i;
    put(name);
    put("\r\n");
    effect_data = words;
    for (i = 0; i < 5; i++) {
        restored(bytes, flags[i]);
    }
    changed_flags(bytes, 1, 0);
    changed_flags(bytes, 6, 0);
    changed_flags(bytes, 0, 6);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxfxflags: start\r\n");
    set_up();
    one("none", NONE, sizeof NONE);
    one("fixed", FIXED, sizeof FIXED);
    one("shaders", SHADERS, sizeof SHADERS);
    one("pixel", PIXEL_ONLY, sizeof PIXEL_ONLY);
    put("d3dxfxflags: end\r\n");
    ExitProcess(42);
}
