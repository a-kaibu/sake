/*
 * DirectWrite の描画の設定 (IDWriteRenderingParams から IDWriteRenderingParams3) と数字の置き換え (IDWriteNumberSubstitution) の
 * 縦の測定: 作る四つの方法の受ける値と受けない値、作ったものの値、照会。
 *
 * CreateRenderingParams の値は機械の設定 (ClearType の調整) なので、別に印を付けて最後に書く。
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "dwrite.h"

typedef HRESULT(WINAPI *CUSTOM0)(void *self, DWORD gamma, DWORD contrast, DWORD level, DWORD geometry, DWORD mode, void **got);
typedef HRESULT(WINAPI *CUSTOM1)(void *self, DWORD gamma, DWORD contrast, DWORD gray, DWORD level, DWORD geometry, DWORD mode, void **got);
typedef HRESULT(WINAPI *CUSTOM2)(void *self, DWORD gamma, DWORD contrast, DWORD gray, DWORD level, DWORD geometry, DWORD mode, DWORD fit, void **got);
typedef HRESULT(WINAPI *MONITORFN)(void *self, void *monitor, void **got);
typedef HRESULT(WINAPI *SUBSTITUTE)(void *self, DWORD method, const WCHAR *locale, DWORD ignore, void **got);
IMPORT void *WINAPI MonitorFromWindow(void *window, DWORD flags);

static const Named PARAMS[] = {
    {"unknown", {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
    {"params", {0x2f0da53a, 0x2add, 0x47cd, {0x82, 0xee, 0xd9, 0xec, 0x34, 0x68, 0x8e, 0x75}}},
    {"params1", {0x94413cf4, 0xa6fc, 0x4248, {0x8b, 0x50, 0x66, 0x74, 0x34, 0x8f, 0xca, 0xd3}}},
    {"params2", {0xf9d711c3, 0x9777, 0x40ae, {0x87, 0xe8, 0x3e, 0x5a, 0xf9, 0xbf, 0x09, 0x48}}},
    {"params3", {0xb7924baa, 0x391b, 0x412a, {0x8c, 0x5c, 0xe4, 0x4c, 0xc2, 0xd8, 0x67, 0xdc}}},
    {"substitution", {0x14885cc9, 0xbab0, 0x4f90, {0xb6, 0xed, 0x5c, 0x36, 0x6a, 0x2c, 0xd0, 0x3d}}},
    {"other", {0x12345678, 0x1234, 0x5678, {0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33, 0x44}}},
};
static const DWORD FLOATS[] = {0u, F_NEG_ZERO, F_MIN, 0x00800000u, 0x3f000000u, F_ONE, 0x3f800001u, 0x3fe66666u, 0x4019999au, 0x43800000u, 0x43800001u, F_NEG_ONE, 0x80000001u, F_MAX, F_INF, F_NEG_INF, F_NAN};

static void *factory;

static void values(void *params) {
    line("  gamma", float_bits(SLOT(params, 3, GETFLOATFN)(params)));
    line("  contrast", float_bits(SLOT(params, 4, GETFLOATFN)(params)));
    line("  level", float_bits(SLOT(params, 5, GETFLOATFN)(params)));
    line("  geometry", SLOT(params, 6, GETFN)(params));
    line("  mode", SLOT(params, 7, GETFN)(params));
    line("  gray", float_bits(SLOT(params, 8, GETFLOATFN)(params)));
    line("  fit", SLOT(params, 9, GETFN)(params));
    line("  mode1", SLOT(params, 10, GETFN)(params));
}

static void show(const char *name, DWORD value, HRESULT hr, void *got) {
    DWORD error = GetLastError();
    put(name);
    put(" ");
    put_hex(value);
    SetLastError(error);
    made(" create", hr, got);
    if (hr == 0) {
        values(got);
        release(got);
    }
}

/* 四つの方法の、七つの引数の形: gamma, contrast, gray, level, geometry, mode, fit。 */
static void custom(const char *name, DWORD value, int form, const DWORD *v) {
    void *got = (void *)MARK;
    HRESULT hr;
    SetLastError(MARK);
    if (form == 0) {
        hr = SLOT(factory, 12, CUSTOM0)(factory, v[0], v[1], v[3], v[4], v[5], &got);
    } else if (form == 1) {
        hr = SLOT(factory, 25, CUSTOM1)(factory, v[0], v[1], v[2], v[3], v[4], v[5], &got);
    } else {
        hr = SLOT(factory, form == 2 ? 29 : 32, CUSTOM2)(factory, v[0], v[1], v[2], v[3], v[4], v[5], v[6], &got);
    }
    show(name, value, hr, got);
}

static void customs(int form) {
    static const DWORD BASE[7] = {0x3fe66666u, 0x3f000000u, 0x3e800000u, 0x3f400000u, 1, 5, 2};
    static const char *const NAMES[7] = {"gamma", "contrast", "gray", "level", "geometry", "mode", "fit"};
    DWORD v[7];
    DWORD field;
    DWORD i;
    DWORD k;
    line("form", (DWORD)form);
    for (field = 0; field < 7; field++) {
        DWORD last = field < 4 ? COUNT(FLOATS) : (field == 5 ? 11u : 5u);
        if ((field == 2 && form == 0) || (field == 6 && form < 2)) {
            continue;
        }
        for (i = 0; i < last; i++) {
            for (k = 0; k < 7; k++) {
                v[k] = BASE[k];
            }
            v[field] = field < 4 ? FLOATS[i] : (i + 1 == last ? 0xffffffffu : i);
            custom(NAMES[field], v[field], form, v);
        }
    }
}

static void substitutions(void) {
    static const char *const LOCALES[] = {"", "ja-jp", "JA-jp", "ar-sa", "fa-ir", "hi-in", "th-th", "en-us", "xx-yy", "x", "not a locale", "de-DE-1996"};
    WCHAR locale[40];
    DWORD method;
    DWORD i;
    DWORD k;
    for (method = 0; method <= 6; method++) {
        for (i = 0; i <= COUNT(LOCALES); i++) {
            for (k = 0; k < 2; k++) {
                void *got = (void *)MARK;
                HRESULT hr;
                DWORD n = 0;
                DWORD given = method == 6 ? 0xffffffffu : method;
                if (i < COUNT(LOCALES)) {
                    while (LOCALES[i][n] != 0) {
                        locale[n] = (unsigned char)LOCALES[i][n];
                        n++;
                    }
                }
                locale[n] = 0;
                SetLastError(MARK);
                hr = SLOT(factory, 22, SUBSTITUTE)(factory, given, i == COUNT(LOCALES) ? NULL : locale, k, &got);
                put("substitution ");
                put_hex(given);
                put(" ");
                put(i == COUNT(LOCALES) ? "(null)" : LOCALES[i]);
                put(k == 0 ? " user" : " ignore");
                made("", hr, got);
                if (hr == 0) {
                    if (method == 0 && i == 1 && k == 0) {
                        query_all(got, PARAMS, COUNT(PARAMS));
                    }
                    line("  release", release(got));
                }
            }
        }
    }
}

static void null_out0(void) {
    SetLastError(MARK);
    result("null out", SLOT(factory, 12, CUSTOM0)(factory, F_ONE, F_ONE, F_ONE, 0, 0, NULL));
}
static void null_out0_bad(void) {
    SetLastError(MARK);
    result("null out bad", SLOT(factory, 12, CUSTOM0)(factory, F_NEG_ONE, F_ONE, F_ONE, 0, 0, NULL));
}
static void null_out_default(void) {
    SetLastError(MARK);
    result("null out default", SLOT(factory, 10, OUTFN)(factory, NULL));
}
static void null_out_substitution(void) {
    static const WCHAR EMPTY[1] = {0};
    SetLastError(MARK);
    result("null out substitution", SLOT(factory, 22, SUBSTITUTE)(factory, 0, EMPTY, 0, NULL));
}

void entry(void) {
    void *got = (void *)MARK;
    HRESULT hr;
    int form;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwparams: start\r\n");
    line("factory", (DWORD)DWriteCreateFactory(1, &IID_FACTORY, &factory));
    for (form = 0; form < 4; form++) {
        customs(form);
    }
    SetLastError(MARK);
    hr = SLOT(factory, 12, CUSTOM0)(factory, F_ONE, F_ONE, F_ONE, 0, 0, &got);
    made("custom", hr, got);
    line(" add", add_ref(got));
    line(" release", release(got));
    query_all(got, PARAMS, COUNT(PARAMS));
    line(" release", release(got));
    substitutions();
    guarded("null out", null_out0);
    guarded("null out bad", null_out0_bad);
    guarded("null out default", null_out_default);
    guarded("null out substitution", null_out_substitution);

    /* 機械の設定。 */
    got = (void *)MARK;
    SetLastError(MARK);
    hr = SLOT(factory, 10, OUTFN)(factory, &got);
    show("default", 0, hr, got);
    got = (void *)MARK;
    SetLastError(MARK);
    hr = SLOT(factory, 11, MONITORFN)(factory, MonitorFromWindow(NULL, 1), &got);
    show("monitor primary", 0, hr, got);
    got = (void *)MARK;
    SetLastError(MARK);
    hr = SLOT(factory, 11, MONITORFN)(factory, NULL, &got);
    show("monitor null", 0, hr, got);
    got = (void *)MARK;
    SetLastError(MARK);
    hr = SLOT(factory, 11, MONITORFN)(factory, (void *)0x12345678u, &got);
    show("monitor other", 0, hr, got);
    line("factory release", release(factory));
    put("dwparams: done\r\n");
    ExitProcess(42);
}
