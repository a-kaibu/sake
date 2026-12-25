/* GdipMeasureCharacterRanges の、字の範囲の領域。行末の空白、折り返し、改行、そろえ方、切り取り、誤りを測る。 */
#include "gdiplus.h"
#include "gdipshow.h"

IMPORT DWORD WINAPI GdipMeasureCharacterRanges(GPOBJ graphics, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, int count, GPOBJ *regions);
IMPORT DWORD WINAPI GdipSetStringFormatMeasurableCharacterRanges(GPOBJ format, int count, const int *ranges);
IMPORT DWORD WINAPI GdipCreateRegion(GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteRegion(GPOBJ region);
IMPORT DWORD WINAPI GdipGetRegionBounds(GPOBJ region, GPOBJ graphics, REAL *bounds);

static GPOBJ gothic, prop;

static void rect_say(GPOBJ region) {
    REAL bounds[4] = {0, 0, 0, 0};
    int i;
    GdipGetRegionBounds(region, graphics, bounds);
    for (i = 0; i < 4; i++) {
        say(" ");
        say_hex(bounds[i]);
    }
}

/* 範囲を `ranges` (始めと数の組) にして、`count` 個の領域を測って書く。 */
static void run(const char *name, GPOBJ family, int size, const U16 *text, int length, const REAL *layout, DWORD flags, int align, int lalign, BOOL typo, const int *ranges, int nranges, int count) {
    GPOBJ font = NULL, format, regions[6];
    DWORD status;
    int i;
    format = new_format(typo, flags);
    GdipSetStringFormatAlign(format, align);
    GdipSetStringFormatLineAlign(format, lalign);
    status = GdipSetStringFormatMeasurableCharacterRanges(format, nranges, ranges);
    say(name);
    say(" set=");
    say_status(status);
    GdipCreateFont(family, part(size, 4), 0, PIXELS, &font);
    for (i = 0; i < 6; i++) {
        GdipCreateRegion(&regions[i]);
    }
    status = GdipMeasureCharacterRanges(graphics, text, length, font, layout, format, count, regions);
    /* Windows は、中の表を初めて作るか広げるときだけ、最後のエラーを 0 にする。いつ広げるかは答えでないので見ない。 */
    SetLastError(MARK);
    say(" m=");
    say_status(status);
    end_line();
    for (i = 0; i < count && i < 6; i++) {
        say(" ");
        say_dec((DWORD)i);
        rect_say(regions[i]);
        end_line();
    }
    for (i = 0; i < 6; i++) {
        GdipDeleteRegion(regions[i]);
    }
    GdipDeleteFont(font);
}

/* 始めと数の全ての組を一つずつ測る。 */
static void pairs(const char *name, GPOBJ family, const U16 *text, int n, const REAL *layout, DWORD flags) {
    int i, len;
    for (i = 0; i < n; i++) {
        for (len = 1; i + len <= n; len++) {
            int range[2];
            range[0] = i;
            range[1] = len;
            run(name, family, 256, text, -1, layout, flags, 0, 0, FALSE, range, 1, 1);
        }
    }
}

static REAL box(int v) { return part(v, 0); }

void entry(void) {
    static REAL wide[4], narrow[4], zero[4], zw[4], frac[4], tall[4];
    static const int one[] = {0, 3}, mid[] = {4, 3}, all[] = {0, 7}, empty[] = {2, 0}, space[] = {3, 1}, past[] = {5, 10}, neg[] = {-1, 3}, backs[] = {4, -2};
    static const int many[] = {0, 1, 1, 1, 2, 3, 0, 7}, lines[] = {0, 3, 1, 2, 3, 2, 0, 1}, edge[] = {6, 1, 7, 0, 7, 1, 0, 8};
    static const int texts[] = {0, 5, 2, 3, 5, 2, 6, 2};
    DWORD token;
    int size, k, la;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = show_start();
    gothic = named(u"MS Gothic");
    prop = named(u"MS PGothic");
    view(200, HEIGHT);
    canvas(ARGB, WHITE);
    wide[0] = box(10); wide[1] = box(20); wide[2] = box(160); wide[3] = box(60);
    narrow[0] = box(10); narrow[1] = box(5); narrow[2] = box(40); narrow[3] = box(90);
    zero[0] = box(10); zero[1] = box(20);
    zw[0] = box(10); zw[1] = box(20); zw[3] = box(60);
    frac[0] = part(165, 4); frac[1] = part(323, 4); frac[2] = part(1601, 4); frac[3] = box(50);
    tall[0] = box(10); tall[1] = box(20); tall[2] = box(160); tall[3] = box(10);

    run("one", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, one, 1, 1);
    run("edge", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, edge, 4, 4);
    run("mid", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, mid, 1, 1);
    run("all", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, all, 1, 1);
    run("empty", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, empty, 1, 1);
    run("space", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, space, 1, 1);
    run("past", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, past, 1, 1);
    run("neg", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, neg, 1, 1);
    run("back", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, backs, 1, 1);
    run("many", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, many, 4, 4);
    run("fewer", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, many, 4, 2);
    run("more", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, one, 1, 3);
    run("noranges", gothic, 256, u"abc def", -1, wide, 0, 0, 0, FALSE, one, 0, 1);
    run("len3", gothic, 256, u"abc def", 3, wide, 0, 0, 0, FALSE, all, 1, 1);
    run("len0", gothic, 256, u"abc def", 0, wide, 0, 0, 0, FALSE, all, 1, 1);
    run("zero", gothic, 256, u"abc def", -1, zero, 0, 0, 0, FALSE, all, 1, 1);
    run("zeronoclip", gothic, 256, u"abc def", -1, zero, NO_CLIP, 0, 0, FALSE, all, 1, 1);
    run("zerow", gothic, 256, u"abc def", -1, zw, 0, 0, 0, FALSE, all, 1, 1);
    run("tall", gothic, 256, u"abc def", -1, tall, 0, 0, 0, FALSE, all, 1, 1);
    run("frac", gothic, 256, u"abc def", -1, frac, 0, 0, 0, FALSE, lines, 4, 4);
    run("fracodd", gothic, 213, u"abc def", -1, frac, 0, 0, 0, FALSE, lines, 4, 4);
    run("center", gothic, 213, u"abc def", -1, wide, 0, 1, 1, FALSE, lines, 4, 4);
    run("far", gothic, 213, u"abc def", -1, wide, 0, 2, 2, FALSE, lines, 4, 4);
    run("typo", gothic, 213, u"abc def", -1, wide, 0, 0, 0, TRUE, lines, 4, 4);
    run("prop", prop, 320, u"Wave fit", -1, wide, 0, 0, 0, FALSE, many, 4, 4);
    run("proptypo", prop, 320, u"Wave fit", -1, wide, 0, 0, 0, TRUE, many, 4, 4);
    run("propfrac", prop, 289, u"Wave fit", -1, frac, 0, 1, 0, FALSE, lines, 4, 4);
    run("wrap", gothic, 256, u"abc def ghij", -1, narrow, 0, 0, 0, FALSE, texts, 4, 4);
    run("wrapc", gothic, 256, u"abc def ghij", -1, narrow, 0, 1, 1, FALSE, texts, 4, 4);
    run("wrapprop", prop, 289, u"abc def ghij", -1, narrow, 0, 2, 0, FALSE, texts, 4, 4);
    run("newline", gothic, 256, u"ab\ncdef", -1, wide, 0, 0, 0, FALSE, lines, 4, 4);
    run("newlinec", gothic, 213, u"ab\r\ncdefg\n\nh", -1, wide, 0, 1, 0, FALSE, texts, 4, 4);
    run("kanji", gothic, 256, u"\u65e5\u672c ab\u8a9e", -1, wide, 0, 0, 0, FALSE, lines, 4, 4);
    run("clipped", gothic, 256, u"abc def ghij klm", -1, narrow, 0x2000, 0, 0, FALSE, texts, 4, 4);
    run("nowrap", gothic, 256, u"abc def ghij klm", -1, narrow, NO_WRAP, 0, 0, FALSE, texts, 4, 4);
    run("tab", gothic, 256, u"a\tb", -1, wide, 0, 0, 0, FALSE, lines, 3, 3);
    run("kana", gothic, 256, u"\u3042a \u4e9c\u3002", -1, wide, NO_CLIP, 1, 0, FALSE, lines, 4, 4);
    pairs("trail", gothic, u"ab    ", 6, wide, 0);
    pairs("trailnc", gothic, u"ab    ", 6, wide, NO_CLIP);
    pairs("trailmeasure", gothic, u"ab   ", 5, wide, 0x800);
    pairs("crlf", gothic, u"ab \r\ncd\n", 8, wide, 0);
    pairs("wrapsp", gothic, u"ab   cd", 7, narrow, 0);
    pairs("lead", gothic, u"  ab  ", 6, wide, 0);
    pairs("spaces", gothic, u"     ", 5, wide, 0);
    /* 大きさと行のそろえ方と位置。 */
    for (size = 160; size <= 640; size += 39) {
        for (la = 0; la < 3; la++) {
            run("height", gothic, size, u"ab", -1, wide, 0, 0, la, FALSE, one + 0, 0, 0);
            run("height", prop, size, u"ab", -1, wide, 0, la, la, FALSE, lines, 1, 1);
        }
    }
    for (k = 0; k < 16; k += 3) {
        frac[0] = part(160 + k, 4);
        frac[1] = part(320 + k, 4);
        for (la = 0; la < 3; la++) {
            run("shift", gothic, 213, u"ab", -1, frac, 0, la, la, FALSE, lines, 1, 1);
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
