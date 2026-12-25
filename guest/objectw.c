/*
 * GetObjectA と GetObjectW の答えと書いたバイトを、種類ごとに幾つかの大きさで読むゲスト。
 *
 * フォントの名前の NUL の後ろには、Windows が作るときや読むときのスタックの残りを書く範囲がある (回ごとに変わる)。
 * その範囲は呼ぶ前に決め (holes)、書いた所を 0xDD に置き換えてから出力する。
 */
#include "answer.h"
#include "gdi.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI GetObjectW(HGDIOBJ object, int size, void *out);
IMPORT int WINAPI GetObjectA(HGDIOBJ object, int size, void *out);
IMPORT HGDIOBJ WINAPI CreateFontIndirectExW(const void *font);
IMPORT HGDIOBJ WINAPI CreateFontIndirectW(const void *font);
IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *font);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT HGDIOBJ WINAPI CreateHatchBrush(int style, COLORREF color);
IMPORT HGDIOBJ WINAPI CreateBitmap(int width, int height, UINT planes, UINT depth, const void *bits);
IMPORT HGDIOBJ WINAPI CreatePalette(const void *palette);
IMPORT HGDIOBJ WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT HANDLE WINAPI GetColorSpace(HDC dc);
IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT HGDIOBJ WINAPI CreateFontW(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const WCHAR *face);

typedef int(WINAPI *GET)(HGDIOBJ object, int size, void *out);

/* 置き換える範囲 [from, to)。 */
struct hole {
    int from, to;
};

#define ROOM_WORDS 140

static void read_with(GET get, const char *name, HGDIOBJ object, const int *sizes, int count, struct hole hole) {
    static DWORD room[ROOM_WORDS];
    BYTE *bytes = (BYTE *)room;
    int i;
    put(name);
    put("\r\n");
    ANSWER(" null", get(object, 0, NULL));
    ANSWER(" null.size", get(object, 400, NULL));
    for (i = 0; i < count; i++) {
        int k, got;
        untouched(room, ROOM_WORDS);
        words(" size", &sizes[i], 1);
        SetLastError(MARK);
        got = get(object, sizes[i], room);
        answered(" got", (DWORD)got);
        /* 画素の場所は環境で変わるので、有るか無いかだけを書く。 */
        if (name[0] == 'b' && name[1] == 'i' && sizes[i] >= 24) room[5] = room[5] != 0;
        for (k = hole.from; k < hole.to && k < got; k++) bytes[k] = 0xDD;
        for (k = ROOM_WORDS - 1; k > 0 && room[k] == 0xEEEEEEEEu; k--) {
        }
        words(" room", room, (DWORD)k + 1);
    }
}

/* A の大きさ 188 と 260 は文字列ごとに NUL まで書くので、どのバイトも決まる。 */
static void read_narrow(const char *name, HGDIOBJ object, int name_end) {
    static const int cut[] = {0, 1, 27, 28, 30, 60, 61, 91, 92, 93, 124, 125, 156, 192, 200, 356, 420};
    static const int strings[] = {188, 260};
    struct hole after = {0, 1000};
    struct hole none = {0, 0};
    after.from = name_end;
    put("A ");
    read_with(GetObjectA, name, object, cut, (int)(sizeof(cut) / sizeof(cut[0])), after);
    put("A strings ");
    read_with(GetObjectA, name, object, strings, 2, none);
}

static void read_wide(const char *name, HGDIOBJ object, int from, int to) {
    static const int sizes[] = {0, 1, 27, 28, 30, 60, 91, 92, 93, 124, 156, 220, 284, 348, 356, 357, 420};
    struct hole hole = {0, 0};
    hole.from = from;
    hole.to = to;
    put("W ");
    read_with(GetObjectW, name, object, sizes, (int)(sizeof(sizes) / sizeof(sizes[0])), hole);
}

static void read_both(const char *name, HGDIOBJ object, const int *sizes, int count) {
    struct hole none = {0, 0};
    put("A ");
    read_with(GetObjectA, name, object, sizes, count, none);
    put("W ");
    read_with(GetObjectW, name, object, sizes, count, none);
}

#define READ(name, object, sizes) read_both((name), (object), (sizes), (int)(sizeof(sizes) / sizeof((sizes)[0])))

/* 名前の欄 4 つを持つ ENUMLOGFONTEXDVW。欄の NUL の後ろは `filler` にする。 */
static void extended_font(DWORD *font, DWORD filler, DWORD stamp, DWORD axes) {
    static const int fields[] = {7, 23, 55, 71};
    static const DWORD names[] = {0x007A004B, 0x006C0046, 0x00740053, 0x00630053};
    int i;
    for (i = 0; i < 105; i++) font[i] = filler;
    for (i = 0; i < 7; i++) font[i] = 0;
    font[0] = (DWORD)-16;
    font[4] = 400;
    for (i = 0; i < 4; i++) {
        font[fields[i]] = names[i];
        font[fields[i] + 1] = filler & 0xFFFF0000;
    }
    font[87] = stamp;
    font[88] = axes;
    font[89] = 111;
    font[90] = 222;
}

void entry(void) {
    static const WCHAR accented[] = {0x00DC, 'n', 0x00EF, 'c', 0x00F8, 'd', 0x00E9, 0};
    static const WCHAR longest[] = {'a','b','c','d','e','f','g','h','i','j','k','l','m','n','o','p','q','r','s','t','u','v','w','x','y','z','0','1','2','3','4', 0};
    static const struct { WORD version, count; DWORD entries[3]; } palette = {0x300, 3, {0x112233, 0x445566, 0x778899}};
    static const BITMAPINFOHEADER header = {40, 7, -5, 1, 24, 0, 0, 0, 0, 0, 0};
    static const int small[] = {0, 8, 11, 12, 15, 16, 17, 60};
    static const int bitmaps[] = {0, 23, 24, 25, 83, 84, 85};
    static const int palettes[] = {0, 1, 2, 3, 4};
    static const int spaces[] = {0, 124, 328, 588};
    static const int nulls[] = {1, 59, 91, 93, 356, 1000};
    static const int gone_sizes[] = {0, 60, 92, 188};
    static DWORD extended[105];
    static DWORD wide[23];
    static char narrow[60];
    void *bits;
    int i;
    HDC dc = CreateCompatibleDC(NULL);
    HGDIOBJ gone = CreateFontA(-9, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Gone");
    HGDIOBJ made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    made = CreateFontA(-20, 3, 4, 5, 700, 1, 1, 1, 128, 2, 3, 4, 5, "Kikizake");
    read_narrow("font.ansi", made, 37);
    read_wide("font.ansi", made, 92, 348);

    made = CreateFontW(12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, accented);
    read_narrow("font.wide", made, 36);
    read_wide("font.wide", made, 44, 92);

    made = CreateFontW(12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, longest);
    read_narrow("font.long", made, 60);
    read_wide("font.long", made, 92, 92);

    made = CreateFontW(12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, NULL);
    read_narrow("font.none", made, 29);
    read_wide("font.none", made, 30, 92);

    /* 名前の NUL の後ろに印を置いた LOGFONTW と LOGFONTA。 */
    for (i = 7; i < 23; i++) wide[i] = 0x58595859;
    wide[0] = (DWORD)-11;
    wide[4] = 400;
    wide[7] = 0x00620041;
    wide[8] = 0x58590000;
    made = CreateFontIndirectW(wide);
    read_narrow("font.tail.wide", made, 31);
    read_wide("font.tail.wide", made, 0, 0);

    for (i = 28; i < 60; i++) narrow[i] = 'z';
    narrow[0] = (char)-11;
    narrow[1] = narrow[2] = narrow[3] = (char)-1;
    narrow[28] = 'C';
    narrow[29] = 'd';
    narrow[30] = 0;
    made = CreateFontIndirectA(narrow);
    read_narrow("font.tail.narrow", made, 31);
    read_wide("font.tail.narrow", made, 92, 348);

    extended_font(extended, 0x51525152, 0x08007664, 0);
    made = CreateFontIndirectExW(extended);
    read_wide("font.extended.tail", made, 0, 0);
    extended_font(extended, 0, 0x12345678, 2);
    made = CreateFontIndirectExW(extended);
    read_narrow("font.extended", made, 31);
    read_wide("font.extended", made, 0, 0);

    /* ストックの書体 ANSI_FIXED_FONT (コードページによらず同じ)。 */
    read_wide("stock.ansifixed", GetStockObject(11), 0, 0);

    READ("pen", CreatePen(1, 3, RGB(1, 2, 3)), small);
    READ("brush", CreateSolidBrush(RGB(4, 5, 6)), small);
    READ("brush.hatch", CreateHatchBrush(2, RGB(7, 8, 9)), small);
    READ("palette", CreatePalette(&palette), palettes);
    READ("bitmap", CreateBitmap(9, 4, 1, 1, NULL), bitmaps);
    READ("bitmap.section", CreateDIBSection(dc, &header, 0, &bits, NULL, 0), bitmaps);
    READ("colorspace", (HGDIOBJ)GetColorSpace(dc), spaces);
    READ("region", CreateRectRgn(0, 0, 3, 3), palettes);
    READ("dc", dc, palettes);

    DeleteObject(gone);
    READ("font.gone", gone, gone_sizes);
    for (i = 0; i < 6; i++) {
        made = CreateFontA(-9, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Null");
        words("null.size", &nulls[i], 1);
        ANSWER(" a", GetObjectA(made, nulls[i], NULL));
        ANSWER(" w", GetObjectW(made, nulls[i], NULL));
    }
    ANSWER("null", GetObjectW(NULL, 0, NULL));
    ANSWER("stray", GetObjectW((HGDIOBJ)0x1234, 0, NULL));
    ANSWER("null.a", GetObjectA(NULL, 0, NULL));
    ANSWER("stray.a", GetObjectA((HGDIOBJ)0x1234, 0, NULL));
    {
        static DWORD room[2];
        ANSWER("stray.buffer", GetObjectW((HGDIOBJ)0x1234, 8, room));
        ANSWER("null.buffer", GetObjectA(NULL, 8, room));
        ANSWER("region.buffer", GetObjectA(CreateRectRgn(0, 0, 1, 1), 8, room));
    }
    ExitProcess(42);
}
