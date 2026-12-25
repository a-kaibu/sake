/*
 * Delphi のフォームが使う書体とチェックボックスの絵の縦断シナリオ (gdi32 の CreateFontIndirectA・GetTextFaceA・GetTextMetricsA・
 * GetTextExtentPointA、user32 の DrawTextW の大きさだけを測る旗、LoadBitmapA の OBM_CHECKBOXES)。体験版 c02c の Inno Setup の子
 * trial.tmp は、文字セット 1 (DEFAULT_CHARSET) の "MS Sans Serif" と "ＭＳ Ｐゴシック" を高さ -11 と -12 で作り、画面と互換な
 * メモリ DC と画面の DC で字の大きさを測る。
 *
 * 書体ごとに、選ばれた書体の名前、TEXTMETRICA の 53 バイト、一文字ずつの大きさ (空白から ~ まで)、二つの文の大きさ、
 * DrawTextW (DT_CALCRECT | DT_NOCLIP | DT_EXPANDTABS) の答えと長方形を書く。終わりに OBM_CHECKBOXES の BITMAP と画素
 * (現れた順に色へ a から名前を付ける) を書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "paint.h"
#include "out.h"

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *font);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *name);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPointA(HDC dc, LPCSTR text, int count, SIZE *size);
IMPORT int WINAPI DrawTextW(HDC dc, const unsigned short *text, int count, RECT *rect, UINT flags);
IMPORT HBITMAP WINAPI LoadBitmapA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI GetDIBits(HDC dc, HGDIOBJ bmp, UINT start, UINT lines, void *bits, void *info, UINT usage);

#define MARK 1234u
#define MOST_WIDE 256
#define MOST_HIGH 128
#define MOST_COLORS 26

static const char LETTERS[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/* "セットアップ" (CP932) */
static const char SETUP_A[] = "\x83\x5A\x83\x62\x83\x67\x83\x41\x83\x62\x83\x76";

static DWORD pixels[MOST_WIDE * MOST_HIGH];
static char row[MOST_WIDE + 1];
static DWORD colors[MOST_COLORS];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_error(void) {
    DWORD error = GetLastError();
    put_value(" error", error);
    put("\r\n");
}

static void extent(HDC dc, const char *name, const char *text, int count) {
    SIZE size;
    DWORD got;
    size.cx = size.cy = -1;
    SetLastError(MARK);
    got = (DWORD)GetTextExtentPointA(dc, text, count, &size);
    put_value(name, got);
    put_value(" cx", (DWORD)size.cx);
    put_value(" cy", (DWORD)size.cy);
    put_error();
}

static void draw(HDC dc, const char *name, const unsigned short *text, int count, int right) {
    RECT rect;
    DWORD got;
    rect.left = 0;
    rect.top = 0;
    rect.right = right;
    rect.bottom = 0;
    SetLastError(MARK);
    got = (DWORD)DrawTextW(dc, text, count, &rect, 0x540u);
    put_value(name, got);
    put_value(" left", (DWORD)rect.left);
    put_value(" top", (DWORD)rect.top);
    put_value(" right", (DWORD)rect.right);
    put_value(" bottom", (DWORD)rect.bottom);
    put_error();
}

static void measure(HDC dc) {
    static const unsigned short TAB[] = {'a', 9, 'b'};
    static const unsigned short LINES[] = {'a', 'b', 13, 10, 'c'};
    static const unsigned short KANA[] = {0x30BB, 0x30C3, 0x30C8, 0x30A2, 0x30C3, 0x30D7};
    unsigned char metrics[56];
    char face[40];
    unsigned short wide;
    DWORD got;
    int i;
    SetLastError(MARK);
    got = (DWORD)GetTextFaceA(dc, sizeof(face), face);
    put_value("face", got);
    put(" name=");
    for (i = 0; i < (int)got && face[i] != 0; i++) {
        put_hex((unsigned char)face[i]);
        put(",");
    }
    put_error();
    SetLastError(MARK);
    got = (DWORD)GetTextMetricsA(dc, metrics);
    put_value("metrics", got);
    put_error();
    for (i = 0; i < 44; i += 4) {
        put_value("long", (DWORD)metrics[i] | ((DWORD)metrics[i + 1] << 8) | ((DWORD)metrics[i + 2] << 16) | ((DWORD)metrics[i + 3] << 24));
        put("\r\n");
    }
    for (i = 44; i < 53; i++) {
        put_value("byte", metrics[i]);
        put("\r\n");
    }
    for (i = 0x20; i < 0x7F; i++) {
        char one = (char)i;
        extent(dc, "one", &one, 1);
    }
    extent(dc, "zero", "0", 1);
    extent(dc, "letters", LETTERS, 52);
    extent(dc, "setup", SETUP_A, 12);
    extent(dc, "none", LETTERS, 0);
    for (i = 0x20; i < 0x7F; i++) {
        wide = (unsigned short)i;
        draw(dc, "draw", &wide, 1, 0);
    }
    draw(dc, "draw.tab", TAB, 3, 0);
    draw(dc, "draw.lines", LINES, 5, 0);
    draw(dc, "draw.kana", KANA, 6, 0);
    draw(dc, "draw.none", KANA, 0, 0);
    draw(dc, "draw.room", KANA, 6, 500);
}

static void font(HDC dc, const char *name, const char *face, int height) {
    unsigned char logfont[60];
    HGDIOBJ made;
    HGDIOBJ old;
    int i;
    for (i = 0; i < 60; i++) {
        logfont[i] = 0;
    }
    *(LONG *)&logfont[0] = height;
    logfont[23] = 1;
    for (i = 0; face[i] != 0; i++) {
        logfont[28 + i] = (unsigned char)face[i];
    }
    put(name);
    put("\r\n");
    made = CreateFontIndirectA(logfont);
    old = SelectObject(dc, made);
    put_value("made", made != NULL);
    put_value(" selected", old != NULL);
    put("\r\n");
    measure(dc);
    SelectObject(dc, old);
    DeleteObject(made);
}

static void boxes(HDC dc) {
    BITMAPINFOHEADER info;
    BITMAP shape;
    HBITMAP bitmap;
    DWORD got;
    int x, y, i;
    int known = 0;
    SetLastError(MARK);
    bitmap = LoadBitmapA(NULL, (LPCSTR)0x7FF7);
    put_value("boxes", bitmap != NULL);
    put_error();
    SetLastError(MARK);
    got = (DWORD)GetObjectA(bitmap, sizeof(shape), &shape);
    put_value("object", got);
    put_value(" type", (DWORD)shape.type);
    put_value(" width", (DWORD)shape.width);
    put_value(" height", (DWORD)shape.height);
    put_value(" width_bytes", (DWORD)shape.width_bytes);
    put_value(" planes", shape.planes);
    put_value(" bits", shape.bits_pixel);
    put_value(" null", shape.bits == NULL);
    put_error();
    if (shape.width > MOST_WIDE || shape.height > MOST_HIGH) {
        return;
    }
    info.size = sizeof(info);
    info.width = shape.width;
    info.height = -shape.height;
    info.planes = 1;
    info.bit_count = 32;
    info.compression = BI_RGB;
    info.size_image = 0;
    info.x_per_meter = info.y_per_meter = 0;
    info.clr_used = info.clr_important = 0;
    SetLastError(MARK);
    got = (DWORD)GetDIBits(dc, bitmap, 0, (UINT)shape.height, pixels, &info, DIB_RGB_COLORS);
    put_value("pixels", got);
    put_error();
    for (y = 0; y < shape.height; y++) {
        for (x = 0; x < shape.width; x++) {
            DWORD color = pixels[y * shape.width + x];
            for (i = 0; i < known && colors[i] != color; i++) {
            }
            if (i == known && known < MOST_COLORS) {
                colors[known++] = color;
            }
            row[x] = i < MOST_COLORS ? (char)('a' + i) : '?';
        }
        row[shape.width] = 0;
        put(row);
        put("\r\n");
    }
    for (i = 0; i < known; i++) {
        put_value("color", colors[i]);
        put("\r\n");
    }
    put_value("deleted", (DWORD)DeleteObject(bitmap));
    put("\r\n");
}

void entry(void) {
    static const char GOTHIC[] = "\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E";
    HDC screen;
    HDC memory;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wizfont: start\r\n");
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    font(screen, "sans.11.screen", "MS Sans Serif", -11);
    font(memory, "sans.11.memory", "MS Sans Serif", -11);
    font(memory, "sans.12.memory", "MS Sans Serif", -12);
    font(screen, "gothic.11.screen", GOTHIC, -11);
    font(memory, "gothic.12.memory", GOTHIC, -12);
    boxes(screen);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    put("wizfont: end\r\n");
    ExitProcess(42);
}
