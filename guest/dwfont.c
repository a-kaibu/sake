/*
 * DirectWrite の書体の集まり・家族・書体・地域ごとの文字列の約束。MS Gothic (msgothic.ttc) の三つの家族と Arial で確かめる。
 *
 * - 集まり: 家族の数を超える番号、名前の探し方 (大文字と小文字、日本語の名前、無い名前、空)、書体から家族への戻り。
 * - 家族: 書体の番号、太さ・幅・傾きの組ごとの最も近い書体 (GetFirstMatchingFont) と並び (GetMatchingFonts)。
 * - 書体: 持つ文字、情報の文字列、作った face が同じポインタか、参照の数。
 * - 文字列: 数、番号と大きさの誤り、地域の探し方。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR GOTHIC_LOWER[] = {'m', 's', ' ', 'g', 'O', 'T', 'H', 'I', 'C', 0};
static const WCHAR GOTHIC_JAPANESE[] = {0xFF2D, 0xFF33, 0x0020, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0};
static const WCHAR GOTHIC_JAPANESE_LOWER[] = {0xFF4D, 0xFF53, 0x0020, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0};
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR UIGOTHIC[] = {'M', 'S', ' ', 'U', 'I', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR ARIAL[] = {'A', 'r', 'i', 'a', 'l', 0};
static const WCHAR ARIAL_SPACE[] = {'A', 'r', 'i', 'a', 'l', ' ', 0};
static const WCHAR ARIAL_BLACK[] = {'A', 'r', 'i', 'a', 'l', ' ', 'B', 'l', 'a', 'c', 'k', 0};
static const WCHAR NONE[] = {'n', 'o', 'n', 'e', 0};
static const WCHAR EMPTY[] = {0};

static void given(const char *name, HRESULT hr, const void *got) {
    DWORD error = GetLastError();
    add(name);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" out=", kind_of(got));
    add_field(" error=", error);
    flush();
    SetLastError(MARK);
}

static DWORD find(const char *name, const WCHAR *family) {
    DWORD index = MARK;
    BOOL exists = 9;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(collection, 5, FINDFN)(collection, family, &index, &exists);
    add("find.");
    add(name);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add(" index=");
    add_hex(index, 8);
    add_field(" exists=", (DWORD)exists);
    add_field(" error=", GetLastError());
    flush();
    return index;
}

static void add_font(void *font) {
    add_field(" w=", SLOT(font, 4, GETFN)(font));
    add_field(" st=", SLOT(font, 5, GETFN)(font));
    add_field(" sy=", SLOT(font, 6, GETFN)(font));
    add_field(" sim=", SLOT(font, 10, GETFN)(font));
}

static void match(const char *name, void *family, DWORD weight, DWORD stretch, DWORD style) {
    void *got = (void *)MARK;
    void *list = (void *)MARK;
    HRESULT hr;
    hr = SLOT(family, 7, MATCHFN)(family, weight, stretch, style, &got);
    add("match.");
    add(name);
    add_field(" ", weight);
    add_field(",", stretch);
    add_field(",", style);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    if (hr == 0) {
        add_font(got);
        release(got);
    } else {
        add_field(" out=", kind_of(got));
    }
    hr = SLOT(family, 8, MATCHFN)(family, weight, stretch, style, &list);
    add(" list=");
    add_hex((DWORD)hr, 8);
    if (hr == 0) {
        DWORD count = SLOT(list, 4, GETFN)(list);
        DWORD i;
        for (i = 0; i < count; i++) {
            SLOT(list, 5, ATFN)(list, i, &got);
            add(" |");
            add_font(got);
            release(got);
        }
        release(list);
    } else {
        add_field(" out=", kind_of(list));
    }
    flush();
}

static void matches(const char *name, void *family) {
    static const DWORD WEIGHTS[] = {0, 1, 100, 300, 349, 350, 400, 450, 500, 549, 550, 551, 600, 700, 800, 900, 950, 999, 1000, 0xffffffffu};
    DWORD i, k;
    for (i = 0; i < COUNT(WEIGHTS); i++) {
        match(name, family, WEIGHTS[i], 5, 0);
    }
    for (i = 0; i <= 10; i++) {
        match(name, family, 400, i, 0);
    }
    for (k = 1; k <= 3; k++) {
        match(name, family, 400, 5, k);
        match(name, family, 700, 5, k);
    }
}

static void strings_of(void *strings) {
    static const WCHAR LOCALES[][8] = {{'e', 'n', '-', 'u', 's', 0}, {'E', 'N', '-', 'U', 'S', 0}, {'j', 'a', '-', 'j', 'p', 0}, {'j', 'a', 0}, {'f', 'r', '-', 'f', 'r', 0}, {0}};
    static const DWORD SIZES[] = {0, 1, 5, 6, 9, 10, 11, 100};
    DWORD count = SLOT(strings, 3, GETFN)(strings);
    DWORD i, length;
    HRESULT hr;
    add_field("strings count=", count);
    flush();
    for (i = 0; i < COUNT(LOCALES); i++) {
        DWORD index = MARK;
        BOOL exists = 9;
        hr = SLOT(strings, 4, FINDFN)(strings, LOCALES[i], &index, &exists);
        add("locale ");
        add_wide(LOCALES[i]);
        add(" hr=");
        add_hex((DWORD)hr, 8);
        add(" index=");
        add_hex(index, 8);
        add_field(" exists=", (DWORD)exists);
        flush();
    }
    for (i = 0; i <= count; i++) {
        DWORD slot, k;
        for (slot = 5; slot <= 7; slot += 2) {
            length = MARK;
            SetLastError(MARK);
            hr = SLOT(strings, slot, LENGTHFN)(strings, i, &length);
            add_field("length.", slot);
            add_field(".", i);
            add(" hr=");
            add_hex((DWORD)hr, 8);
            add(" length=");
            add_hex(length, 8);
            add_field(" error=", GetLastError());
            flush();
            for (k = 0; k < COUNT(SIZES); k++) {
                text[0] = 'z';
                text[1] = 'z';
                text[2] = 0;
                SetLastError(MARK);
                hr = SLOT(strings, slot + 1, TEXTFN)(strings, i, text, SIZES[k]);
                add_field("text.", slot + 1);
                add_field(".", i);
                add_field(" size=", SIZES[k]);
                add(" hr=");
                add_hex((DWORD)hr, 8);
                add_field(" error=", GetLastError());
                add(" text=\"");
                add_wide(text);
                add("\"");
                flush();
            }
        }
    }
}

static void information(const char *name, void *font) {
    DWORD id;
    for (id = 0; id <= 26; id++) {
        void *strings = (void *)MARK;
        BOOL exists = 9;
        HRESULT hr;
        SetLastError(MARK);
        hr = SLOT(font, 9, STRINGSFN)(font, id, &strings, &exists);
        add("info.");
        add(name);
        add_field(".", id);
        add(" hr=");
        add_hex((DWORD)hr, 8);
        add_field(" exists=", (DWORD)exists);
        add_field(" out=", kind_of(strings));
        add_field(" error=", GetLastError());
        if (hr == 0 && strings != NULL) {
            DWORD count = SLOT(strings, 3, GETFN)(strings);
            DWORD i;
            for (i = 0; i < count; i++) {
                DWORD k, length = 0;
                text[0] = 0;
                SLOT(strings, 6, TEXTFN)(strings, i, text, COUNT(text));
                add(" ");
                add_wide(text);
                text[0] = 0;
                SLOT(strings, 8, TEXTFN)(strings, i, text, COUNT(text));
                SLOT(strings, 7, LENGTHFN)(strings, i, &length);
                add_field(" length=", length);
                for (k = 0; k < 60 && text[k] != 0; k++) {
                }
                text[k] = 0;
                add(" \"");
                add_wide(text);
                add("\"");
            }
            release(strings);
        }
        flush();
    }
}

static void characters(const char *name, void *font) {
    static const DWORD POINTS[] = {0, 0x20, 0x41, 0x7F, 0xA0, 0xA5, 0x3042, 0x4E00, 0x9FA5, 0xD800, 0xFF71, 0xFFFF, 0x10000, 0x1F600, 0x2000B, 0x10FFFF, 0x110000, 0xffffffffu};
    DWORD i;
    for (i = 0; i < COUNT(POINTS); i++) {
        BOOL exists = 9;
        HRESULT hr;
        SetLastError(MARK);
        hr = SLOT(font, 12, HASFN)(font, POINTS[i], &exists);
        add("has.");
        add(name);
        add(".");
        add_hex(POINTS[i], 8);
        add(" hr=");
        add_hex((DWORD)hr, 8);
        add_field(" exists=", (DWORD)exists);
        add_field(" error=", GetLastError());
        flush();
    }
}

static void *family_named(const WCHAR *name) {
    DWORD index = 0;
    BOOL exists = 0;
    void *family = NULL;
    SLOT(collection, 5, FINDFN)(collection, name, &index, &exists);
    if (exists) {
        SLOT(collection, 4, ATFN)(collection, index, &family);
    }
    return family;
}

static void look(const char *name, const WCHAR *wanted) {
    void *family = family_named(wanted);
    void *again = NULL;
    void *font = NULL;
    void *second = NULL;
    void *back = NULL;
    void *strings = NULL;
    void *face = NULL;
    void *face2 = NULL;
    HRESULT hr;
    if (family == NULL) {
        add("look.");
        add(name);
        add(" none");
        flush();
        return;
    }
    SetLastError(MARK);
    line(name, SLOT(family, 4, GETFN)(family));
    again = family_named(wanted);
    line(" family same", again == family);
    release(again);
    hr = SLOT(family, 3, OUTFN)(family, &back);
    given(" family collection", hr, back);
    line("  same", back == collection);
    line("  release", release(back));
    back = (void *)MARK;
    hr = SLOT(family, 5, ATFN)(family, 1000, &back);
    given(" font out of range", hr, back);
    hr = SLOT(family, 5, ATFN)(family, 0, &font);
    given(" font", hr, font);
    SLOT(family, 5, ATFN)(family, 0, &second);
    line("  same", second == font);
    line("  release second", release(second));
    hr = SLOT(font, 3, OUTFN)(font, &back);
    given("  family", hr, back);
    line("   same", back == family);
    line("   release", release(back));
    hr = SLOT(font, 13, OUTFN)(font, &face);
    given("  face", hr, face);
    SLOT(font, 13, OUTFN)(font, &face2);
    line("   same", face2 == face);
    line("   release second", release(face2));
    back = (void *)MARK;
    hr = SLOT(collection, 6, FROMFACE)(collection, face, &back);
    given("  from face", hr, back);
    if (hr == 0) {
        line("   same", back == font);
        line("   release", release(back));
    }
    line("   release", release(face));
    characters(name, font);
    information(name, font);
    line("  release", release(font));
    matches(name, family);
    SLOT(family, 6, OUTFN)(family, &strings);
    strings_of(strings);
    line(" strings release", release(strings));
    line(" family release", release(family));
}

void entry(void) {
    void *got = NULL;
    void *other = NULL;
    DWORD families;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfont");
    line("factory add", add_ref(factory));
    line("factory release", release(factory));
    line("collection add", add_ref(collection));
    line("collection release", release(collection));
    hr = SLOT(factory, 3, COLLECTIONFN)(factory, &got, 1);
    given("again", hr, got);
    line(" same", got == collection);
    line(" release", release(got));
    DWriteCreateFactory(0, &IID_FACTORY, &other);
    SLOT(other, 3, COLLECTIONFN)(other, &got, 0);
    line("shared same", got == collection);
    line(" release", release(got));
    line(" factory release", release(other));
    families = SLOT(collection, 3, GETFN)(collection);
    got = (void *)MARK;
    hr = SLOT(collection, 4, ATFN)(collection, families, &got);
    given("family out of range", hr, got);
    find("gothic", GOTHIC);
    find("gothic lower", GOTHIC_LOWER);
    find("gothic japanese", GOTHIC_JAPANESE);
    find("gothic japanese lower", GOTHIC_JAPANESE_LOWER);
    find("pgothic", PGOTHIC);
    find("uigothic", UIGOTHIC);
    find("arial", ARIAL);
    find("arial space", ARIAL_SPACE);
    find("arial black", ARIAL_BLACK);
    find("none", NONE);
    find("empty", EMPTY);
    look("gothic", GOTHIC);
    {
        void *strings = NULL;
        void *family = family_named(ARIAL);
        matches("arial", family);
        SLOT(family, 6, OUTFN)(family, &strings);
        strings_of(strings);
        line(" strings release", release(strings));
        line(" family release", release(family));
    }
    line("collection release", release(collection));
    line("factory release", release(factory));
    put("dwfont: done\r\n");
    ExitProcess(42);
}
