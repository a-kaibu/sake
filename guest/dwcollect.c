/*
 * システムの書体の集まりを返す四つの方法 (IDWriteFactory・3・6・7 の GetSystemFontCollection)。
 *
 * - 引数の組ごとの、答え・最後のエラー・家族の数・家族の方式 (GetFontFamilyModel)・工場の参照の数。
 * - WWS の方式の集まりが、初めの方法の集まりと同じ名前と書体の数の並びか。
 * - pair: 二つの集まりを続けて取ったときのポインタと、参照の数。更新を確かめる呼び出しの前と後。
 * - 方式の範囲の外と、出力先が NULL の呼び出し。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *THIRDFN)(void *self, BOOL downloadable, void **collection, BOOL check);
typedef HRESULT(WINAPI *MODELFN)(void *self, BOOL downloadable, DWORD model, void **collection);

static WCHAR other[2048];

static BOOL alike(void *a, void *b) {
    DWORD count = SLOT(a, 3, GETFN)(a), i;
    if (count != SLOT(b, 3, GETFN)(b)) {
        return 0;
    }
    for (i = 0; i < count; i++) {
        void *left, *right, *strings;
        DWORD k, fonts;
        SLOT(a, 4, ATFN)(a, i, &left);
        SLOT(b, 4, ATFN)(b, i, &right);
        fonts = SLOT(left, 4, GETFN)(left) - SLOT(right, 4, GETFN)(right);
        SLOT(left, 6, OUTFN)(left, &strings);
        SLOT(strings, 8, TEXTFN)(strings, 0, text, COUNT(text));
        release(strings);
        SLOT(right, 6, OUTFN)(right, &strings);
        SLOT(strings, 8, TEXTFN)(strings, 0, other, COUNT(other));
        release(strings);
        release(left);
        release(right);
        for (k = 0; text[k] == other[k] && text[k] != 0; k++) {
        }
        if (fonts != 0 || text[k] != other[k]) {
            return 0;
        }
    }
    return 1;
}
static void shown(const char *name, DWORD first, DWORD second, HRESULT hr, void *got) {
    DWORD error = GetLastError();
    add(name);
    add_field(" ", first);
    add_field(",", second);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" error=", error);
    add_field(" out=", kind_of(got));
    if (hr == 0) {
        add_field(" families=", SLOT(got, 3, GETFN)(got));
        add_field(" model=", SLOT(got, 11, GETFN)(got));
        add_field(" same=", got == collection);
        add_field(" alike=", (DWORD)alike(got, collection));
        add_ref(factory);
        add_field(" factory=", release(factory));
        release(got);
    }
    flush();
    SetLastError(MARK);
}
/* 生きている二つの集まりを同じ引数で取り、互いに、初めの集まりと同じポインタか。 */
static void pair(const char *name, void *left, void *right) {
    add("pair ");
    add(name);
    add_field(" same=", left == right);
    add_field(" first=", left == collection);
    add_field(",", right == collection);
    add_ref(factory);
    add_field(" factory=", release(factory));
    add_ref(left);
    add_field(" left=", release(left));
    release(left);
    release(right);
    flush();
}
static void pairs(void) {
    void *left, *right;
    DWORD i;
    for (i = 0; i < 2; i++) {
        SLOT(factory, 3, COLLECTIONFN)(factory, &left, (BOOL)i);
        SLOT(factory, 3, COLLECTIONFN)(factory, &right, (BOOL)i);
        pair(i == 0 ? "first" : "first check", left, right);
    }
    for (i = 0; i < 4; i++) {
        static const char *const NAMES[] = {"third 0,0", "third 1,0", "third 0,1", "third 1,1"};
        SLOT(factory, 38, THIRDFN)(factory, (BOOL)(i & 1), &left, (BOOL)(i >> 1));
        SLOT(factory, 38, THIRDFN)(factory, (BOOL)(i & 1), &right, (BOOL)(i >> 1));
        pair(NAMES[i], left, right);
    }
    for (i = 0; i < 4; i++) {
        static const char *const NAMES[] = {"sixth 0,0", "sixth 1,0", "sixth 0,1", "sixth 1,1"};
        SLOT(factory, 51, MODELFN)(factory, (BOOL)(i & 1), i >> 1, &left);
        SLOT(factory, 56, MODELFN)(factory, (BOOL)(i & 1), i >> 1, &right);
        pair(NAMES[i], left, right);
    }
    SLOT(factory, 38, THIRDFN)(factory, 0, &left, 0);
    SLOT(factory, 3, COLLECTIONFN)(factory, &right, 0);
    pair("third first", left, right);
    SLOT(factory, 38, THIRDFN)(factory, 1, &left, 0);
    SLOT(factory, 3, COLLECTIONFN)(factory, &right, 0);
    pair("third downloadable first", left, right);
}
static void third(DWORD downloadable, DWORD check) {
    void *got = (void *)MARK;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(factory, 38, THIRDFN)(factory, (BOOL)downloadable, &got, (BOOL)check);
    shown("third", downloadable, check, hr, got);
}
static void modelled(const char *name, DWORD slot, DWORD downloadable, DWORD model) {
    void *got = (void *)MARK;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(factory, slot, MODELFN)(factory, (BOOL)downloadable, model, &got);
    shown(name, downloadable, model, hr, got);
}
static void null_third(void) { result("null third", SLOT(factory, 38, THIRDFN)(factory, 0, NULL, 0)); }
static void null_sixth(void) { result("null sixth", SLOT(factory, 51, MODELFN)(factory, 0, 1, NULL)); }
static void null_sixth_bad(void) { result("null sixth bad", SLOT(factory, 51, MODELFN)(factory, 0, 9, NULL)); }

void entry(void) {
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwcollect");
    pairs();
    for (k = 0; k < 2; k++) {
        third(0, k);
        third(1, k);
        third(0, k);
    }
    for (i = 0; i < 2; i++) {
        for (k = 0; k < 4; k++) {
            modelled("sixth", 51, i, k);
            modelled("seventh", 56, i, k);
        }
    }
    pairs();
    guarded("null third", null_third);
    guarded("null sixth", null_sixth);
    guarded("null sixth bad", null_sixth_bad);
    put("dwcollect: done\r\n");
    ExitProcess(42);
}
