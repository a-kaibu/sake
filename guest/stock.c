/*
 * 標準のオブジェクトとペンの縦断シナリオ (gdi32 の GetStockObject・GetObjectType・GetObjectA・CreatePen・
 * CreatePenIndirect・SelectObject・DeleteObject)。吉里吉里2 (VCL の Graphics の初期化) は BLACK_PEN・
 * HOLLOW_BRUSH・SYSTEM_FONT を GetStockObject で取り、TPen は CreatePenIndirect でペンを作る。
 *
 * - 番号 -1・0 から 21・0x7FFFFFFF の GetStockObject: 在るか、前の番号と同じハンドルか、GetObjectType、
 *   GetObjectA の大きさ (NULL) と中身 (書いたバイトの後の 4 バイトまで)。
 * - CreatePen と CreatePenIndirect: 線の種類 0 から 9 と幾何のペン、太さ 0・1・3・-2、PALETTEINDEX・PALETTERGB
 *   と上位のバイトの立った色、と GetObjectA の大きさ 16・12・24・NULL。
 * - メモリ DC への SelectObject (前は BLACK_PEN)、選んだペンと標準のペンの DeleteObject、二度目。
 * - 標準のフォントは GetObjectA の大きさ 60 (LOGFONTA) で読み、名前は NUL までを文字で書く (Windows は名前の NUL の
 *   後ろと、60 より大きい大きさの残りを書き換えるが、その中身は前に使ったスタックの残りで実行ごとに違う)。
 *   SYSTEM_FONT は大きさ 59・28・61 でも読む。WHITE_BRUSH・BLACK_PEN・DEFAULT_BITMAP は大きさ 8 から 32 でも読む。
 * - CreatePenIndirect(NULL) は Windows では access violation で止まるので呼ばない。
 *
 * 各行の前に最後のエラーを 1234 にし、値と最後のエラーを書く。
 */
#include "out.h"
#include "gdi.h"

typedef void *HPEN;
typedef struct {
    UINT style;
    POINT width;
    COLORREF color;
} LOGPEN;

IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT HPEN WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT HPEN WINAPI CreatePenIndirect(const LOGPEN *pen);
IMPORT HPEN WINAPI ExtCreatePen(DWORD style, DWORD width, const void *brush, DWORD style_count, const DWORD *user_style);

#define MARK 1234u
#define BLACK_PEN 7
#define WHITE_PEN 6
#define FIRST (-1)
#define LAST 21

static unsigned char buffer[128];
static HGDIOBJ seen[LAST + 2];

static void result(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void indexed(const char *name, int index, DWORD value) {
    put(name);
    put(".");
    put_hex((DWORD)index);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

/* GetObjectA(object, size, buffer) の答えと、書いたバイトの後の 4 バイトまでを 4 バイトずつ書く。 */
static void dump(const char *name, HGDIOBJ object, int size) {
    int i;
    int got;
    int shown;
    for (i = 0; i < 128; i++) {
        buffer[i] = 0xEE;
    }
    SetLastError(MARK);
    got = GetObjectA(object, size, buffer);
    result(name, (DWORD)got);
    shown = got > 0 && got <= 124 ? got + 4 : 4;
    put(name);
    put(":");
    for (i = 0; i + 3 < shown; i += 4) {
        put(" ");
        put_hex((DWORD)buffer[i] | (DWORD)buffer[i + 1] << 8 | (DWORD)buffer[i + 2] << 16 | (DWORD)buffer[i + 3] << 24);
    }
    put("\r\n");
}

/* GetObjectA(font, size, buffer) の答えと、LOGFONTA の名前の前の 28 バイトを 4 バイトずつ、名前を NUL まで書く。 */
static void font(const char *name, HGDIOBJ object, int size) {
    int i;
    int got;
    for (i = 0; i < 128; i++) {
        buffer[i] = 0xEE;
    }
    SetLastError(MARK);
    got = GetObjectA(object, size, buffer);
    result(name, (DWORD)got);
    put(name);
    put(":");
    for (i = 0; i + 3 < 28 && i + 3 < size; i += 4) {
        put(" ");
        put_hex((DWORD)buffer[i] | (DWORD)buffer[i + 1] << 8 | (DWORD)buffer[i + 2] << 16 | (DWORD)buffer[i + 3] << 24);
    }
    if (size > 28) {
        put(" face=");
        for (i = 28; i < size && buffer[i] != 0; i++) {
            char text[2];
            text[0] = (char)buffer[i];
            text[1] = 0;
            put(text);
        }
        put(i < size ? " nul" : " cut");
    }
    put("\r\n");
}

static void stock(int index) {
    HGDIOBJ object;
    int same = -2;
    int earlier;
    put("stock.");
    put_hex((DWORD)index);
    put(":\r\n");
    SetLastError(MARK);
    object = GetStockObject(index);
    result("  present", object != NULL);
    if (index >= 0 && index <= LAST) {
        seen[index] = object;
        for (earlier = 0; earlier < index; earlier++) {
            if (object != NULL && seen[earlier] == object) {
                same = earlier;
                break;
            }
        }
    }
    line("  same_as", (DWORD)same);
    if (object == NULL) {
        return;
    }
    SetLastError(MARK);
    result("  type", GetObjectType(object));
    SetLastError(MARK);
    result("  size", (DWORD)GetObjectA(object, 0, NULL));
    if (GetObjectType(object) == 6) {
        font("  font", object, 60);
        if (index == 13) {
            font("  font.59", object, 59);
            font("  font.28", object, 28);
            font("  font.61", object, 61);
        }
        return;
    }
    dump("  object", object, 124);
    if (index == 0 || index == 7 || index == 21) {
        dump("  object.8", object, 8);
        dump("  object.12", object, 12);
        dump("  object.16", object, 16);
        dump("  object.20", object, 20);
        dump("  object.24", object, 24);
        dump("  object.32", object, 32);
    }
}

static void pen_object(const char *name, HPEN pen) {
    put(name);
    put(":\r\n");
    if (pen == NULL) {
        return;
    }
    SetLastError(MARK);
    result("  type", GetObjectType(pen));
    SetLastError(MARK);
    result("  size", (DWORD)GetObjectA(pen, 0, NULL));
    dump("  object", pen, 16);
    dump("  object.12", pen, 12);
    dump("  object.24", pen, 24);
    SetLastError(MARK);
    result("  delete", DeleteObject(pen));
}

static void made(const char *name, int style, int width, COLORREF color) {
    HPEN pen;
    LOGPEN logical;
    SetLastError(MARK);
    pen = CreatePen(style, width, color);
    put(name);
    put(".");
    result("create", pen != NULL);
    pen_object(name, pen);
    logical.style = (UINT)style;
    logical.width.x = width;
    logical.width.y = 77;
    logical.color = color;
    SetLastError(MARK);
    pen = CreatePenIndirect(&logical);
    put(name);
    put(".");
    result("indirect", pen != NULL);
    pen_object(name, pen);
}

void entry(void) {
    int index;
    int style;
    HDC memory;
    HPEN pen;
    HGDIOBJ old;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    stock(FIRST);
    for (index = 0; index <= LAST; index++) {
        stock(index);
    }
    stock(0x7FFFFFFF);

    for (style = 0; style <= 9; style++) {
        SetLastError(MARK);
        pen = CreatePen(style, 1, RGB(0x11, 0x22, 0x33));
        indexed("style", style, pen != NULL);
        if (pen != NULL) {
            dump("  object", pen, 16);
            DeleteObject(pen);
        }
    }
    made("solid", 0, 1, RGB(0x11, 0x22, 0x33));
    made("width0", 0, 0, RGB(1, 2, 3));
    made("width3.dash", 1, 3, RGB(1, 2, 3));
    made("width.negative", 0, -2, RGB(1, 2, 3));
    made("geometric", 0x00010000, 2, RGB(1, 2, 3));
    made("paletteindex", 0, 1, 0x01000005u);
    made("palettergb", 0, 1, 0x02112233u);
    made("highbyte", 0, 1, 0xFF112233u);

    /* ExtCreatePen: 化粧のペンは線の種類 8 (PS_ALTERNATE) も作れる。幅と種類の規則を測る。 */
    {
        static const struct { UINT style; COLORREF color; DWORD hatch; } solid = { 0, RGB(0x11, 0x22, 0x33), 0 };
        for (style = 0; style <= 9; style++) {
            SetLastError(MARK);
            pen = ExtCreatePen((DWORD)style, 1, &solid, 0, NULL);
            indexed("extstyle", style, pen != NULL);
            if (pen != NULL) {
                dump("  object", pen, 16);
                dump("  object.24", pen, 24);
                DeleteObject(pen);
            }
        }
        SetLastError(MARK);
        pen = ExtCreatePen(0, 2, &solid, 0, NULL);
        result("extpen.width2", pen != NULL);
        if (pen != NULL) {
            dump("  object", pen, 16);
            DeleteObject(pen);
        }
        SetLastError(MARK);
        pen = ExtCreatePen(0x00010000, 3, &solid, 0, NULL);
        result("extpen.geometric", pen != NULL);
        if (pen != NULL) {
            dump("  object", pen, 16);
            dump("  object.24", pen, 24);
            DeleteObject(pen);
        }
        SetLastError(MARK);
        pen = ExtCreatePen(0x00010001, 1, &solid, 0, NULL);
        result("extpen.geo.dash", pen != NULL);
        if (pen != NULL) {
            DeleteObject(pen);
        }
        SetLastError(MARK);
        pen = ExtCreatePen(5, 1, &solid, 0, NULL);
        result("extpen.null", pen != NULL);
        if (pen != NULL) {
            dump("  object", pen, 16);
            DeleteObject(pen);
        }
    }

    memory = CreateCompatibleDC(NULL);
    pen = CreatePen(0, 1, RGB(9, 8, 7));
    SetLastError(MARK);
    old = SelectObject(memory, pen);
    result("select.old_is_black", old == GetStockObject(BLACK_PEN));
    SetLastError(MARK);
    result("delete.selected", DeleteObject(pen));
    SetLastError(MARK);
    result("type.selected", GetObjectType(pen));
    SetLastError(MARK);
    old = SelectObject(memory, GetStockObject(WHITE_PEN));
    result("select.white.old_is_ours", old == pen);
    SetLastError(MARK);
    result("delete.unselected", DeleteObject(pen));
    SetLastError(MARK);
    result("type.deleted", GetObjectType(pen));
    SetLastError(MARK);
    result("delete.again", DeleteObject(pen));
    SetLastError(MARK);
    result("delete.stock", DeleteObject(GetStockObject(BLACK_PEN)));
    SetLastError(MARK);
    result("type.stock.after", GetObjectType(GetStockObject(BLACK_PEN)));
    SetLastError(MARK);
    result("type.null", GetObjectType(NULL));
    SetLastError(MARK);
    result("type.dc", GetObjectType(memory));
    line("delete.dc", (DWORD)DeleteDC(memory));
    put("stock: exit\r\n");
    ExitProcess(42);
}
