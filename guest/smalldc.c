/*
 * FixBrushOrgEx・SetMapperFlags・GetAspectRatioFilterEx・CancelDC・Get/SetColorAdjustment・UpdateColors の答え。
 * DC は、ビットマップを選ばないメモリ DC と、32bit の面を選んだメモリ DC。引数は固定の場面。
 */
#include "answer.h"
#include "gdi.h"

typedef struct {
    WORD size;
    WORD flags;
    WORD illuminant;
    WORD red;
    WORD green;
    WORD blue;
    WORD black;
    WORD white;
    WORD contrast;
    WORD brightness;
    WORD colorfulness;
    WORD tint;
} COLORADJUSTMENT;

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT BOOL WINAPI FixBrushOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT DWORD WINAPI SetMapperFlags(HDC dc, DWORD flags);
IMPORT BOOL WINAPI GetAspectRatioFilterEx(HDC dc, SIZE *size);
IMPORT BOOL WINAPI CancelDC(HDC dc);
IMPORT BOOL WINAPI GetColorAdjustment(HDC dc, COLORADJUSTMENT *out);
IMPORT BOOL WINAPI SetColorAdjustment(HDC dc, const COLORADJUSTMENT *in);
IMPORT BOOL WINAPI UpdateColors(HDC dc);
IMPORT BOOL WINAPI GetBrushOrgEx(HDC dc, POINT *out);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT HGDIOBJ WINAPI GetStockObject(int index);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);
IMPORT HDC WINAPI GetDC(HWND window);

static BITMAPINFOHEADER header;

static void adjustment(const char *name, HDC dc) {
    DWORD got[7];
    int i;
    for (i = 0; i < 7; i++) {
        got[i] = 0x55555555u;
    }
    ANSWER(name, GetColorAdjustment(dc, (COLORADJUSTMENT *)got));
    words(" data", got, 7);
}

static void set(const char *name, HDC dc, COLORADJUSTMENT value) {
    ANSWER(name, SetColorAdjustment(dc, &value));
    adjustment(" now", dc);
}

static const COLORADJUSTMENT neutral = {24, 0, 0, 10000, 10000, 10000, 0, 10000, 0, 0, 0, 0};

/* 欄 field (WORD の番号) を value にして設定し、受けたかと読み戻しを書く。 */
static void edge(HDC dc, int field, WORD value) {
    COLORADJUSTMENT probed = neutral;
    ((WORD *)&probed)[field] = value;
    SetColorAdjustment(dc, &neutral);
    line("field", (DWORD)field);
    line(" value", value);
    set(" set", dc, probed);
}

static void edges(HDC dc) {
    static const WORD flags[] = {2, 3, 5, 6, 7, 8, 0xFFFF};
    static const WORD illuminants[] = {8, 9, 0xFFFF};
    static const WORD gammas[] = {0, 1, 2499, 2500, 65000, 65001, 0xFFFF};
    static const WORD blacks[] = {4000, 4001, 0xFFFF};
    static const WORD whites[] = {0, 5999, 6000, 10000, 10001};
    static const WORD levels[] = {100, 101, (WORD)-100, (WORD)-101};
    int i, field;
    for (i = 0; i < 7; i++) {
        edge(dc, 1, flags[i]);
    }
    for (i = 0; i < 3; i++) {
        edge(dc, 2, illuminants[i]);
    }
    for (field = 3; field <= 5; field++) {
        for (i = 0; i < 7; i++) {
            edge(dc, field, gammas[i]);
        }
    }
    for (i = 0; i < 3; i++) {
        edge(dc, 6, blacks[i]);
    }
    for (i = 0; i < 5; i++) {
        edge(dc, 7, whites[i]);
    }
    for (field = 8; field <= 11; field++) {
        for (i = 0; i < 4; i++) {
            edge(dc, field, levels[i]);
        }
    }
}

/* 欄ごとに 0 から 0xFFFF までの全部の値を試し、受ける・受けないが替わる値と、読み戻しが値と違う数を書く。 */
static void sweep(HDC dc) {
    int field;
    for (field = 0; field < 12; field++) {
        DWORD value, changed = 0;
        int before = -1;
        line("sweep", (DWORD)field);
        for (value = 0; value <= 0xFFFFu; value++) {
            COLORADJUSTMENT probed = neutral, read = neutral;
            int taken;
            ((WORD *)&probed)[field] = (WORD)value;
            SetColorAdjustment(dc, &neutral);
            taken = SetColorAdjustment(dc, &probed) != 0;
            if (taken != before) {
                line(taken ? " from.taken" : " from.refused", value);
                before = taken;
            }
            if (taken) {
                GetColorAdjustment(dc, &read);
                if (((WORD *)&read)[field] != (WORD)value) {
                    changed++;
                }
            }
        }
        line(" changed", changed);
    }
    SetColorAdjustment(dc, &neutral);
}

static void all(HDC dc) {
    POINT at;
    SIZE size;
    COLORADJUSTMENT good = {24, 1, 2, 20000, 15000, 30000, 100, 9000, 10, (WORD)-10, 20, (WORD)-20};
    COLORADJUSTMENT bad;

    ANSWER("origin.set", SetBrushOrgEx(dc, 3, 5, NULL));
    at.x = at.y = -9;
    ANSWER("fix", FixBrushOrgEx(dc, 1, 2, &at));
    words(" old", &at, 2);
    ANSWER("fix.null", FixBrushOrgEx(dc, 1, 2, NULL));
    ANSWER("origin.get", GetBrushOrgEx(dc, &at));
    words(" now", &at, 2);

    ANSWER("mapper.0", SetMapperFlags(dc, 0));
    ANSWER("mapper.1", SetMapperFlags(dc, 1));
    ANSWER("mapper.again", SetMapperFlags(dc, 1));
    ANSWER("mapper.2", SetMapperFlags(dc, 2));
    ANSWER("mapper.all", SetMapperFlags(dc, 0xFFFFFFFFu));
    ANSWER("mapper.high", SetMapperFlags(dc, 0x80000000u));
    ANSWER("mapper.3", SetMapperFlags(dc, 3));
    ANSWER("save", SaveDC(dc));
    ANSWER("mapper.saved", SetMapperFlags(dc, 0));
    ANSWER("restore", RestoreDC(dc, -1));
    ANSWER("mapper.restored", SetMapperFlags(dc, 0));

    size.cx = size.cy = -9;
    ANSWER("aspect", GetAspectRatioFilterEx(dc, &size));
    words(" size", &size, 2);
    SetMapperFlags(dc, 1);
    size.cx = size.cy = -9;
    ANSWER("aspect.filtered", GetAspectRatioFilterEx(dc, &size));
    words(" size", &size, 2);
    SetMapperFlags(dc, 0);
    ANSWER("aspect.null", GetAspectRatioFilterEx(dc, NULL));

    ANSWER("cancel", CancelDC(dc));
    ANSWER("colors", UpdateColors(dc));

    adjustment("adjust.first", dc);
    ANSWER("adjust.null.out", GetColorAdjustment(dc, NULL));
    ANSWER("adjust.null.in", SetColorAdjustment(dc, NULL));
    set("adjust.good", dc, good);
    bad = good;
    bad.size = 20;
    set("adjust.size", dc, bad);
    bad = good;
    bad.size = 28;
    set("adjust.size.large", dc, bad);
    bad = good;
    bad.flags = 4;
    set("adjust.flags", dc, bad);
    bad = good;
    bad.illuminant = 9;
    set("adjust.illuminant", dc, bad);
    bad = good;
    bad.red = 2499;
    set("adjust.gamma.low", dc, bad);
    bad = good;
    bad.blue = 65001;
    set("adjust.gamma.high", dc, bad);
    bad = good;
    bad.black = 4001;
    set("adjust.black", dc, bad);
    bad = good;
    bad.white = 5999;
    set("adjust.white", dc, bad);
    bad = good;
    bad.white = 10001;
    set("adjust.white.high", dc, bad);
    bad = good;
    bad.contrast = 101;
    set("adjust.contrast", dc, bad);
    bad = good;
    bad.tint = (WORD)-101;
    set("adjust.tint", dc, bad);
    ANSWER("save.adjust", SaveDC(dc));
    bad = good;
    bad.brightness = 33;
    set("adjust.saved", dc, bad);
    ANSWER("restore.adjust", RestoreDC(dc, -1));
    adjustment("adjust.restored", dc);
}

void entry(void) {
    HDC dc;
    LPVOID at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    put("== mono\r\n");
    all(dc);
    header.size = sizeof(BITMAPINFOHEADER);
    header.width = 4;
    header.height = -4;
    header.planes = 1;
    header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &header, 0, &at, NULL, 0));
    put("== dib32\r\n");
    all(dc);
    put("== edges\r\n");
    edges(dc);
    put("== sweep\r\n");
    sweep(dc);
    put("== screen\r\n");
    all(GetDC(NULL));
    put("== null\r\n");
    all(NULL);
    put("== brush\r\n");
    all((HDC)GetStockObject(0));
    ExitProcess(42);
}
