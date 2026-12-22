/*
 * システムの書体の集まりを返す四つの方法 (IDWriteFactory・3・6・7 の GetSystemFontCollection)。
 *
 * - 引数の組ごとの、答え・最後のエラー・家族の数・家族の方式 (GetFontFamilyModel)・工場の参照の数。
 * - WWS の方式の集まりが、初めの方法の集まりと同じ名前と書体の数の並びか。
 * - pair: 二つの集まりを続けて取ったときのポインタと、参照の数。更新を確かめる呼び出しの前と後。
 * - cross: 十通りの取り方の集まりを同時に持ったときの、同じポインタの組。更新を確かめる前と後、新しい工場でも。
 * - face・format: 二つの方式の同じ書体の実体と、形式の持つ集まり (IDWriteTextFormat::GetFontCollection)。
 * - 方式の範囲の外と、出力先が NULL の呼び出し。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwpath.h"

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
        add_field(" families=", machine_families(got));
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
typedef HRESULT(WINAPI *FORMATFN)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **format);

/* 集まり `from` の、初めの機械のフォントの家族の名前。 */
static void add_first(void *from) {
    void *family, *strings;
    DWORD i = 0;
    SLOT(from, 4, ATFN)(from, 0, &family);
    while (own_font(family)) {
        release(family);
        SLOT(from, 4, ATFN)(from, ++i, &family);
    }
    SLOT(family, 6, OUTFN)(family, &strings);
    SLOT(strings, 8, TEXTFN)(strings, 0, text, COUNT(text));
    add(" \"");
    add_wide(text);
    add("\"");
    release(strings);
    release(family);
}
/* 十通りの取り方の `number` 番目。 */
static void *taken(void *from, DWORD number) {
    void *got = NULL;
    switch (number) {
    case 0: SLOT(from, 3, COLLECTIONFN)(from, &got, 0); break;
    case 1: SLOT(from, 38, THIRDFN)(from, 0, &got, 0); break;
    case 2: SLOT(from, 38, THIRDFN)(from, 1, &got, 0); break;
    case 3: SLOT(from, 51, MODELFN)(from, 0, 0, &got); break;
    case 4: SLOT(from, 51, MODELFN)(from, 0, 1, &got); break;
    case 5: SLOT(from, 51, MODELFN)(from, 0, 2, &got); break;
    case 6: SLOT(from, 51, MODELFN)(from, 1, 0, &got); break;
    case 7: SLOT(from, 51, MODELFN)(from, 1, 1, &got); break;
    case 8: SLOT(from, 56, MODELFN)(from, 0, 1, &got); break;
    default: SLOT(from, 56, MODELFN)(from, 1, 0, &got); break;
    }
    return got;
}
/* 十通りの集まりを同時に持ち、同じポインタの初めの番号と、初めの家族の名前を書く。 */
static void cross(const char *name, void *from) {
    void *held[10];
    DWORD i, k;
    add("cross ");
    add(name);
    for (i = 0; i < COUNT(held); i++) {
        held[i] = taken(from, i);
        for (k = 0; held[k] != held[i]; k++) {
        }
        add_field(" ", k);
    }
    add_ref(from);
    add_field(" factory=", release(from));
    flush();
    for (i = 0; i < 4; i++) {
        add(" ");
        add_first(held[i]);
    }
    flush();
    for (i = 0; i < COUNT(held); i++) {
        release(held[i]);
    }
}
/* 新しい工場で、更新を確かめる三つの呼び出しのどれかを先に行った後の集まり。 */
static void renewed(DWORD how) {
    void *own = NULL;
    void *got = NULL;
    DWriteCreateFactory(1, &IID_FACTORY, &own);
    cross("new factory", own);
    if (how == 0) {
        SLOT(own, 3, COLLECTIONFN)(own, &got, 1);
    } else {
        SLOT(own, 38, THIRDFN)(own, how == 2, &got, 1);
    }
    add_field("checked ", how);
    add_first(got);
    flush();
    release(got);
    cross("checked", own);
    line("factory release", release(own));
}
/* 二つの方式の同じ書体の実体と、もう一つの方式の集まりへの戻り。 */
static void faces(void) {
    void *wws = taken(factory, 0), *typographic = taken(factory, 3);
    void *family, *left, *right, *left_face, *right_face, *back = (void *)MARK, *owner;
    SLOT(wws, 4, ATFN)(wws, 0, &family);
    SLOT(family, 5, ATFN)(family, 0, &left);
    release(family);
    SLOT(typographic, 4, ATFN)(typographic, 0, &family);
    SLOT(family, 5, ATFN)(family, 0, &right);
    release(family);
    SLOT(left, 13, OUTFN)(left, &left_face);
    SLOT(right, 13, OUTFN)(right, &right_face);
    line("face same", left_face == right_face);
    line(" back", (DWORD)SLOT(typographic, 6, FROMFACE)(typographic, left_face, &back));
    if (back != NULL && back != (void *)MARK) {
        SLOT(back, 3, OUTFN)(back, &family);
        SLOT(family, 3, OUTFN)(family, &owner);
        line(" back collection", owner == typographic);
        release(owner);
        release(family);
        release(back);
    }
    release(left_face);
    release(right_face);
    release(left);
    release(right);
    release(wws);
    release(typographic);
}
static void *format;
static void null_format(void) { result("null format collection", SLOT(format, 19, OUTFN)(format, NULL)); }
static void formats(void) {
    static const WCHAR NAME[] = {'A', 'r', 'i', 'a', 'l', 0};
    static const WCHAR LOCALE[] = {'e', 'n', '-', 'u', 's', 0};
    void *own = NULL, *first, *typographic, *got = NULL, *later;
    DWriteCreateFactory(1, &IID_FACTORY, &own);
    line("format", (DWORD)SLOT(own, 15, FORMATFN)(own, NAME, NULL, 400, 0, 5, 0x41400000u, LOCALE, &format));
    first = taken(own, 0);
    line(" collection refs", add_ref(first));
    release(first);
    line(" get", (DWORD)SLOT(format, 19, OUTFN)(format, &got));
    line(" same", got == first);
    line(" collection refs", add_ref(first));
    release(first);
    release(got);
    SLOT(own, 3, COLLECTIONFN)(own, &later, 1);
    line(" later same", later == first);
    SLOT(format, 19, OUTFN)(format, &got);
    line(" kept", got == first);
    release(got);
    guarded("null format collection", null_format);
    line(" format release", release(format));
    line(" first release", release(first));
    typographic = taken(own, 3);
    line("format typographic", (DWORD)SLOT(own, 15, FORMATFN)(own, NAME, typographic, 400, 0, 5, 0x41400000u, LOCALE, &format));
    add_ref(own);
    line(" factory", release(own));
    line(" collection refs", add_ref(typographic));
    release(typographic);
    SLOT(format, 19, OUTFN)(format, &got);
    line(" same", got == typographic);
    release(got);
    line(" typographic release", release(typographic));
    line(" format release", release(format));
    line(" later release", release(later));
    line(" factory release", release(own));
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
    faces();
    formats();
    for (i = 0; i < 3; i++) {
        renewed(i);
    }
    cross("before", factory);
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
