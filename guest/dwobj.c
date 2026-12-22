/*
 * DirectWrite の書体のオブジェクトの照会・同一性・持ち主。MS Gothic の一つ目の書体で確かめる。
 *
 * - query: オブジェクトの種類ごとに、答えるインターフェイスと、同じポインタか。
 * - owners: オブジェクトを一つ作るごとと放すごとの、工場と集まりの参照の数。
 * - face: 別の書体のオブジェクト・別の集まり・別の工場から作った face が同じポインタか。
 * - file: ファイルのオブジェクト・鍵・読み手・道筋の約束。
 * - list: GetMatchingFonts の一覧の方法。
 * - null: 出力先が NULL の作成。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *ANALYZEFN)(void *self, BOOL *supported, DWORD *file, DWORD *face, DWORD *faces);
typedef HRESULT(WINAPI *TIMEFN)(void *self, const void *key, DWORD size, DWORD *time);

static const Named IIDS[] = {
    {"FontCollection", {0xa84cee02, 0x3eea, 0x4eee, {0xa8, 0x27, 0x87, 0xc1, 0xa0, 0x2a, 0x0f, 0xcc}}},
    {"FontCollection1", {0x53585141, 0xd9f8, 0x4095, {0x83, 0x21, 0xd7, 0x3c, 0xf6, 0xbd, 0x11, 0x6c}}},
    {"FontCollection2", {0x514039c6, 0x4617, 0x4064, {0xbf, 0x8b, 0x92, 0xea, 0x83, 0xe5, 0x06, 0xe0}}},
    {"FontCollection3", {0xa4d055a6, 0xf9e3, 0x4e25, {0x93, 0xb7, 0x9e, 0x30, 0x9f, 0x3a, 0xf8, 0xe9}}},
    {"FontList", {0x1a0d8438, 0x1d97, 0x4ec1, {0xae, 0xf9, 0xa2, 0xfb, 0x86, 0xed, 0x6a, 0xcb}}},
    {"FontList1", {0xda20d8ef, 0x812a, 0x4c43, {0x98, 0x02, 0x62, 0xec, 0x4a, 0xbd, 0x7a, 0xde}}},
    {"FontList2", {0xc0763a34, 0x77af, 0x445a, {0xb7, 0x35, 0x08, 0xc3, 0x7b, 0x0a, 0x5b, 0xf5}}},
    {"FontFamily", {0xda20d8ef, 0x812a, 0x4c43, {0x98, 0x02, 0x62, 0xec, 0x4a, 0xbd, 0x7a, 0xdd}}},
    {"FontFamily1", {0xda20d8ef, 0x812a, 0x4c43, {0x98, 0x02, 0x62, 0xec, 0x4a, 0xbd, 0x7a, 0xdf}}},
    {"FontFamily2", {0x3ed49e77, 0xa398, 0x4261, {0xb9, 0xcf, 0xc1, 0x26, 0xc2, 0x13, 0x1e, 0xf3}}},
    {"Font", {0xacd16696, 0x8c14, 0x4f5d, {0x87, 0x7e, 0xfe, 0x3f, 0xc1, 0xd3, 0x27, 0x37}}},
    {"Font1", {0xacd16696, 0x8c14, 0x4f5d, {0x87, 0x7e, 0xfe, 0x3f, 0xc1, 0xd3, 0x27, 0x38}}},
    {"Font2", {0x29748ed6, 0x8c9c, 0x4a6a, {0xbe, 0x0b, 0xd9, 0x12, 0xe8, 0x53, 0x89, 0x44}}},
    {"FontFace", {0x5f49804d, 0x7024, 0x4d43, {0xbf, 0xa9, 0xd2, 0x59, 0x84, 0xf5, 0x38, 0x49}}},
    {"FontFace1", {0xa71efdb4, 0x9fdb, 0x4838, {0xad, 0x90, 0xcf, 0xc3, 0xbe, 0x8c, 0x3d, 0xaf}}},
    {"FontFace2", {0xd8b768ff, 0x64bc, 0x4e66, {0x98, 0x2b, 0xec, 0x8e, 0x87, 0xf6, 0x93, 0xf7}}},
    {"FontFace3", {0xd37d7598, 0x09be, 0x4222, {0xa2, 0x36, 0x20, 0x81, 0x34, 0x1c, 0xc1, 0xf2}}},
    {"FontFace4", {0x27f2a904, 0x4eb8, 0x441d, {0x96, 0x78, 0x05, 0x63, 0xf5, 0x3e, 0x3e, 0x2f}}},
    {"FontFace5", {0x98eff3a5, 0xb667, 0x479a, {0xb1, 0x45, 0xe2, 0xfa, 0x5b, 0x9f, 0xdc, 0x29}}},
    {"FontFace6", {0xc4b1fe1b, 0x6e84, 0x47d5, {0xb5, 0x4c, 0xa5, 0x97, 0x98, 0x1b, 0x06, 0xad}}},
    {"FontFace7", {0x3945b85b, 0xbc95, 0x40f7, {0xb7, 0x2c, 0x8b, 0x73, 0xbf, 0xc7, 0xe1, 0x3b}}},
    {"LocalizedStrings", {0x08256209, 0x099a, 0x4b34, {0xb8, 0x6d, 0xc2, 0x2b, 0x11, 0x0e, 0x77, 0x71}}},
    {"FontFile", {0x739d886a, 0xcef5, 0x47dc, {0x87, 0x69, 0x1a, 0x8b, 0x41, 0xbe, 0xbb, 0xb0}}},
    {"FontFileLoader", {0x727cad4e, 0xd6af, 0x4c9e, {0x8a, 0x08, 0xd6, 0x95, 0xb1, 0x1c, 0xaa, 0x49}}},
    {"LocalFontFileLoader", {0xb2d9f3ec, 0xc9fe, 0x4a11, {0xa2, 0xec, 0xd8, 0x62, 0x08, 0xf7, 0xc0, 0xa2}}},
    {"FontFaceReference", {0x5e7fa7ca, 0xdde3, 0x424c, {0x89, 0xf0, 0x9f, 0xcd, 0x6f, 0xed, 0x58, 0xcd}}},
    {"FontSet", {0x53585141, 0xd9f8, 0x4095, {0x83, 0x21, 0xd7, 0x3c, 0xf6, 0xbd, 0x11, 0x6b}}},
};
static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};

static void *family;
static void *font;
static void *face;
static void *strings;
static void *list;
static void *file;
static void *loader;

static void queries(const char *name, void *object) {
    void *unknown = NULL;
    void *again = NULL;
    DWORD i;
    SLOT(object, 0, QIFN)(object, &IID_UNKNOWN, &unknown);
    SLOT(object, 0, QIFN)(object, &IID_UNKNOWN, &again);
    add("query.");
    add(name);
    add_field(" unknown=", unknown == object);
    add_field(" stable=", unknown == again);
    release(unknown);
    release(again);
    for (i = 0; i < COUNT(IIDS); i++) {
        void *got = (void *)MARK;
        HRESULT hr = SLOT(object, 0, QIFN)(object, &IIDS[i].iid, &got);
        if (hr == 0) {
            add(" ");
            add(IIDS[i].name);
            add_field("=", got == object);
            release(got);
        } else if ((DWORD)hr != 0x80004002u || got != NULL) {
            add(" ");
            add(IIDS[i].name);
            add(" hr=");
            add_hex((DWORD)hr, 8);
            add_field(" out=", kind_of(got));
        }
    }
    flush();
}

static DWORD count_of(void *object) {
    add_ref(object);
    return release(object);
}
static void owners(const char *name) {
    add("owners.");
    add(name);
    add_field(" factory=", count_of(factory));
    add_field(" collection=", count_of(collection));
    if (family != NULL) {
        add_field(" family=", count_of(family));
    }
    if (font != NULL) {
        add_field(" font=", count_of(font));
    }
    if (face != NULL) {
        add_field(" face=", count_of(face));
    }
    if (file != NULL) {
        add_field(" file=", count_of(file));
    }
    flush();
}
static void *gothic_of(void *from) {
    DWORD index = 0;
    BOOL exists = 0;
    void *got = NULL;
    SLOT(from, 5, FINDFN)(from, GOTHIC, &index, &exists);
    SLOT(from, 4, ATFN)(from, index, &got);
    return got;
}
static void *face_of(void *from) {
    void *got = NULL;
    SLOT(from, 13, OUTFN)(from, &got);
    return got;
}
static void faces(void) {
    void *second_font = NULL;
    void *other_font = NULL;
    void *bold = NULL;
    void *other_collection = NULL;
    void *other_family;
    void *other_factory = NULL;
    void *got;
    SLOT(family, 5, ATFN)(family, 0, &second_font);
    got = face_of(second_font);
    line("face other font", got == face);
    release(got);
    release(second_font);
    SLOT(family, 5, ATFN)(family, 1, &bold);
    got = face_of(bold);
    line("face bold", got == face);
    line(" sim", SLOT(got, 6, GETFN)(got));
    release(got);
    release(bold);
    SLOT(factory, 3, COLLECTIONFN)(factory, &other_collection, 0);
    other_family = gothic_of(other_collection);
    SLOT(other_family, 5, ATFN)(other_family, 0, &other_font);
    got = face_of(other_font);
    line("face other collection", got == face);
    release(got);
    got = NULL;
    line("from face other collection", (DWORD)SLOT(other_collection, 6, FROMFACE)(other_collection, face, &got));
    if (got != NULL) {
        release(got);
    }
    release(other_font);
    release(other_family);
    release(other_collection);
    DWriteCreateFactory(1, &IID_FACTORY, &other_factory);
    SLOT(other_factory, 3, COLLECTIONFN)(other_factory, &other_collection, 0);
    other_family = gothic_of(other_collection);
    SLOT(other_family, 5, ATFN)(other_family, 0, &other_font);
    got = face_of(other_font);
    line("face other factory", got == face);
    release(got);
    got = NULL;
    line("from face other factory", (DWORD)SLOT(other_collection, 6, FROMFACE)(other_collection, face, &got));
    if (got != NULL) {
        release(got);
    }
    release(other_font);
    release(other_family);
    release(other_collection);
    release(other_factory);
}
static void files(void) {
    void *second = NULL;
    void *other = NULL;
    const void *key = NULL;
    const void *again = NULL;
    DWORD one = 1, size = 0, i, length;
    BOOL supported = 9;
    DWORD type = MARK, face_type = MARK, count = MARK;
    HRESULT hr;
    SLOT(face, 4, FILESFN)(face, &one, &file);
    owners("file");
    SLOT(face, 4, FILESFN)(face, &one, &second);
    line("file same", second == file);
    release(second);
    line("key", (DWORD)SLOT(file, 3, KEYFN)(file, &key, &size));
    line(" size", size);
    SLOT(file, 3, KEYFN)(file, &again, &size);
    line(" same", again == key);
    line("loader", (DWORD)SLOT(file, 4, OUTFN)(file, &loader));
    SLOT(file, 4, OUTFN)(file, &other);
    line(" same", other == loader);
    line(" release", release(other) != 0);
    queries("loader", loader);
    line("analyze", (DWORD)SLOT(file, 5, ANALYZEFN)(file, &supported, &type, &face_type, &count));
    line(" supported", (DWORD)supported);
    line(" file", type);
    line(" face", face_type);
    line(" faces", count);
    supported = 9;
    type = MARK;
    count = MARK;
    length = MARK;
    line("length", (DWORD)SLOT(loader, 4, HRESULT(WINAPI *)(void *, const void *, DWORD, DWORD *))(loader, key, size, &length));
    line(" length", length);
    for (i = 0; i < 4; i++) {
        const DWORD rooms[4] = {0, length, length + 1, 200};
        text[0] = 'z';
        text[1] = 'z';
        text[2] = 0;
        SetLastError(MARK);
        hr = SLOT(loader, 5, PATHFN)(loader, key, size, text, rooms[i]);
        add_field("path size=", rooms[i]);
        add(" hr=");
        add_hex((DWORD)hr, 8);
        add_field(" error=", GetLastError());
        add(" text=\"");
        add_wide(text);
        add("\"");
        flush();
    }
    for (i = 0; i < size; i += 32) {
        DWORD k;
        add_field("key.", i);
        add(" ");
        for (k = i; k < size && k < i + 32; k++) {
            /* 初めの 8 バイトはファイルの書き込みの時刻で、機械で違う。 */
            if (k >= 8) {
                add_hex(((const unsigned char *)key)[k], 2);
            }
        }
        flush();
    }
    {
        DWORD time[2] = {0, 0};
        line("time", (DWORD)SLOT(loader, 6, TIMEFN)(loader, key, size, time));
        line(" set", time[1] != 0);
        line(" in key", size >= 8 && time[0] == ((const DWORD *)key)[0] && time[1] == ((const DWORD *)key)[1]);
    }
    length = MARK;
    line("length short key", (DWORD)SLOT(loader, 4, HRESULT(WINAPI *)(void *, const void *, DWORD, DWORD *))(loader, key, 4, &length));
    line(" length", length);
    line("length no key", (DWORD)SLOT(loader, 4, HRESULT(WINAPI *)(void *, const void *, DWORD, DWORD *))(loader, NULL, 0, &length));
    line(" length", length);
}
static void lists(void) {
    void *got = (void *)MARK;
    line("list", (DWORD)SLOT(family, 8, MATCHFN)(family, 700, 5, 2, &list));
    owners("list");
    queries("list", list);
    line("list count", SLOT(list, 4, GETFN)(list));
    line("list out of range", (DWORD)SLOT(list, 5, ATFN)(list, 1000, &got));
    line(" out", kind_of(got));
    line("list collection", (DWORD)SLOT(list, 3, OUTFN)(list, &got));
    line(" same", got == collection);
    release(got);
    line("list font", (DWORD)SLOT(list, 5, ATFN)(list, 0, &got));
    {
        void *back = NULL;
        SLOT(got, 3, OUTFN)(got, &back);
        line(" family", back == family);
        release(back);
    }
    owners("list font");
    line(" release", release(got));
    line("list release", release(list));
    owners("list release");
}

static void null_collection(void) { result("null collection", SLOT(factory, 3, COLLECTIONFN)(factory, NULL, 0)); }
static void null_family(void) { result("null family", SLOT(collection, 4, ATFN)(collection, 0, NULL)); }
static void null_family_bad(void) { result("null family bad", SLOT(collection, 4, ATFN)(collection, 1000, NULL)); }
static void null_find(void) { DWORD index = 0; result("null find", SLOT(collection, 5, FINDFN)(collection, GOTHIC, &index, NULL)); }
static void null_find_index(void) { BOOL exists = 0; result("null find index", SLOT(collection, 5, FINDFN)(collection, GOTHIC, NULL, &exists)); }
static void null_find_name(void) { BOOL exists = 0; DWORD index = 0; result("null find name", SLOT(collection, 5, FINDFN)(collection, NULL, &index, &exists)); }
static void null_from(void) { void *got = (void *)MARK; made("null from", SLOT(collection, 6, FROMFACE)(collection, NULL, &got), got); }
static void null_font(void) { result("null font", SLOT(family, 5, ATFN)(family, 0, NULL)); }
static void null_names(void) { result("null names", SLOT(family, 6, OUTFN)(family, NULL)); }
static void null_match(void) { result("null match", SLOT(family, 7, MATCHFN)(family, 400, 5, 0, NULL)); }
static void null_list(void) { result("null list", SLOT(family, 8, MATCHFN)(family, 400, 5, 0, NULL)); }
static void null_face(void) { result("null face", SLOT(font, 13, OUTFN)(font, NULL)); }
static void null_info(void) { BOOL exists = 0; result("null info", SLOT(font, 9, STRINGSFN)(font, 1, NULL, &exists)); }
static void null_info_none(void) { BOOL exists = 0; result("null info none", SLOT(font, 9, STRINGSFN)(font, 0, NULL, &exists)); }
static void null_info_exists(void) { void *got = NULL; result("null info exists", SLOT(font, 9, STRINGSFN)(font, 1, &got, NULL)); }
static void null_has(void) { result("null has", SLOT(font, 12, HASFN)(font, 0x41, NULL)); }
static void null_metrics(void) { SLOT(font, 11, METRICSFN)(font, NULL); put("null metrics\r\n"); }
static void null_locale(void) { DWORD index = 0; BOOL exists = 0; result("null locale", SLOT(strings, 4, FINDFN)(strings, NULL, &index, &exists)); }
static void null_length(void) { result("null length", SLOT(strings, 7, LENGTHFN)(strings, 0, NULL)); }
static void null_length_bad(void) { result("null length bad", SLOT(strings, 7, LENGTHFN)(strings, 9, NULL)); }
static void null_count(void) { result("null count", SLOT(face, 4, FILESFN)(face, NULL, NULL)); }
static void null_points(void) { unsigned short glyph = 7; result("null points", SLOT(face, 11, HRESULT(WINAPI *)(void *, const DWORD *, DWORD, unsigned short *))(face, NULL, 1, &glyph)); line(" glyph", glyph); }
static void null_glyphs(void) { DWORD point = 0x41; result("null glyphs", SLOT(face, 11, HRESULT(WINAPI *)(void *, const DWORD *, DWORD, unsigned short *))(face, &point, 1, NULL)); }

void entry(void) {
    static void (*const NULLS[])(void) = {null_collection, null_family, null_family_bad, null_find, null_find_index, null_find_name, null_from, null_font, null_names, null_match, null_list, null_face, null_info, null_info_none, null_info_exists, null_has, null_metrics, null_locale, null_length, null_length_bad, null_count, null_points, null_glyphs};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwobj");
    owners("collection");
    queries("collection", collection);
    family = gothic_of(collection);
    owners("family");
    queries("family", family);
    SLOT(family, 5, ATFN)(family, 0, &font);
    owners("font");
    queries("font", font);
    SLOT(family, 6, OUTFN)(family, &strings);
    owners("strings");
    queries("strings", strings);
    face = face_of(font);
    owners("face");
    queries("face", face);
    lists();
    faces();
    files();
    queries("file", file);
    SetLastError(MARK);
    for (i = 0; i < COUNT(NULLS); i++) {
        guarded("null", NULLS[i]);
        owners("after null");
    }
    line("strings release", release(strings));
    line("font release", release(font));
    font = NULL;
    owners("no font");
    line("family release", release(family));
    family = NULL;
    owners("no family");
    line("face release", release(face));
    face = NULL;
    owners("no face");
    line("file release", release(file));
    file = NULL;
    owners("no file");
    line("loader release", release(loader) != 0);
    owners("no loader");
    line("collection release", release(collection));
    line("factory release", release(factory));
    put("dwobj: done\r\n");
    ExitProcess(42);
}
