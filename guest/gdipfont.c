/*
 * GDI+ のフォント (GpFont) と、機械の書体 (MS ゴシックの三つの面) の族の関数の格子。
 *
 * 大きさ・書式・単位の番号、描く先の単位と倍率ごとの高さと LOGFONT、LOGFONT からのフォントを書く。
 */
#include "gdiplus.h"
#include "gdi.h"
#include "gdipfam.h"

IMPORT DWORD WINAPI GdipCreateFontFromLogfontA(HDC dc, const void *logfont, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFontFromLogfontW(HDC dc, const void *logfont, GPOBJ *made);

static const U16 GOTHIC[] = u"MS Gothic";
static const U16 GOTHIC_JAPANESE[] = {0xff2d, 0xff33, 0x20, 0x30b4, 0x30b7, 0x30c3, 0x30af, 0};

/* 機械の族を一度使っておく。初めて使うときに最後のエラーが変わるかは、機械の書体の控えの有無で決まる。 */
static void warm(GPOBJ family) {
    GPOBJ font = NULL;
    REAL height;
    U16 em;
    GdipGetEmHeight(family, 0, &em);
    GdipCreateFont(family, ONE, 0, 2, &font);
    GdipGetFontHeightGivenDPI(font, ONE, &height);
    GdipDeleteFont(font);
    SetLastError(MARK);
}

static void nulls(GPOBJ family) {
    GPOBJ made = (GPOBJ)UNSET;
    GPOBJ font = NULL;
    REAL real = UNSET;
    int value = -7;
    say_made("null.family", GdipCreateFont(NULL, ONE, 0, 2, &made), &made);
    refused("null.out", GdipCreateFont(family, ONE, 0, 2, NULL));
    say_made("null.clone", GdipCloneFont(NULL, &made), &made);
    refused("null.delete", GdipDeleteFont(NULL));
    refused("null.getfamily", GdipGetFamily(NULL, &made));
    refused("null.style", GdipGetFontStyle(NULL, &value));
    refused("null.size", GdipGetFontSize(NULL, &real));
    refused("null.unit", GdipGetFontUnit(NULL, &value));
    refused("null.height", GdipGetFontHeight(NULL, NULL, &real));
    refused("null.dpi", GdipGetFontHeightGivenDPI(NULL, ONE, &real));
    refused("null.logw", GdipGetLogFontW(NULL, NULL, &real));
    refused("null.loga", GdipGetLogFontA(NULL, NULL, &real));
    GdipCreateFont(family, 0x41345678, 5, 0, &font);
    refused("out.clone", GdipCloneFont(font, NULL));
    refused("out.family", GdipGetFamily(font, NULL));
    refused("out.style", GdipGetFontStyle(font, NULL));
    refused("out.size", GdipGetFontSize(font, NULL));
    refused("out.unit", GdipGetFontUnit(font, NULL));
    refused("out.height", GdipGetFontHeight(font, NULL, NULL));
    refused("out.dpi", GdipGetFontHeightGivenDPI(font, ONE, NULL));
    refused("out.logw", GdipGetLogFontW(font, NULL, NULL));
    refused("nowhere.logw", GdipGetLogFontW(font, NULL, &real));
    refused("nowhere.loga", GdipGetLogFontA(font, NULL, &real));
    say_value("nowhere.height", GdipGetFontHeight(font, NULL, &real), &real);
    made = (GPOBJ)UNSET;
    say_made("clone", GdipCloneFont(font, &made), &made);
    say_same("clone.same", made, font);
    refused("font.delete", GdipDeleteFont(font));
    say_font("clone.font", made, family);
    refused("clone.delete", GdipDeleteFont(made));
}

static void sizes(GPOBJ family, GPOBJ graphics) {
    static const REAL SIZES[] = {
        0x41400000, 0, 0x80000000, 0xbf800000, 0x7fc00000, 0x7f800000, 0x00000001, 0x3dcccccd, 0x3effffff, 0x3f000000, 0x3f000001, 0x3fc00000,
        0x40200000, 0x41345678, 0x47c35000, 0x4b000001, 0x4effffff, 0x4f000000, 0x7f7fffff,
    };
    DWORD i;
    int k;
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        for (k = 2; k < 4; k++) {
            GPOBJ font = (GPOBJ)UNSET;
            DWORD status = GdipCreateFont(family, SIZES[i], (int)i, k, &font);
            say_hex(SIZES[i]);
            say_made(" size", status, &font);
            if (status == 0) {
                say_font(" font", font, family);
                say_logfont(" log", font, graphics);
                GdipDeleteFont(font);
            }
        }
    }
    for (k = -1; k < 9; k++) {
        GPOBJ font = (GPOBJ)UNSET;
        DWORD status = GdipCreateFont(family, 0x41345678, k, k, &font);
        say_hex((DWORD)k);
        say_made(" unit", status, &font);
        if (status == 0) {
            say_font(" font", font, family);
            GdipDeleteFont(font);
        }
    }
}

/* フォントの単位、描く先の単位と倍率ごとの高さ。 */
static void heights(GPOBJ family) {
    static const REAL SCALES[4] = {ONE, 0x40000000, 0x3f400000, 0x3dcccccd};
    static const REAL SIZES[2] = {0x41345678, 0x42123457};
    GPOBJ image;
    GPOBJ graphics = new_canvas(&image);
    int unit;
    int page;
    int k;
    for (unit = 0; unit < 7; unit++) {
        GPOBJ font = NULL;
        if (unit == 1) {
            continue;
        }
        GdipCreateFont(family, SIZES[unit & 1], unit, unit, &font);
        for (page = 1; page < 7; page++) {
            for (k = 0; k < 4; k++) {
                REAL height = UNSET;
                DWORD log[23];
                GdipSetPageUnit(graphics, page);
                GdipSetPageScale(graphics, SCALES[k]);
                say_dec((DWORD)unit);
                say(" ");
                say_dec((DWORD)page);
                say(" ");
                say_dec((DWORD)k);
                say("=");
                say_status(GdipGetFontHeight(font, graphics, &height));
                say_words(&height, 1);
                say(" ");
                say_status(GdipGetLogFontW(font, graphics, log));
                say_words(log, 1);
                end_line();
            }
        }
        GdipDeleteFont(font);
    }
    GdipDeleteGraphics(graphics);
    GdipDisposeImage(image);
}

static void installed(void) {
    static const U16 *const NAMES[5] = {GOTHIC, u"ms gothic", GOTHIC_JAPANESE, u"MS PGothic", u"MS UI Gothic"};
    static const DWORD LANGUAGES[6] = {0, 0x409, 0x411, 0x11, 0x811, 0x407};
    GPOBJ image;
    GPOBJ graphics = new_canvas(&image);
    GPOBJ collection = (GPOBJ)UNSET;
    GPOBJ again = (GPOBJ)UNSET;
    GPOBJ first = NULL;
    GPOBJ family;
    GPOBJ font;
    DWORD i;
    DWORD k;
    say_made("installed", GdipNewInstalledFontCollection(&collection), &collection);
    say_made("installed.again", GdipNewInstalledFontCollection(&again), &again);
    say_same("installed.same", again, collection);
    GdipCreateFontFamilyFromName(GOTHIC, collection, &first);
    for (i = 0; i < 5; i++) {
        family = (GPOBJ)UNSET;
        say_made("face", GdipCreateFontFamilyFromName(NAMES[i], NULL, &family), &family);
        say_same("face.first", family, first);
        for (k = 0; k < 6; k++) {
            say_name("name", family, LANGUAGES[k]);
        }
        warm(family);
        say_cells("cells", family, (int)i);
        font = NULL;
        GdipCreateFont(family, 0x41345678, (int)i, 3, &font);
        say_font("font", font, family);
        say_logfont("log", font, graphics);
        GdipDeleteFont(font);
    }
    for (i = 0; i < 4; i++) {
        refused("face.delete", GdipDeleteFontFamily(first));
    }
    say_cells("cells", first, 0);
    GdipDeleteGraphics(graphics);
    GdipDisposeImage(image);
}

/* LOGFONT (`wide` なら W、他は A) からのフォント。 */
static void from_logfont(HDC dc, DWORD *log, const char *name, BOOL wide) {
    GPOBJ font = (GPOBJ)UNSET;
    GPOBJ family = NULL;
    DWORD k;
    DWORD status;
    for (k = 7; k < 23; k++) {
        log[k] = 0;
    }
    for (k = 0; name[k] != 0; k++) {
        if (wide) {
            ((U16 *)(log + 7))[k] = (U16)(unsigned char)name[k];
        } else {
            ((char *)(log + 7))[k] = name[k];
        }
    }
    status = wide ? GdipCreateFontFromLogfontW(dc, log, &font) : GdipCreateFontFromLogfontA(dc, log, &font);
    say_words(log, 7);
    say_made(wide ? " w" : " a", status, &font);
    if (status == 0) {
        GdipGetFamily(font, &family);
        say_font(" font", font, family);
        say_name(" name", family, 0x409);
        GdipDeleteFont(font);
    }
}

static void logfonts(void) {
    static const DWORD HEIGHTS[] = {0, 1, 2, 3, 12, 0x8000, 0xffff7fff, 0xfffffffe, 0xfffffffd, 0xfffffff4, 100, 0xffffff9c, 1000, 0xffff0001, 0x7fffffff, 0x80000000, 0x10000};
    static const DWORD WEIGHTS[] = {0, 1, 100, 400, 500, 550, 551, 600, 700, 900, 1000, 0xffffffff, 0x80000000};
    static const DWORD BYTES[] = {0x80000001, 0x80000100, 0x80010000, 0x80ffffff, 0x80000000};
    static const char *const NAMES[4] = {"MS Gothic", "@MS Gothic", "ms pgothic", "MS UI Gothic"};
    HDC dc = CreateCompatibleDC(NULL);
    DWORD log[23];
    GPOBJ made = (GPOBJ)UNSET;
    DWORD i;
    for (i = 0; i < 23; i++) {
        log[i] = 0;
    }
    SetLastError(MARK);
    log[5] = 0x80000000;
    for (i = 0; i < sizeof HEIGHTS / sizeof HEIGHTS[0]; i++) {
        log[0] = HEIGHTS[i];
        from_logfont(dc, log, NAMES[i % 4], (i & 1) != 0);
        from_logfont(dc, log, NAMES[0], (i & 1) == 0);
    }
    log[0] = 20;
    for (i = 0; i < sizeof WEIGHTS / sizeof WEIGHTS[0]; i++) {
        log[4] = WEIGHTS[i];
        from_logfont(dc, log, NAMES[0], FALSE);
    }
    log[4] = 700;
    for (i = 0; i < sizeof BYTES / sizeof BYTES[0]; i++) {
        log[1] = i * 3;
        log[2] = i * 100;
        log[5] = BYTES[i];
        from_logfont(dc, log, NAMES[0], TRUE);
    }
    from_logfont(NULL, log, NAMES[0], FALSE);
    from_logfont((HDC)0x1234, log, NAMES[0], FALSE);
    from_logfont((HDC)0x1234, log, NAMES[0], TRUE);
    say_made("nolog.w", GdipCreateFontFromLogfontW(dc, NULL, &made), &made);
    say_made("nolog.a", GdipCreateFontFromLogfontA(dc, NULL, &made), &made);
    refused("noout", GdipCreateFontFromLogfontA(NULL, log, NULL));
    DeleteDC(dc);
}

void entry(void) {
    GPOBJ family = NULL;
    GPOBJ image;
    GPOBJ graphics;
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    GdipCreateFontFamilyFromName(GOTHIC, NULL, &family);
    warm(family);
    nulls(family);
    graphics = new_canvas(&image);
    sizes(family, graphics);
    GdipDeleteGraphics(graphics);
    GdipDisposeImage(image);
    gp_flush();
    heights(family);
    installed();
    gp_flush();
    logfonts();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
