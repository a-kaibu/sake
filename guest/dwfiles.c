/*
 * IDWriteFactory::CreateFontFace が作る書体の実体と、書体から作る実体との同じさ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef unsigned short GLYPH;
typedef DWORD(WINAPI *NUMBERFN)(void *self);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *GOTFN)(void *self, void **got);
typedef HRESULT(WINAPI *FILESFN)(void *self, DWORD *count, void **files);
typedef HRESULT(WINAPI *MAKEFN)(void *self, DWORD type, DWORD count, void **files, DWORD index, DWORD sims, void **face);

static void say(const char *what, DWORD value) {
    add(what);
    add_field("=", value);
    flush();
}

static DWORD refs(void *object) {
    SLOT(object, 1, REFFN)(object);
    return SLOT(object, 2, REFFN)(object);
}

static void *factory_face(const char *what, DWORD type, void *file, DWORD index, DWORD sims) {
    void *face = NULL;
    void *files[1];
    HRESULT hr;
    files[0] = file;
    hr = SLOT(factory, 9, MAKEFN)(factory, type, 1, files, index, sims, &face);
    add("make ");
    add(what);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    flush();
    return hr == 0 ? face : NULL;
}

static void shown(const char *what, void *face, void *file) {
    void *got = NULL;
    DWORD count = 1;
    add(what);
    add_field(" refs=", refs(face));
    add_field(" type=", SLOT(face, 3, NUMBERFN)(face));
    add_field(" index=", SLOT(face, 5, NUMBERFN)(face));
    add_field(" simulations=", SLOT(face, 6, NUMBERFN)(face));
    add_field(" glyphs=", SLOT(face, 9, NUMBERFN)(face) & 0xFFFFu);
    add_field(" weight=", SLOT(face, 37, NUMBERFN)(face));
    add_field(" stretch=", SLOT(face, 38, NUMBERFN)(face));
    add_field(" style=", SLOT(face, 39, NUMBERFN)(face));
    SLOT(face, 4, FILESFN)(face, &count, &got);
    add_field(" same file=", got == file);
    add_field(" file refs=", refs(file));
    flush();
    release(got);
}

static void of_family(const char *name, const WCHAR *family_name, DWORD weight) {
    DWORD index = 0;
    BOOL exists = 0;
    void *family = NULL, *font = NULL, *face = NULL, *again = NULL, *file = NULL;
    void *first, *second, *third, *oblique, *bold;
    DWORD count = 1;
    DWORD type, number, sims;
    add(name);
    add_field(" weight=", weight);
    flush();
    SLOT(collection, 5, FINDFN)(collection, family_name, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 7, MATCHFN)(family, weight, 5, 0, &font);
    SLOT(font, 13, GOTFN)(font, &face);
    SLOT(face, 4, FILESFN)(face, &count, &file);
    type = SLOT(face, 3, NUMBERFN)(face);
    number = SLOT(face, 5, NUMBERFN)(face);
    shown("font face", face, file);
    first = factory_face("first", type, file, number, 0);
    second = factory_face("second", type, file, number, 0);
    say("first is font face", first == face);
    say("first is second", first == second);
    if (first != NULL) {
        shown("first", first, file);
    }
    SLOT(font, 13, GOTFN)(font, &again);
    say("again is font face", again == face);
    say("again is first", again == first);
    release(again);
    say("factory", refs(factory));
    release(second);
    release(first);
    release(face);
    say("factory", refs(factory));
    third = factory_face("third", type, file, number, 0);
    again = NULL;
    SLOT(font, 13, GOTFN)(font, &again);
    say("font face is third", again == third);
    if (third != NULL) {
        shown("third", third, file);
    }
    release(again);
    for (sims = 1; sims < 4; sims++) {
        bold = factory_face("simulated", type, file, number, sims);
        if (bold != NULL) {
            shown("simulated", bold, file);
        }
        oblique = factory_face("simulated again", type, file, number, sims);
        say("simulated is same", bold == oblique);
        say("simulated is third", bold == third);
        release(oblique);
        release(bold);
    }
    release(third);
    say("factory", refs(factory));
    say("file", refs(file));
    release(file);
    release(font);
    release(family);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfiles");
    of_family("segoe", L"Segoe UI", 400);
    of_family("segoe bold", L"Segoe UI", 700);
    of_family("gothic", L"MS Gothic", 400);
    of_family("ui gothic", L"MS UI Gothic", 400);
    put("dwfiles: done\r\n");
    ExitProcess(42);
}
