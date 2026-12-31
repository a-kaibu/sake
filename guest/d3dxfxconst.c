/*
 * 状態を保存しない Begin の後、コンパイル済みシェーダーを持つパスの BeginPass と CommitChanges が、定数のレジスタに何を書くか。
 */
#define D3DXFXAPPLY
#include "d3dxfxpass.h"

#include "d3dxfxapply.h"
#include "d3dxfxconstdata.h"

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

#include "d3dxfxkinds.h"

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
    (void)plain_font;
    (void)parameter;
    (void)queried;
    (void)scenes;
    (void)set_whole;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    if (created("registers", REGISTERS, sizeof REGISTERS)) {
        every_pass();
        release();
    }
    if (created("dense", DENSE, sizeof DENSE)) {
        every_pass();
        dense_changes();
        release();
    }
    placed(BELOW, sizeof BELOW, "below");
    placed(MIDDLE, sizeof MIDDLE, "middle");
    placed(PAIR, sizeof PAIR, "pair");
    placed(SPLIT, sizeof SPLIT, "split");
    placed(ABOVE, sizeof ABOVE, "above");
    kinds();
    arrays();
    if (created("shaders", SOURCE, sizeof SOURCE)) {
        every_pass();
        every_pass();
        changes();
        release();
    }
    put("d3dxfxconst: end\r\n");
    ExitProcess(42);
}
