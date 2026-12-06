/*
 * DC に論理フォントを選ぶ (gdi32 の SelectObject と GetCurrentObject のフォント)。吉里吉里2 (VCL の TCanvas) と NScripter
 * は CreateFontIndirectA・CreateFontA で作ったフォントをメモリ DC と画面の DC に選ぶ。
 *
 * - メモリ DC と画面の DC の始めのフォント (SelectObject の前の値が GetStockObject のどれか)。
 * - 作ったフォントを選ぶ答え、同じものをもう一度、標準のフォント (10 から 17)、選んだまま DeleteObject したフォントの
 *   GetObjectType と、その後に選び直す答え、消したフォントを選ぶ答え、NULL の DC、DC を消した後。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;
typedef void *HDC;

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    BYTE italic;
    BYTE underline;
    BYTE strike;
    BYTE charset;
    BYTE out_precision;
    BYTE clip_precision;
    BYTE quality;
    BYTE pitch_family;
    char face[32];
} LOG_FONT;

IMPORT HANDLE WINAPI CreateFontIndirectA(const LOG_FONT *font);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT HANDLE WINAPI GetStockObject(int index);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT DWORD WINAPI GetObjectType(HANDLE object);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define MARK 1234u

static HANDLE fonts[2];

/* ハンドルを名前にする: 0、標準の 0 から 21、作った 2 つ、他。 */
static void name(HANDLE handle) {
    int i;
    if (handle == NULL) {
        put("null");
        return;
    }
    for (i = 0; i <= 21; i++) {
        if (GetStockObject(i) == handle) {
            put("stock");
            put_hex((DWORD)i);
            return;
        }
    }
    for (i = 0; i < 2; i++) {
        if (fonts[i] == handle) {
            put(i == 0 ? "first" : "second");
            return;
        }
    }
    put("other");
}

static void selected(const char *label, HANDLE dc, HANDLE object) {
    HANDLE old;
    SetLastError(MARK);
    old = SelectObject(dc, object);
    put(label);
    put("=");
    name(old);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void answer(const char *label, DWORD value) {
    put(label);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static HANDLE make(const char *face, LONG height) {
    LOG_FONT font;
    BYTE *bytes = (BYTE *)&font;
    int i;
    for (i = 0; i < (int)sizeof font; i++) {
        bytes[i] = 0;
    }
    font.height = height;
    font.charset = 1;
    for (i = 0; face[i] != 0; i++) {
        font.face[i] = face[i];
    }
    return CreateFontIndirectA(&font);
}

void entry(void) {
    HANDLE dc;
    HDC screen;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontselect: start\r\n");
    fonts[0] = make("Arial", -16);
    fonts[1] = make("Courier New", 20);
    dc = CreateCompatibleDC(NULL);
    selected("memory.first", dc, fonts[0]);
    selected("memory.again", dc, fonts[0]);
    selected("memory.second", dc, fonts[1]);
    for (i = 10; i <= 17; i++) {
        char label[] = "memory.stock00";
        label[12] = (char)('0' + i / 10);
        label[13] = (char)('0' + i % 10);
        selected(label, dc, GetStockObject(i));
    }
    selected("memory.back", dc, fonts[0]);
    SetLastError(MARK);
    answer("delete.selected", (DWORD)DeleteObject(fonts[0]));
    SetLastError(MARK);
    answer("delete.selected.type", GetObjectType(fonts[0]));
    selected("delete.reselect", dc, fonts[1]);
    SetLastError(MARK);
    answer("delete.after.type", GetObjectType(fonts[0]));
    selected("deleted.select", dc, fonts[0]);
    selected("null.dc", NULL, fonts[1]);
    screen = GetDC(NULL);
    selected("screen.first", screen, fonts[1]);
    selected("screen.back", screen, GetStockObject(13));
    ReleaseDC(NULL, screen);
    selected("memory.keep", dc, fonts[1]);
    SetLastError(MARK);
    answer("dc.delete", (DWORD)DeleteDC(dc));
    selected("dead.dc", dc, fonts[1]);
    SetLastError(MARK);
    answer("second.delete", (DWORD)DeleteObject(fonts[1]));
    put("fontselect: exit\r\n");
    ExitProcess(42);
}
