/*
 * 新しいインターフェイスの版 (dwrite_1.h から dwrite_3.h) の、書体と書体の実体の呼び出し。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *QUERYFN)(void *self, const GUID *iid, void **got);
typedef DWORD(WINAPI *NUMBERFN)(void *self);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *GOTFN)(void *self, void **got);
typedef BOOL(WINAPI *HASONE)(void *self, DWORD character);
typedef void(WINAPI *DUMPFN)(void *self, void *out);

static void say(const char *what, DWORD value) {
    add(what);
    add_field("=", value);
    flush();
}

static DWORD refs(void *object) {
    SLOT(object, 1, REFFN)(object);
    return SLOT(object, 2, REFFN)(object);
}

static void dumped(const char *what, void *object, DWORD slot, DWORD size) {
    static unsigned char bytes[64];
    DWORD i;
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0xaa;
    }
    SetLastError(1234);
    SLOT(object, slot, DUMPFN)(object, bytes);
    add(what);
    add("=");
    for (i = 0; i < size; i++) {
        add_hex(bytes[i], 2);
    }
    add_field(" error=", GetLastError());
    flush();
}

static void at_index(const char *what, void *list, DWORD slot, DWORD index) {
    void *got = (void *)MARK;
    HRESULT hr;
    SetLastError(1234);
    hr = SLOT(list, slot, ATFN)(list, index, &got);
    add(what);
    add_field(".", index);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" out=", kind_of(got));
    add_field(" error=", GetLastError());
    if (hr == 0 && got != NULL) {
        add_field(" refs=", refs(got));
        add_field(" list=", refs(list));
        add_field(" factory=", refs(factory));
    }
    flush();
    if (hr == 0 && got != NULL) {
        release(got);
    }
}

static void face_calls(void *face) {
    say("type", SLOT(face, 3, NUMBERFN)(face));
    say("simulations", SLOT(face, 6, NUMBERFN)(face));
    say("weight", SLOT(face, 37, NUMBERFN)(face));
    say("stretch", SLOT(face, 38, NUMBERFN)(face));
    say("style", SLOT(face, 39, NUMBERFN)(face));
    say("has A", (DWORD)SLOT(face, 43, HASONE)(face, 'A'));
    say("has kanji", (DWORD)SLOT(face, 43, HASONE)(face, 0x6F22));
    say("has over", (DWORD)SLOT(face, 43, HASONE)(face, 0x110000));
    say("monospaced", (DWORD)SLOT(face, 22, NUMBERFN)(face));
    dumped("metrics1", face, 18, 52);
    {
        void *strings = (void *)MARK;
        HRESULT hr = SLOT(face, 40, GOTFN)(face, &strings);
        add("family names hr=");
        add_hex((DWORD)hr, 8);
        if (hr == 0) {
            add_strings(strings);
            release(strings);
        }
        flush();
        strings = (void *)MARK;
        hr = SLOT(face, 41, GOTFN)(face, &strings);
        add("face names hr=");
        add_hex((DWORD)hr, 8);
        if (hr == 0) {
            add_strings(strings);
            release(strings);
        }
        flush();
    }
    {
        void *strings = (void *)MARK;
        BOOL exists = 9;
        HRESULT hr = SLOT(face, 42, STRINGSFN)(face, 11, &strings, &exists);
        add("win32 family hr=");
        add_hex((DWORD)hr, 8);
        add_field(" exists=", (DWORD)exists);
        if (hr == 0 && strings != NULL) {
            add_strings(strings);
            release(strings);
        }
        flush();
    }
}

static void of_family(const char *name, const WCHAR *family_name, DWORD weight, DWORD style) {
    DWORD index = 0;
    BOOL exists = 0;
    void *family = NULL, *font = NULL, *face = NULL, *again = NULL, *list = NULL;
    add(name);
    add_field(" weight=", weight);
    add_field(" style=", style);
    flush();
    SLOT(collection, 5, FINDFN)(collection, family_name, &index, &exists);
    say("exists", (DWORD)exists);
    at_index("collection1", collection, 8, index);
    at_index("collection2", collection, 9, index);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    at_index("family1", family, 10, 0);
    at_index("family1", family, 10, 999);
    SLOT(family, 8, MATCHFN)(family, weight, 5, style, &list);
    at_index("list1", list, 7, 0);
    at_index("list1", list, 7, 999);
    SLOT(family, 7, MATCHFN)(family, weight, 5, style, &font);
    say("has A", (DWORD)SLOT(font, 22, HASONE)(font, 'A'));
    say("has kanji", (DWORD)SLOT(font, 22, HASONE)(font, 0x6F22));
    say("has over", (DWORD)SLOT(font, 22, HASONE)(font, 0x110000));
    say("monospaced", (DWORD)SLOT(font, 17, NUMBERFN)(font));
    dumped("metrics1", font, 14, 52);
    dumped("panose", font, 15, 12);
    say("font refs", refs(font));
    say("new face", (DWORD)SLOT(font, 19, GOTFN)(font, &face));
    say("old face", (DWORD)SLOT(font, 13, GOTFN)(font, &again));
    say("same face", face == again);
    say("face refs", refs(face));
    say("factory", refs(factory));
    release(again);
    face_calls(face);
    release(face);
    release(list);
    release(font);
    release(family);
    say("factory", refs(factory));
    say("collection", refs(collection));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwnewer");
    of_family("segoe", L"Segoe UI", 400, 0);
    of_family("verdana", L"Verdana", 700, 0);
    of_family("gothic", L"MS Gothic", 700, 1);
    of_family("gothic", L"MS Gothic", 400, 2);
    of_family("segoe", L"Segoe UI", 700, 2);
    at_index("collection1", collection, 8, 99999);
    at_index("collection2", collection, 9, 99999);
    put("dwnewer: done\r\n");
    ExitProcess(42);
}
