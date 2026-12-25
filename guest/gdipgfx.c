/*
 * GDI+ の描く先 (GpGraphics) を作る・消す関数と、描き方の設定の読み書き、描く先を通した領域の問い合わせを測る。
 *
 * 絵からは色の並びごと、DC からは種類ごとに作る。設定は番号の範囲の外まで書き、書いた後の値を読み戻す。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdi.h"

IMPORT DWORD WINAPI GdipCreateFromHDC(HDC dc, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFromHWND(void *window, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ graphics);
IMPORT DWORD WINAPI GdipFlush(GPOBJ graphics, int intention);
IMPORT DWORD WINAPI GdipSetRenderingOrigin(GPOBJ graphics, int x, int y);
IMPORT DWORD WINAPI GdipGetRenderingOrigin(GPOBJ graphics, int *x, int *y);
IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetCompositingQuality(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetInterpolationMode(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetSmoothingMode(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetTextRenderingHint(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetPageUnit(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ graphics, REAL scale);
IMPORT DWORD WINAPI GdipGetPageScale(GPOBJ graphics, REAL *scale);
IMPORT DWORD WINAPI GdipCreateRegion(GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateRegionRect(const REAL *rect, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteRegion(GPOBJ region);
IMPORT DWORD WINAPI GdipIsEmptyRegion(GPOBJ region, GPOBJ graphics, BOOL *empty);
IMPORT DWORD WINAPI GdipGetRegionBounds(GPOBJ region, GPOBJ graphics, REAL *rect);
IMPORT DWORD WINAPI GdipGetRegionBoundsI(GPOBJ region, GPOBJ graphics, int *rect);
IMPORT DWORD WINAPI GdipCreateBitmapFromGraphics(int width, int height, GPOBJ graphics, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);

typedef DWORD(WINAPI *SETTER)(GPOBJ graphics, int value);
typedef DWORD(WINAPI *GETTER)(GPOBJ graphics, int *value);
typedef struct {
    const char *name;
    SETTER set;
    GETTER get;
} SETTING;

static const SETTING SETTINGS[5] = {
    {"composite", GdipSetCompositingQuality, GdipGetCompositingQuality},
    {"interpolate", GdipSetInterpolationMode, GdipGetInterpolationMode},
    {"smooth", GdipSetSmoothingMode, GdipGetSmoothingMode},
    {"hint", GdipSetTextRenderingHint, GdipGetTextRenderingHint},
    {"unit", GdipSetPageUnit, GdipGetPageUnit},
};

/* 出力先が触られていないか、NULL か、ポインタか。 */
static void made(const char *name, DWORD status, GPOBJ got) {
    say(name);
    say("=");
    say_status(status);
    say(got == (GPOBJ)UNSET ? " unset" : got == NULL ? " null" : " made");
    end_line();
}

/* 描く先の全ての設定。 */
static void state(const char *name, GPOBJ graphics) {
    DWORD i;
    int pair[2] = {(int)UNSET, (int)UNSET};
    REAL scale = UNSET;
    say(name);
    say("=");
    for (i = 0; i < 5; i++) {
        int value = (int)UNSET;
        say(" ");
        say_status(SETTINGS[i].get(graphics, &value));
        say_words((const DWORD *)&value, 1);
    }
    say(" ");
    say_status(GdipGetPageScale(graphics, &scale));
    say_words(&scale, 1);
    say(" ");
    say_status(GdipGetRenderingOrigin(graphics, &pair[0], &pair[1]));
    say_words((const DWORD *)pair, 2);
    end_line();
}

static void settings(GPOBJ graphics) {
    static const REAL SCALES[22] = {
        0x00000000u, 0x80000000u, 0x3f800000u, 0xbf800000u, 0x3f000000u, 0x00000001u, 0x7f7fffffu,
        0x7f800000u, 0x7fc00000u, 0x40000000u, 0x4e6e6b28u, 0x4e6e6b29u, 0x30895f41u, 0x501502f9u,
        0x3089705du, 0x3089705eu, 0x3089705fu, 0x30897060u, 0x30897061u, 0xffc00001u, 0xff800000u, 0x7f800001u,
    };
    DWORD i;
    int value;
    for (i = 0; i < 5; i++) {
        for (value = -2; value < 12; value++) {
            int got = (int)UNSET;
            say(SETTINGS[i].name);
            say_words((const DWORD *)&value, 1);
            say("=");
            say_status(SETTINGS[i].set(graphics, value));
            SETTINGS[i].get(graphics, &got);
            say_words((const DWORD *)&got, 1);
            end_line();
        }
        SETTINGS[i].set(graphics, 2);
        say(SETTINGS[i].name);
        refused(".null", SETTINGS[i].set(NULL, 1));
        refused("wrong", SETTINGS[i].set(NULL, 99));
        refused("get_null", SETTINGS[i].get(NULL, &value));
    }
    for (i = 0; i < 22; i++) {
        REAL got = UNSET;
        say("scale");
        say_words(&SCALES[i], 1);
        say("=");
        say_status(GdipSetPageScale(graphics, SCALES[i]));
        GdipGetPageScale(graphics, &got);
        say_words(&got, 1);
        end_line();
    }
    GdipSetPageScale(graphics, ONE);
    say("scale.null=");
    say_status(GdipSetPageScale(NULL, ONE));
    end_line();
    say("origin=");
    say_status(GdipSetRenderingOrigin(graphics, -5, 0x7fffffff));
    say_status(GdipSetRenderingOrigin(NULL, 1, 1));
    end_line();
    for (value = -1; value < 4; value++) {
        say("flush");
        say_words((const DWORD *)&value, 1);
        say("=");
        say_status(GdipFlush(graphics, value));
        end_line();
    }
    refused("flush.null", GdipFlush(NULL, 0));
}

/* 領域の答え。 */
static void region(const char *name, GPOBJ held, GPOBJ graphics) {
    REAL rect[4] = {UNSET, UNSET, UNSET, UNSET};
    int whole[4] = {(int)UNSET, (int)UNSET, (int)UNSET, (int)UNSET};
    BOOL empty = (BOOL)UNSET;
    say(name);
    say("=");
    say_status(GdipIsEmptyRegion(held, graphics, &empty));
    say_words((const DWORD *)&empty, 1);
    say(" ");
    say_status(GdipGetRegionBounds(held, graphics, rect));
    say_words(rect, 4);
    say(" ");
    say_status(GdipGetRegionBoundsI(held, graphics, whole));
    say_words((const DWORD *)whole, 4);
    end_line();
}

/* 画素の境の近くの小さな長方形が空かどうかを、単位と倍率ごとに 32 個ずつの並びで。 */
static void edges(GPOBJ graphics) {
    DWORD u, k, i;
    for (u = 1; u < 7; u++) {
        for (k = 0; k < 24; k++) {
            REAL scale = random_real(124, 130) & 0x7fffffffu;
            DWORD bits = 0;
            GdipSetPageUnit(graphics, (int)u);
            GdipSetPageScale(graphics, scale);
            for (i = 0; i < 32; i++) {
                REAL rect[4];
                GPOBJ held = NULL;
                BOOL empty = FALSE;
                rect[0] = random_real(118, 128);
                rect[1] = random_real(118, 128);
                rect[2] = random_real(120, 127) & 0x7fffffffu;
                rect[3] = 0x42000000u;
                GdipCreateRegionRect(rect, &held);
                GdipIsEmptyRegion(held, graphics, &empty);
                bits = (bits << 1) | (empty ? 1u : 0u);
                GdipDeleteRegion(held);
            }
            say("edges ");
            say_dec(u);
            say_words(&scale, 1);
            say_words(&bits, 1);
            end_line();
        }
    }
}

static void regions(GPOBJ graphics) {
    static const REAL RECTS[26][4] = {
        {0, 0, 0x41200000u, 0x41200000u},
        {0x3f800000u, 0x40000000u, 0x40400000u, 0x40800000u},
        {0x3e800000u, 0x3f000000u, 0x3f000000u, 0x3f400000u},
        {0x3e800000u, 0x3e800000u, 0x3e800000u, 0x3e800000u},
        {0x3f000000u, 0x3f000000u, 0x3f800000u, 0x3f800000u},
        {0x3f000001u, 0x3effffffu, 0x3f800000u, 0x3f800000u},
        {0xbf000000u, 0xbfc00000u, 0x40200000u, 0x40600000u},
        {0x41200000u, 0x41200000u, 0xc0a00000u, 0xc0a00000u},
        {0x41200000u, 0x41200000u, 0xc0a00000u, 0x40a00000u},
        {0, 0, 0, 0x41200000u},
        {0, 0, 0x41200000u, 0},
        {0, 0, 0x3d800000u, 0x3d800000u},
        {0, 0, 0x3d000000u, 0x3d000000u},
        {0x3d800000u, 0x3d800000u, 0x3d800000u, 0x3d800000u},
        {0xca800000u, 0xca800000u, 0x4b000000u, 0x4b000000u},
        {0xca800001u, 0xca800001u, 0x4b000001u, 0x4b000001u},
        {0xcb000000u, 0xcb000000u, 0x4b800000u, 0x4b800000u},
        {0x4a800000u, 0, 0x41200000u, 0x41200000u},
        {0x4e800000u, 0, 0x41200000u, 0x41200000u},
        {0x501502f9u, 0, 0x41200000u, 0x41200000u},
        {0, 0, 0x501502f9u, 0x501502f9u},
        {0x7fc00000u, 0, 0x41200000u, 0x41200000u},
        {0, 0, 0x7fc00000u, 0x41200000u},
        {0, 0, 0x7f800000u, 0x7f800000u},
        {0x41233333u, 0xc1a40000u, 0x42f6e979u, 0x41b1999au},
        {0x3f7ffff0u, 0x3f7ff000u, 0x3f800000u, 0x3f800000u},
    };
    static const int UNITS[6] = {1, 2, 3, 4, 5, 6};
    static const REAL SCALES[3] = {ONE, 0x40200000u, 0x3dcccccdu};
    DWORD i, u, s;
    GPOBJ held = NULL;
    GdipCreateRegion(&held);
    region("everything", held, graphics);
    for (u = 0; u < 6; u++) {
        for (s = 0; s < 3; s++) {
            GdipSetPageUnit(graphics, UNITS[u]);
            GdipSetPageScale(graphics, SCALES[s]);
            say_words((const DWORD *)&UNITS[u], 1);
            say_words(&SCALES[s], 1);
            region(" everything", held, graphics);
            for (i = 0; i < 26; i++) {
                GPOBJ rect = NULL;
                GdipCreateRegionRect(RECTS[i], &rect);
                region("rect", rect, graphics);
                GdipDeleteRegion(rect);
            }
        }
    }
    edges(graphics);
    GdipSetPageUnit(graphics, 2);
    GdipSetPageScale(graphics, ONE);
    region("null.region", NULL, graphics);
    region("null.graphics", held, NULL);
    GdipDeleteRegion(held);
}

static void from_images(void) {
    DWORD i;
    for (i = 0; i < FORMATS; i++) {
        GPOBJ image = new_bitmap(5, 4, FORMAT[i]), graphics = (GPOBJ)UNSET;
        DWORD status = GdipGetImageGraphicsContext(image, &graphics);
        say_words(&FORMAT[i], 1);
        made(" image", status, graphics);
        if (graphics != NULL && graphics != (GPOBJ)UNSET) {
            state("state", graphics);
            refused("delete", GdipDeleteGraphics(graphics));
        }
        GdipDisposeImage(image);
    }
}

/* GDI+ が画素を持てない並びの、呼び元の画素の絵。 */
static void odd_images(void) {
    static const DWORD ODD[3] = {0x0000200fu, 0x00000000u, 0x0034400eu};
    static PIXEL_BYTE given[64];
    DWORD i;
    for (i = 0; i < 3; i++) {
        GPOBJ image = NULL, graphics = (GPOBJ)UNSET;
        DWORD status = GdipCreateBitmapFromScan0(2, 2, 16, ODD[i], given, &image);
        say_words(&ODD[i], 1);
        made(" given", status, image);
        if (status == 0 && image != NULL) {
            status = GdipGetImageGraphicsContext(image, &graphics);
            made("odd", status, graphics);
            GdipDisposeImage(image);
        }
    }
}

static void busy(void) {
    BITMAPDATA data;
    GPOBJ image = new_bitmap(5, 4, ARGB), first = NULL, second = (GPOBJ)UNSET, copy = NULL;
    DWORD status;
    GdipBitmapLockBits(image, NULL, 1, ARGB, &data);
    status = GdipGetImageGraphicsContext(image, &second);
    made("locked", status, second);
    if (status == 0) {
        GdipDeleteGraphics(second);
    }
    GdipBitmapUnlockBits(image, &data);
    status = GdipGetImageGraphicsContext(image, &first);
    made("first", status, first);
    second = (GPOBJ)UNSET;
    status = GdipGetImageGraphicsContext(image, &second);
    made("second", status, second);
    if (status == 0) {
        GdipSetPageUnit(first, 3);
        state("first.state", first);
        state("second.state", second);
        GdipDeleteGraphics(second);
    }
    refused("lock", GdipBitmapLockBits(image, NULL, 1, ARGB, &data));
    refused("unlock", GdipBitmapUnlockBits(image, &data));
    status = GdipCloneImage(image, &copy);
    made("clone", status, copy);
    GdipDisposeImage(copy);
    GdipDeleteGraphics(first);
    GdipDisposeImage(image);
}

static void bitmaps(GPOBJ graphics) {
    static const int SIZES[8][2] = {{1, 1}, {7, 3}, {0, 1}, {1, 0}, {-1, 5}, {5, -1}, {-3, -3}, {0x10000, 0x10000}};
    DWORD i;
    for (i = 0; i < 8; i++) {
        GPOBJ image = (GPOBJ)UNSET;
        DWORD format = UNSET, status = GdipCreateBitmapFromGraphics(SIZES[i][0], SIZES[i][1], graphics, &image);
        say("bitmap");
        say_words((const DWORD *)SIZES[i], 2);
        made("", status, image);
        if (status == 0) {
            GdipGetImagePixelFormat(image, &format);
            say("format");
            say_words(&format, 1);
            GdipBitmapGetPixel(image, 0, 0, &format);
            say_words(&format, 1);
            end_line();
            GdipDisposeImage(image);
        }
    }
    {
        GPOBJ image = (GPOBJ)UNSET;
        DWORD status = GdipCreateBitmapFromGraphics(1, 1, NULL, &image);
        made("bitmap.null", status, image);
        refused("bitmap.null_out", GdipCreateBitmapFromGraphics(1, 1, graphics, NULL));
    }
}

static void creations(const char *when, GPOBJ image) {
    GPOBJ graphics = (GPOBJ)UNSET;
    HDC dc = CreateCompatibleDC(NULL);
    DWORD status;
    SetLastError(MARK);
    say(when);
    status = GdipCreateFromHDC(NULL, &graphics);
    made(".dc_null", status, graphics);
    graphics = (GPOBJ)UNSET;
    say(when);
    status = GdipCreateFromHDC(dc, &graphics);
    made(".dc", status, graphics);
    if (status == 0) {
        state("dc.state", graphics);
        refused("dc.delete", GdipDeleteGraphics(graphics));
    }
    graphics = (GPOBJ)UNSET;
    say(when);
    status = GdipCreateFromHDC((HDC)0x1234, &graphics);
    made(".dc_wrong", status, graphics);
    graphics = (GPOBJ)UNSET;
    say(when);
    status = GdipCreateFromHDC((HDC)GetStockObject(WHITE_BRUSH), &graphics);
    made(".dc_brush", status, graphics);
    say(when);
    refused(".dc_null_out", GdipCreateFromHDC(dc, NULL));
    graphics = (GPOBJ)UNSET;
    say(when);
    status = GdipCreateFromHWND(NULL, &graphics);
    made(".window_null", status, graphics);
    if (status == 0) {
        state("window.state", graphics);
        refused("window.delete", GdipDeleteGraphics(graphics));
    }
    graphics = (GPOBJ)UNSET;
    say(when);
    status = GdipCreateFromHWND((void *)0x1234, &graphics);
    made(".window_wrong", status, graphics);
    say(when);
    refused(".window_null_out", GdipCreateFromHWND(NULL, NULL));
    graphics = (GPOBJ)UNSET;
    say(when);
    status = GdipGetImageGraphicsContext(NULL, &graphics);
    made(".image_null", status, graphics);
    if (image != NULL) {
        say(when);
        refused(".image_null_out", GdipGetImageGraphicsContext(image, NULL));
    }
    DeleteDC(dc);
    SetLastError(MARK);
}

void entry(void) {
    DWORD token;
    GPOBJ image, graphics = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    creations("stopped", NULL);
    token = gp_start();
    image = new_bitmap(40, 30, PARGB);
    creations("started", image);
    refused("delete.null", GdipDeleteGraphics(NULL));
    from_images();
    odd_images();
    busy();
    GdipGetImageGraphicsContext(image, &graphics);
    settings(graphics);
    regions(graphics);
    bitmaps(graphics);
    GdipDeleteGraphics(graphics);
    GdipDisposeImage(image);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
