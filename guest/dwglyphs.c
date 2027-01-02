/*
 * IDWriteTextAnalyzer::GetGlyphs と GetGlyphPlacements の、まとまりの対応、単位とグリフの性質、グリフの番号、送り幅とずれ。
 */
#include "dwfonts.h"
#include "dwglyphs.h"

static void *face_of(const WCHAR *family, DWORD weight, DWORD style) {
    DWORD index = 0;
    BOOL exists = FALSE;
    void *found = NULL, *font = NULL, *face = NULL;
    SLOT(collection, 5, FINDFN)(collection, family, &index, &exists);
    if (!exists) {
        return NULL;
    }
    SLOT(collection, 4, ATFN)(collection, index, &found);
    SLOT(found, 7, MATCHFN)(found, weight, 5, style, &font);
    SLOT(font, 13, OUTFN)(font, &face);
    return face;
}

static void shaping(void *face) {
    static const WCHAR *const LATIN[] = {L"abc", L"AVA To. fi ffl", L"e\x0301 a\x0308 o\x0302\x0301 x\x0301", L"x\x200dy\x200cz\x200b\x00ad", L"123 4.5 (7)", L"a\x200d\x0301" L"b\xfe0f\x0301", L"\x0301\x0301" L"a \x0301", L"\x200d\x200d\xfe0f", L"e\x0301\x0323 \x00e9\x0323", L"a\xdb40\xdd00 \x202a\x2060"};
    DWORD i;
    for (i = 0; i < COUNT(LATIN); i++) {
        shape(face, LATIN[i], 49, FALSE, 16.0f, 64, L"en-us");
    }
    shape(face, L"A\tB\nC\rD\x2028\x3000", 1, FALSE, 16.0f, 64, L"en-us");
    shape(face, L"(a)<b>\x00ab\x00bb[{}]\x2264", 49, TRUE, 16.0f, 64, L"en-us");
    shape(face, L"\x0391\x0301 \x0418\x0306", 30, FALSE, 16.0f, 64, L"en-us");
    shape(face, L"\x05d0\x05b0 \x0644\x0627", 36, FALSE, 16.0f, 64, NULL);
}

static void japanese(void *face) {
    shape(face, L"abc AV", 49, FALSE, 16.0f, 64, L"ja-jp");
    shape(face, L"\x3042\x3001\x30ac\x304b\x3099\x30cf\x309a\xff76\xff9e", 37, FALSE, 16.0f, 64, L"ja-jp");
    shape(face, L"\x4e00\xd840\xdc0b\xfe00 x\x0301", 33, FALSE, 16.0f, 64, L"ja-jp");
    shape(face, L"(\x300c\x3001)", 44, TRUE, 10.0f, 64, L"ja-jp");
}

static void limits(void *face) {
    ANALYSIS analysis = {49, 0};
    DWORD count = 0xdeadbeef;
    static const float SIZES[] = {0.0f, 7.3f, 1000.0f, -3.0f};
    DWORD i;
    for (i = 0; i < COUNT(SIZES); i++) {
        shape(face, L"AVfi.", 49, FALSE, SIZES[i], 16, L"en-us");
    }
    shape(face, L"e\x0301", 49, FALSE, 16.0f, 1, L"en-us");
    shape(face, L"abc", 49, FALSE, 16.0f, 2, L"en-us");
    shape(face, L"fi abc", 49, FALSE, 16.0f, 6, L"en-us");
    line("zero-length", get(face, L"a", 0, FALSE, &analysis, L"en-us", 16, &count));
    add_field("count ", count);
    flush();
    line("null-face", get(NULL, L"a", 1, FALSE, &analysis, L"en-us", 16, &count));
    line("null-text", get(face, NULL, 1, FALSE, &analysis, L"en-us", 16, &count));
}

void entry(void) {
    void *verdana, *gothic, *slanted, *segoe;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwglyphs");
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    verdana = face_of(L"Verdana", 400, 0);
    gothic = face_of(L"MS Gothic", 400, 0);
    slanted = face_of(L"MS Gothic", 700, 2);
    segoe = face_of(L"Segoe UI", 400, 0);
    shaping(verdana);
    japanese(gothic);
    shape(slanted, L"AVA abc", 49, FALSE, 16.0f, 64, L"en-us");
    shape(segoe, L"AV To", 49, FALSE, 32.0f, 64, L"en-us");
    limits(verdana);
    line("analyzer-release", release(analyzer));
    put("dwglyphs: done\r\n");
    ExitProcess(42);
}
