/*
 * x64 の uxtheme の描画のバッファとテーマの問い。HDC と RGBQUAD の書き戻し先は 8 バイトで、BP_PAINTPARAMS は 24 バイトになる。
 * 32 ビットの規則は guest/bufpaint.c が問う。
 */
#include "row.h"

typedef void *HANDLE_;
typedef struct {
    long left, top, right, bottom;
} AREA_;
typedef struct {
    unsigned char op, flags, alpha, format;
} BLEND;
typedef struct {
    DWORD size, flags;
    const AREA_ *exclude;
    const BLEND *blend;
} PARAMS;
typedef struct {
    DWORD size;
    long width, height;
    unsigned short planes, bits;
    DWORD compression, image;
    long xpels, ypels;
    DWORD used, important;
} HEADER;

typedef int(WINAPI *Contrast)(int cache);
typedef const char *LPCSTR;
IMPORT void *WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(void *module, const char *name);
IMPORT int WINAPI IsAppThemed(void);
IMPORT int WINAPI IsThemeActive(void);
IMPORT DWORD WINAPI GetThemeAppProperties(void);
IMPORT long WINAPI BufferedPaintInit(void);
IMPORT long WINAPI BufferedPaintUnInit(void);
IMPORT HANDLE_ WINAPI BeginBufferedPaint(HANDLE_ target, const AREA_ *area, int format, const PARAMS *params, HANDLE_ *dc);
IMPORT long WINAPI EndBufferedPaint(HANDLE_ paint, int update);
IMPORT HANDLE_ WINAPI GetBufferedPaintDC(HANDLE_ paint);
IMPORT HANDLE_ WINAPI GetBufferedPaintTargetDC(HANDLE_ paint);
IMPORT long WINAPI GetBufferedPaintTargetRect(HANDLE_ paint, AREA_ *area);
IMPORT long WINAPI GetBufferedPaintBits(HANDLE_ paint, DWORD **bits, int *row);
IMPORT long WINAPI BufferedPaintClear(HANDLE_ paint, const AREA_ *area);
IMPORT long WINAPI BufferedPaintSetAlpha(HANDLE_ paint, const AREA_ *area, unsigned char alpha);
IMPORT HANDLE_ WINAPI CreateCompatibleDC(HANDLE_ dc);
IMPORT HANDLE_ WINAPI CreateDIBSection(HANDLE_ dc, const HEADER *info, unsigned usage, void **bits, HANDLE_ section, DWORD offset);
IMPORT HANDLE_ WINAPI SelectObject(HANDLE_ dc, HANDLE_ object);

#define WIDTH 8
#define HEIGHT 4

static void answer(const char *name, DWORD value) {
    add_text(name);
    add('=');
    add_number(value);
    add(' ');
}

/* 呼び出しの前に最後のエラーへ印を置き、答えと最後のエラーを書く。 */
#define ASK(name, call)                \
    do {                               \
        DWORD value_;                  \
        SetLastError(MARK);            \
        value_ = (DWORD)(call);        \
        add_error(GetLastError());     \
        answer(name, value_);          \
        finish();                      \
    } while (0)

static void pixels(const DWORD *bits) {
    int i;
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        add_hex(bits[i], 8);
        add(' ');
    }
    finish();
}

static void paint(HANDLE_ target, const DWORD *bits, int format, const PARAMS *params) {
    static const AREA_ area = {1, 1, 7, 3};
    static const AREA_ one = {0, 0, 2, 1};
    HANDLE_ dc = (HANDLE_)(long long)-1;
    HANDLE_ buffer;
    DWORD *lent = (DWORD *)(long long)-1;
    AREA_ got;
    int row = -1;
    SetLastError(MARK);
    buffer = BeginBufferedPaint(target, &area, format, params, &dc);
    add_error(GetLastError());
    answer("begin", buffer != 0);
    answer("dc", dc != 0);
    finish();
    if (buffer == 0) {
        return;
    }
    answer("same", GetBufferedPaintDC(buffer) == dc);
    answer("target", GetBufferedPaintTargetDC(buffer) == target);
    finish();
    ASK("rect", GetBufferedPaintTargetRect(buffer, &got));
    answer("left", (DWORD)got.left);
    answer("bottom", (DWORD)got.bottom);
    finish();
    ASK("bits", GetBufferedPaintBits(buffer, &lent, &row));
    answer("lent", lent != 0);
    answer("row", (DWORD)row);
    finish();
    ASK("clear", BufferedPaintClear(buffer, 0));
    ASK("alpha", BufferedPaintSetAlpha(buffer, &one, 0x7f));
    if (lent != 0) {
        answer("first", lent[0]);
        finish();
    }
    ASK("end", EndBufferedPaint(buffer, 1));
    pixels(bits);
}

void entry(void) {
    static const HEADER header = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0};
    static const AREA_ exclude = {3, 1, 5, 3};
    static const BLEND blend = {0, 0, 0x80, 0};
    static PARAMS params;
    DWORD *bits = 0;
    HANDLE_ target;
    int format, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ASK("IsAppThemed", IsAppThemed());
    ASK("IsThemeActive", IsThemeActive());
    ASK("GetThemeAppProperties", GetThemeAppProperties());
    ASK("contrast", ((Contrast)GetProcAddress(LoadLibraryA("uxtheme.dll"), (LPCSTR)106))(0));
    ASK("uninit", BufferedPaintUnInit());
    ASK("init", BufferedPaintInit());
    target = CreateCompatibleDC(0);
    SelectObject(target, CreateDIBSection(target, &header, 0, (void **)&bits, 0, 0));
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        bits[i] = 0x11000000u * (DWORD)(i % 8) + (DWORD)i;
    }
    for (format = 0; format < 3; format++) {
        paint(target, bits, format, 0);
    }
    params.size = sizeof(params);
    params.flags = 1;
    params.exclude = &exclude;
    paint(target, bits, 2, &params);
    params.exclude = 0;
    params.flags = 0;
    params.blend = &blend;
    paint(target, bits, 2, &params);
    params.size = 16;
    paint(target, bits, 2, &params);
    ASK("null.end", EndBufferedPaint(0, 1));
    ASK("null.bits", GetBufferedPaintBits(0, 0, 0));
    ASK("uninit", BufferedPaintUnInit());
    ExitProcess(42);
}
