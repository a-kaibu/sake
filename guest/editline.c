/*
 * 見える一行の入力欄 (user32 の CreateWindowExA の "EDIT" の子) の描き方と、文字の入力 (WM_CHAR・EM_SETSEL) の結果。
 * 自分のクラスのダイアログの上に、縁の無い Edit と、フォーカスを移す先の押しボタンを置く。キャレットは点滅するので、画素は
 * フォーカスを押しボタンに移してから写す。
 *
 * - msg: 親が受けた色の問いと知らせ (EN_SETFOCUS・EN_KILLFOCUS・EN_UPDATE・EN_CHANGE)。色の問いは DC の色。
 * - step: API の答え・最後のエラー・フォーカス。text は Edit の文字と選択。
 * - draw: Edit の長方形の画素。行ごとに色と続く数、前の行と同じなら = だけ。
 */
#include "out.h"
#include "user.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch;
    char face[32];
} LOGFONTA;

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image_size;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

IMPORT BOOL WINAPI GetCaretPos(POINT *point);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT LRESULT WINAPI DefDlgProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int cx, int cy, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT DWORD WINAPI GetTextColor(HANDLE dc);
IMPORT DWORD WINAPI GetBkColor(HANDLE dc);
IMPORT int WINAPI GetBkMode(HANDLE dc);
IMPORT HANDLE WINAPI GetCurrentObject(HANDLE dc, UINT kind);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI HideCaret(HWND hwnd);
IMPORT BOOL WINAPI ShowCaret(HWND hwnd);
IMPORT HWND WINAPI GetCapture(void);

#define MARK 1234u
#define CLASS_NAME "SakeEditLine"
#define WM_SETFONT 0x0030u
#define WM_GETTEXT 0x000Du
#define WM_CHAR_MESSAGE 0x0102u
#define EM_GETSEL 0x00B0u
#define EM_SETSEL 0x00B1u
#define WM_KEYDOWN_MESSAGE 0x0100u
#define WM_KEYUP_MESSAGE 0x0101u
#define WM_MOUSEMOVE_MESSAGE 0x0200u
#define WM_LBUTTONDOWN_MESSAGE 0x0201u
#define WM_LBUTTONUP_MESSAGE 0x0202u
#define WIDTH 200
#define HEIGHT 80
#define EDIT_X 10
#define EDIT_Y 10
#define EDIT_CX 120
#define EDIT_CY 20

static HWND window;
static HWND edit;
static HWND button;
static HANDLE font;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_dec(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(&digits[at]);
}

static void put_window(const char *name, HWND hwnd) {
    put(name);
    put("=");
    put(hwnd == NULL ? "null" : hwnd == window ? "win" : hwnd == edit ? "edit" : hwnd == button ? "button" : "other");
}

static void step(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put_value(" result", result);
    put_value(" error", error);
    put_window(" focus", GetFocus());
    put("\r\n");
    SetLastError(MARK);
}

static void put_text(void) {
    char text[32];
    DWORD length = (DWORD)SendMessageA(edit, WM_GETTEXT, sizeof text, (LPARAM)text);
    DWORD selection = (DWORD)SendMessageA(edit, EM_GETSEL, 0, 0);
    text[sizeof text - 1] = 0;
    put("text=[");
    put(text);
    put("]");
    put_value(" length", length);
    put_value(" selection", selection);
    put("\r\n");
    SetLastError(MARK);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    if (logging && ((msg >= 0x0132u && msg <= 0x0138u) || msg == 0x0111u)) {
        put_value("  msg", msg);
        put_value(" error", error);
        if (msg == 0x0111u) {
            put_value(" wparam", wparam);
        }
        put_window(" lparam", (HWND)lparam);
        if (msg >= 0x0132u && msg <= 0x0138u) {
            put_value(" text", GetTextColor((HANDLE)wparam));
            put_value(" back", GetBkColor((HANDLE)wparam));
            put_value(" mode", (DWORD)GetBkMode((HANDLE)wparam));
            put_value(" font", (HANDLE)GetCurrentObject((HANDLE)wparam, 6) == font);
        }
        put("\r\n");
    }
    SetLastError(error);
    if (msg == 0x0111u) {
        return 0;
    }
    return DefDlgProcA(hwnd, msg, wparam, lparam);
}

/* 窓のクライアントの画素を写し、Edit の長方形を書く。 */
static void draw(const char *name) {
    static DWORD *bits;
    static HANDLE memory;
    static DWORD last[WIDTH];
    HANDLE dc = GetDC(window);
    int x;
    int y;
    if (memory == NULL) {
        BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
        memory = CreateCompatibleDC(dc);
        SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    }
    BitBlt(memory, 0, 0, WIDTH, HEIGHT, dc, 0, 0, 0x00CC0020u);
    GdiFlush();
    ReleaseDC(window, dc);
    put("draw ");
    put(name);
    put("\r\n");
    for (y = 0; y < EDIT_CY; y++) {
        const DWORD *row = &bits[(EDIT_Y + y) * WIDTH + EDIT_X];
        int equal = y != 0;
        for (x = 0; equal && x < EDIT_CX; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < EDIT_CX;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < EDIT_CX && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            put_hex(color);
            put(":");
            put_dec(run);
            put(" ");
        }
        put("\r\n");
    }
    SetLastError(MARK);
}

/* フォーカスを移して (キャレットを消して) 描き、戻す。 */
static void unfocused(const char *name) {
    SetFocus(button);
    UpdateWindow(window);
    draw(name);
    SetFocus(edit);
    SetLastError(MARK);
}

static void type(const char *name, int letter) {
    put("type ");
    put(name);
    put("\r\n");
    step("char", (DWORD)SendMessageA(edit, WM_CHAR_MESSAGE, (WPARAM)letter, 1));
    put_text();
    unfocused(name);
}

/* フォーカスのあるまま、キャレットを消して (点滅に依らずに) 描く。選択の見え方を写す。 */
static void focused(const char *name) {
    step("hide", (DWORD)HideCaret(edit));
    draw(name);
    step("showcaret", (DWORD)ShowCaret(edit));
}

/* 仮想キー key を押して離す (lparam は走査コードを含まない繰り返し 1 回)。 */
static void key(const char *name, int virtual_key) {
    put("key ");
    put(name);
    put("\r\n");
    step("down", (DWORD)SendMessageA(edit, WM_KEYDOWN_MESSAGE, (WPARAM)virtual_key, 1));
    step("up", (DWORD)SendMessageA(edit, WM_KEYUP_MESSAGE, (WPARAM)virtual_key, (LPARAM)0xC0000001u));
    put_text();
    unfocused(name);
}

/* クライアントの (x, 8) を左のボタンで押して離す。 */
static void click(const char *name, int x) {
    LPARAM at = (LPARAM)((8u << 16) | (DWORD)x);
    put("click ");
    put(name);
    put("\r\n");
    SetFocus(button);
    SetLastError(MARK);
    step("move", (DWORD)SendMessageA(edit, WM_MOUSEMOVE_MESSAGE, 0, at));
    step("down", (DWORD)SendMessageA(edit, WM_LBUTTONDOWN_MESSAGE, 1, at));
    put_window("capture", GetCapture());
    put("\r\n");
    step("up", (DWORD)SendMessageA(edit, WM_LBUTTONUP_MESSAGE, 0, at));
    put_window("capture", GetCapture());
    put("\r\n");
    put_text();
}

/* フォーカスのある Edit の (x, 8) をもう一度押して離す。 */
static void press(const char *name, int x) {
    LPARAM at = (LPARAM)((8u << 16) | (DWORD)x);
    put("press ");
    put(name);
    put("\r\n");
    step("down", (DWORD)SendMessageA(edit, WM_LBUTTONDOWN_MESSAGE, 1, at));
    step("up", (DWORD)SendMessageA(edit, WM_LBUTTONUP_MESSAGE, 0, at));
    put_text();
}

#define EM_GETMARGINS 0x00D4u
#define EM_POSFROMCHAR 0x00D6u

/* 見えない Edit にフォント (height が 0 ならシステムのまま) を設定して、左右の余白と一文字目の位置を問う。 */
static void margins(const char *name, LONG height, unsigned char charset, const char *face) {
    LOGFONTA wanted = {0};
    /* 見えるウィンドウでは色の問いと描き直しが混ざるので、見せない親の下に作る。 */
    HWND parent = CreateWindowExA(0, CLASS_NAME, CLASS_NAME, 0, 0, 0, WIDTH, HEIGHT, NULL, NULL, GetModuleHandleA(NULL), NULL);
    HWND probe = CreateWindowExA(0, "EDIT", "HH", 0x40000080u, 0, 0, EDIT_CX, 40, parent, (HMENU)102, GetModuleHandleA(NULL), NULL);
    HANDLE made = NULL;
    DWORD margin;
    DWORD at;
    int i;
    wanted.height = height;
    wanted.weight = 400;
    wanted.charset = charset;
    for (i = 0; face[i] != 0 && i < 31; i++) {
        wanted.face[i] = face[i];
    }
    if (height != 0) {
        made = CreateFontIndirectA(&wanted);
        SendMessageA(probe, WM_SETFONT, (WPARAM)made, 0);
    }
    margin = (DWORD)SendMessageA(probe, EM_GETMARGINS, 0, 0);
    at = (DWORD)SendMessageA(probe, EM_POSFROMCHAR, 0, 0);
    put("margins ");
    put(name);
    put_value(" margin", margin);
    put_value(" first", at);
    put("\r\n");
    DestroyWindow(parent);
}

/* IsDialogMessageA がキーを配る前に Edit に問う WM_GETDLGCODE (lParam はその MSG)。 */
static void dialog_code(const char *name, UINT message, WPARAM key) {
    MSG asked;
    asked.hwnd = edit;
    asked.message = message;
    asked.wparam = key;
    asked.lparam = 1;
    asked.time = 0;
    asked.pt.x = 0;
    asked.pt.y = 0;
    put("dlgcode ");
    put(name);
    step("", (DWORD)SendMessageA(edit, 0x0087u, key, (LPARAM)&asked));
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    LOGFONTA face = {12, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("editline: start\r\n");
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 30;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(5);
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    font = CreateFontIndirectA(&face);
    window = CreateWindowExA(8, CLASS_NAME, CLASS_NAME, 0x00400000u, 41, 40, WIDTH, HEIGHT + 40, NULL, NULL, module, NULL);
    edit = CreateWindowExA(0, "EDIT", NULL, 0x50010080u, EDIT_X, EDIT_Y, EDIT_CX, EDIT_CY, window, (HMENU)100, module, NULL);
    button = CreateWindowExA(0, "BUTTON", "OK", 0x50010000u, 10, 40, 60, 30, window, (HMENU)101, module, NULL);
    SendMessageA(edit, WM_SETFONT, (WPARAM)font, 0);
    SendMessageA(button, WM_SETFONT, (WPARAM)font, 0);
    SetWindowTextA(edit, "ab");
    SetFocus(button);
    SetLastError(MARK);
    ShowWindow(window, 5);
    step("show", 0);
    logging = 1;
    UpdateWindow(window);
    step("update", 0);
    draw("first");
    step("focus", SetFocus(edit) == button);
    put_text();
    type("c", 'c');
    type("space", ' ');
    type("d", 'd');
    type("backspace", 8);
    step("setsel.middle", (DWORD)SendMessageA(edit, EM_SETSEL, 1, 1));
    type("insert", 'X');
    step("setsel.all", (DWORD)SendMessageA(edit, EM_SETSEL, 0, (LPARAM)-1));
    type("replace", 'z');
    step("setsel.range", (DWORD)SendMessageA(edit, EM_SETSEL, 0, 1));
    type("erase", 8);
    type("erase.empty", 8);
    SetWindowTextA(edit, "hello");
    SetLastError(MARK);
    step("setsel.whole", (DWORD)SendMessageA(edit, EM_SETSEL, 0, (LPARAM)-1));
    focused("whole");
    step("setsel.part", (DWORD)SendMessageA(edit, EM_SETSEL, 1, 3));
    focused("part");
    step("setsel.caret", (DWORD)SendMessageA(edit, EM_SETSEL, 2, 2));
    focused("caret");
    key("home", 0x24);
    key("right", 0x27);
    key("end", 0x23);
    key("left", 0x25);
    key("delete", 0x2E);
    key("delete.end", 0x2E);
    key("letter", 'C');
    key("packet", 0xE7);
    key("back", 0x08);
    key("space", 0x20);
    key("digit", 0x31);
    click("start", 1);
    click("middle", 20);
    click("after", 100);
    click("x3", 3);
    click("x4", 4);
    click("x5", 5);
    click("x6", 6);
    press("focused", 10);
    press("same", 10);
    step("setsel.start", (DWORD)SendMessageA(edit, EM_SETSEL, 0, 0));
    key("left.start", 0x25);
    key("home.start", 0x24);
    step("setsel.end", (DWORD)SendMessageA(edit, EM_SETSEL, 4, 4));
    key("right.end", 0x27);
    key("end.end", 0x23);
    step("setsel.kept", (DWORD)SendMessageA(edit, EM_SETSEL, 1, 3));
    unfocused("selected");
    focused("refocused");
    type("over", 'q');
    step("dlgcode.none", (DWORD)SendMessageA(edit, 0x0087u, 0, 0));
    dialog_code("down.letter", WM_KEYDOWN_MESSAGE, 'A');
    dialog_code("down.digit", WM_KEYDOWN_MESSAGE, '1');
    dialog_code("down.space", WM_KEYDOWN_MESSAGE, 0x20);
    dialog_code("down.packet", WM_KEYDOWN_MESSAGE, 0xE7);
    dialog_code("down.shift", WM_KEYDOWN_MESSAGE, 0x10);
    dialog_code("down.back", WM_KEYDOWN_MESSAGE, 0x08);
    dialog_code("down.home", WM_KEYDOWN_MESSAGE, 0x24);
    dialog_code("down.left", WM_KEYDOWN_MESSAGE, 0x25);
    dialog_code("down.delete", WM_KEYDOWN_MESSAGE, 0x2E);
    dialog_code("down.enter", WM_KEYDOWN_MESSAGE, 0x0D);
    dialog_code("down.escape", WM_KEYDOWN_MESSAGE, 0x1B);
    dialog_code("down.tab", WM_KEYDOWN_MESSAGE, 0x09);
    dialog_code("char.letter", WM_CHAR_MESSAGE, 'a');
    dialog_code("char.back", WM_CHAR_MESSAGE, 0x08);
    logging = 0;
    margins("system", 0, 0, "");
    margins("gothic12", 12, 0x80, "MS Gothic");
    margins("gothic13", 13, 0x80, "MS Gothic");
    margins("gothic16", 16, 0x80, "MS Gothic");
    margins("gothic24", 24, 0x80, "MS Gothic");
    margins("gothic32", 32, 0x80, "MS Gothic");
    margins("uigothic12", 12, 0x80, "MS UI Gothic");
    margins("uigothic16", 16, 0x80, "MS UI Gothic");
    logging = 1;
    SetLastError(MARK);
    /* 縁のある入力欄 (WS_EX_CLIENTEDGE) の、枠と中の絵と、文字の位置。 */
    logging = 0;
    DestroyWindow(window);
    window = CreateWindowExA(8, CLASS_NAME, CLASS_NAME, 0x00400000u, 41, 40, WIDTH, HEIGHT + 40, NULL, NULL, module, NULL);
    edit = CreateWindowExA(0x200, "EDIT", "ab", 0x50010080u, EDIT_X, EDIT_Y, EDIT_CX, EDIT_CY, window, (HMENU)100, module, NULL);
    button = CreateWindowExA(0, "BUTTON", "OK", 0x50010000u, 10, 40, 60, 30, window, (HMENU)101, module, NULL);
    SendMessageA(button, WM_SETFONT, (WPARAM)font, 0);
    SetFocus(button);
    ShowWindow(window, 5);
    logging = 1;
    SendMessageA(edit, WM_SETFONT, (WPARAM)font, 0);
    put("edged\r\n");
    step("margin", (DWORD)SendMessageA(edit, EM_GETMARGINS, 0, 0));
    step("first", (DWORD)SendMessageA(edit, EM_POSFROMCHAR, 0, 0));
    {
        RECT client;
        GetClientRect(edit, &client);
        put_value("client.right", (DWORD)client.right);
        put_value(" bottom", (DWORD)client.bottom);
        put("\r\n");
    }
    UpdateWindow(window);
    draw("edged.first");
    step("edged.focus", SetFocus(edit) == button);
    type("edged.c", 'c');
    {
        POINT at;
        SetFocus(edit);
        step("edged.caretpos", (DWORD)GetCaretPos(&at));
        put_value("x", (DWORD)at.x);
        put_value(" y", (DWORD)at.y);
        put("\r\n");
        step("edged.pos", (DWORD)SendMessageA(edit, EM_POSFROMCHAR, 1, 0));
    }
    step("edged.setsel", (DWORD)SendMessageA(edit, EM_SETSEL, 0, (LPARAM)-1));
    focused("edged.whole");
    unfocused("edged.selected");
    click("edged.x1", 1);
    click("edged.x8", 8);
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\neditline: exit\r\n");
    ExitProcess(42);
}
