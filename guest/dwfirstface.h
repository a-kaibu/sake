/* 書体の方法の、最後のエラーを 0 にする呼び出しを測るゲストの共通の部分。 */
#ifndef SAKE_GUEST_DWFIRSTFACE_H
#define SAKE_GUEST_DWFIRSTFACE_H

#include "dwfonts.h"

typedef HRESULT(WINAPI *DESIGNFN)(void *self, const unsigned short *glyphs, DWORD count, int *metrics, BOOL sideways);
typedef HRESULT(WINAPI *TABLEFN)(void *self, DWORD tag, const void **data, DWORD *size, void **context, BOOL *exists);
typedef HRESULT(WINAPI *OUTLINEFN)(void *self, DWORD em, const unsigned short *glyphs, const DWORD *advances, const void *offsets, DWORD count, BOOL sideways, BOOL right_to_left, void *sink);
typedef HRESULT(WINAPI *INDICESFN)(void *self, const DWORD *points, DWORD count, unsigned short *glyphs);
typedef HRESULT(WINAPI *GDIFN)(void *self, DWORD em, DWORD ppd, const void *transform, unsigned short *metrics);

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR ENGLISH[] = {'e', 'n', '-', 'u', 's', 0};
static void *family;
static void *font;
static void *face;
static void *strings;
static unsigned short glyph;

static void WINAPI sink_one(void *self, DWORD value) {
    (void)self;
    (void)value;
}
static void WINAPI sink_begin(void *self, DWORD x, DWORD y, DWORD begin) {
    (void)self;
    (void)x;
    (void)y;
    (void)begin;
}
static void WINAPI sink_points(void *self, const void *points, DWORD count) {
    (void)self;
    (void)points;
    (void)count;
}
static const void *const METHODS[] = {NULL, NULL, NULL, (const void *)sink_one, (const void *)sink_one, (const void *)sink_begin, (const void *)sink_points, (const void *)sink_points, (const void *)sink_one, NULL};
static const void *const *sink = METHODS;

static HRESULT collected(void) { return SLOT(factory, 3, COLLECTIONFN)(factory, &collection, 0); }
static HRESULT checked(void) { return SLOT(factory, 3, COLLECTIONFN)(factory, &collection, 1); }
static HRESULT found(void) {
    DWORD index = 0;
    BOOL exists = 0;
    HRESULT hr = SLOT(collection, 5, FINDFN)(collection, GOTHIC, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    return hr;
}
static HRESULT names(void) { return SLOT(family, 6, OUTFN)(family, &strings); }
static HRESULT matched(void) { return SLOT(family, 7, MATCHFN)(family, 400, 5, 0, &font); }
static HRESULT listed(void) {
    void *list = NULL;
    return SLOT(family, 8, MATCHFN)(family, 400, 5, 0, &list);
}
static HRESULT face_names(void) { return SLOT(font, 8, OUTFN)(font, &strings); }
static HRESULT information(void) {
    BOOL exists = 0;
    return SLOT(font, 9, STRINGSFN)(font, 1, &strings, &exists);
}
static HRESULT has(void) {
    BOOL exists = 0;
    return SLOT(font, 12, HASFN)(font, 0x41, &exists);
}
static HRESULT made_face(void) { return SLOT(font, 13, OUTFN)(font, &face); }
static HRESULT from_face(void) {
    void *got = NULL;
    return SLOT(collection, 6, FROMFACE)(collection, face, &got);
}
static HRESULT indices(void) {
    DWORD point = 0x41;
    return SLOT(face, 11, INDICESFN)(face, &point, 1, &glyph);
}
static HRESULT gdi(void) {
    unsigned short metrics[10];
    return SLOT(face, 16, GDIFN)(face, 0x41400000u, F_ONE, NULL, metrics);
}
static void *file;
static HRESULT files(void) {
    DWORD one = 1;
    return SLOT(face, 4, FILESFN)(face, &one, &file);
}
static HRESULT loaded(void) {
    void *loader = NULL;
    return SLOT(file, 4, OUTFN)(file, &loader);
}
static HRESULT analyzed(void) {
    BOOL supported = 0;
    DWORD type = 0, kind = 0, count = 0;
    return SLOT(file, 5, HRESULT(WINAPI *)(void *, BOOL *, DWORD *, DWORD *, DWORD *))(file, &supported, &type, &kind, &count);
}
static HRESULT design(void) {
    int metrics[7];
    return SLOT(face, 10, DESIGNFN)(face, &glyph, 1, metrics, 0);
}
static HRESULT table(void) {
    const void *data = NULL;
    void *context = NULL;
    DWORD size = 0;
    BOOL exists = 0;
    return SLOT(face, 12, TABLEFN)(face, 0x64616568u, &data, &size, &context, &exists);
}
static HRESULT outline(void) { return SLOT(face, 14, OUTLINEFN)(face, 0x41800000u, &glyph, NULL, NULL, 1, 0, 0, (void *)&sink); }

static void twice(const char *name, HRESULT (*body)(void)) {
    DWORD i;
    for (i = 0; i < 2; i++) {
        HRESULT hr;
        SetLastError(MARK);
        hr = body();
        result(name, hr);
    }
}

/* NULL の地域と NULL の番号に、出力先が書かれるか。 */
static void untouched(void) {
    DWORD index = MARK;
    BOOL exists = 9;
    unsigned short glyphs[2] = {7, 7};
    line("null locale", (DWORD)SLOT(strings, 4, FINDFN)(strings, NULL, &index, &exists));
    line(" index", index);
    line(" exists", (DWORD)exists);
    line("english", (DWORD)SLOT(strings, 4, FINDFN)(strings, ENGLISH, &index, &exists));
    line("null points", (DWORD)SLOT(face, 11, INDICESFN)(face, NULL, 1, glyphs));
    line(" first", glyphs[0]);
    line(" second", glyphs[1]);
}

static void begin_first(const char *name) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    SetLastError(MARK);
    result("factory", DWriteCreateFactory(1, &IID_FACTORY, &factory));
    twice("collection", collected);
    twice("collection checked", checked);
    twice("find", found);
    twice("names", names);
    twice("match", matched);
    twice("list", listed);
    twice("face names", face_names);
    twice("information", information);
    twice("has", has);
    twice("face", made_face);
    twice("from face", from_face);
    twice("indices", indices);
    twice("gdi", gdi);
}
static void end_first(const char *name) {
    untouched();
    put(name);
    put(": done\r\n");
}

#endif
