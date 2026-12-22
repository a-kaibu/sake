/*
 * DirectWrite の書体のオブジェクトが持つ工場の参照の縦断シナリオ。体験版は書体の実体だけを残し、集まりと工場を先に放す。
 *
 * 独立した工場 (DWRITE_FACTORY_TYPE_ISOLATED) の参照の数を、集まり・テキストの形式・書体の実体・ファイル・文字列を作った後と、
 * 持ち主を先に放した後に数える。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *CREATEFORMAT)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **format);

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR LOCALE[] = {'e', 'n', '-', 'U', 'S', 0};

static void owners(const char *name) {
    DWORD added = add_ref(factory);
    put(name);
    put(" add=");
    put_hex(added);
    put(" release=");
    put_hex(release(factory));
    put("\r\n");
}
static void *collected(void) {
    void *got = NULL;
    SLOT(factory, 3, COLLECTIONFN)(factory, &got, 0);
    return got;
}
static void *format_of(void) {
    void *got = NULL;
    SLOT(factory, 15, CREATEFORMAT)(factory, GOTHIC, NULL, 400, 0, 5, 0x41800000u, LOCALE, &got);
    return got;
}
/* 家族 `name` の `at` 番目の書体。家族は放し、書体だけが持つ。 */
static void *font_of(void *from, const WCHAR *name, DWORD number) {
    DWORD index = 0;
    BOOL exists = 0;
    void *family = NULL;
    void *got = NULL;
    SLOT(from, 5, FINDFN)(from, name, &index, &exists);
    SLOT(from, 4, ATFN)(from, index, &family);
    SLOT(family, 5, ATFN)(family, number, &got);
    release(family);
    return got;
}
static void *face_of(void *font) {
    void *got = NULL;
    SLOT(font, 13, OUTFN)(font, &got);
    return got;
}

static void collections(void) {
    void *first = collected();
    void *second;
    void *format;
    owners("collection");
    second = collected();
    owners("two collections");
    format = format_of();
    owners("format with collections");
    release(first);
    release(second);
    owners("format only");
    first = collected();
    owners("collection again");
    release(format);
    owners("collection only");
    release(first);
    owners("nothing");
}
static void chain(void) {
    void *owner = collected();
    void *font = font_of(owner, GOTHIC, 0);
    void *strings = NULL;
    BOOL exists = 0;
    release(owner);
    owners("font only");
    SLOT(font, 9, STRINGSFN)(font, 1, &strings, &exists);
    release(font);
    owners("strings only");
    release(strings);
    owners("nothing");
}
static void faces(void) {
    void *owner = collected();
    void *regular = font_of(owner, GOTHIC, 0);
    void *bold = font_of(owner, GOTHIC, 1);
    void *other = font_of(owner, PGOTHIC, 0);
    void *first = face_of(regular);
    void *second;
    void *third;
    void *file = NULL;
    void *file_other = NULL;
    void *loader = NULL;
    DWORD one = 1;
    owners("face");
    second = face_of(regular);
    owners("face twice");
    release(second);
    second = face_of(bold);
    owners("two faces");
    third = face_of(other);
    owners("three faces");
    SLOT(first, 4, FILESFN)(first, &one, &file);
    SLOT(third, 4, FILESFN)(third, &one, &file_other);
    line("file same", file == file_other);
    owners("file");
    release(file_other);
    SLOT(file, 4, OUTFN)(file, &loader);
    owners("loader");
    release(regular);
    release(bold);
    release(other);
    release(owner);
    owners("faces only");
    line("release third", release(third));
    owners("two faces only");
    line("release second", release(second));
    owners("face only");
    owner = collected();
    regular = font_of(owner, GOTHIC, 0);
    second = face_of(regular);
    line("face again same", second == first);
    release(second);
    release(regular);
    release(owner);
    line("release first", release(first));
    owners("file only");
    line("release file", release(file));
    owners("loader only");
    release(loader);
    owners("nothing");
}
static void without_factory(void) {
    void *owner = collected();
    void *font = font_of(owner, GOTHIC, 0);
    void *face = face_of(font);
    line("factory release", release(factory));
    line("collection release", release(owner));
    line("font release", release(font));
    line("glyphs", SLOT(face, 9, GETFN)(face) & 0xFFFFu);
    line("face release", release(face));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwhold: start\r\n");
    line("factory", (DWORD)DWriteCreateFactory(1, &IID_FACTORY, &factory));
    owners("alone");
    collections();
    chain();
    faces();
    without_factory();
    put("dwhold: done\r\n");
    ExitProcess(42);
}
