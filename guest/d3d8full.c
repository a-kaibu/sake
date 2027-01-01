/*
 * 全画面の装置を作り、Reset で窓の装置と行き来して放すゲスト (d3d8)。手続きへ来るメッセージ (guest/showlog.h)、各呼び出しの答えと
 * 最後のエラー、窓の長方形と様式、画面の大きさ、前面と焦点の窓を書く。
 *
 * 画面の大きさを替えるので CI の Windows の仮想機だけで動かす (人の使う PC では動かさない)。
 */
#define SHOWLOG_IME_VARIES
#define SHOWLOG_POS_FLAGS
#define SHOWLOG_MOUSE_VARIES
#include "showcall.h"
#include "d3d8.h"

/* clang が浮動小数点を使う翻訳単位に付ける印。 */
int _fltused = 0;

IMPORT void WINAPI Sleep(DWORD ms);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

#define SW_SHOW 5
#define BLACK_BRUSH 4

static void *d3d;
static void *dev;
/* 投函されたメッセージと遅れて届くメッセージは実行ごとに順が変わるので、取り出す間は書かない。 */
static int quiet;

static LRESULT __stdcall heard(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return quiet ? DefWindowProcA(hwnd, msg, wparam, lparam) : proc(hwnd, msg, wparam, lparam);
}

/* 画面の大きさが変わった後の窓の枠の直し (SWP_FRAMECHANGED) は、後から届く回がある。QUIET 回続けて何も来なくなるまで、何も書かずに処理する。 */
#define QUIET 10
#define ROUNDS 100

static void drain(void) {
    MSG msg;
    int i, round, idle = 0;
    quiet = 1;
    SetLastError(0);
    for (round = 0; round < ROUNDS && idle < QUIET; round++) {
        idle++;
        for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
            DispatchMessageA(&msg);
            idle = 0;
        }
        Sleep(20);
    }
    quiet = 0;
}

static void values(const char *name, const DWORD *words, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(words[i]);
    }
    put("\r\n");
}

static void state(void) {
    RECT client;
    DWORD got[7];
    DWORD mode[4];
    got[0] = (DWORD)GetSystemMetrics(0);
    got[1] = (DWORD)GetSystemMetrics(1);
    got[2] = GetForegroundWindow() == window;
    got[3] = GetActiveWindow() == window;
    got[4] = GetFocus() == window;
    GetClientRect(window, &client);
    got[5] = (DWORD)client.right;
    got[6] = (DWORD)client.bottom;
    values(" screen", got, 7);
    d3d_fill(mode, 4, 0);
    SLOT(CALL2, d3d, D3D8_GET_ADAPTER_DISPLAY_MODE)(d3d, 0, (DWORD)mode);
    values(" adapter", mode, 4);
}

static void front(int full) {
    DWORD mode[4];
    DWORD locked[2] = {0, 0};
    void *image = NULL;
    DWORD got[3];
    d3d_fill(mode, 4, 0);
    line("front.mode", SLOT(CALL1, dev, DEVICE8_GET_DISPLAY_MODE)(dev, (DWORD)mode));
    values(" device", mode, 4);
    line("cooperative", SLOT(CALL0, dev, DEVICE8_TEST_COOPERATIVE_LEVEL)(dev));
    if (!full) {
        /* 窓の装置の表への写しは、他の窓と壁紙の画素を含むので読まない。 */
        return;
    }
    line("clear", SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 0, 0, 1, 0xFF336699u, 0x3F800000u, 0));
    call("present");
    done("present", SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, 0, 0, 0, 0));
    drain();
    line("image", SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, (DWORD)GetSystemMetrics(0), (DWORD)GetSystemMetrics(1), 21, (DWORD)&image));
    if (image == NULL) {
        return;
    }
    got[0] = SLOT(CALL1, dev, DEVICE8_GET_FRONT_BUFFER)(dev, (DWORD)image);
    SLOT(CALL3, image, SURFACE8_LOCK_RECT)(image, (DWORD)locked, 0, 0x10);
    got[1] = *(const DWORD *)locked[1];
    got[2] = *(const DWORD *)(locked[1] + (DWORD)(GetSystemMetrics(1) - 1) * locked[0] + 4 * (DWORD)(GetSystemMetrics(0) - 1));
    values("front", got, 3);
    SLOT(CALL0, image, SURFACE8_UNLOCK_RECT)(image);
    SLOT(CALL0, image, SURFACE8_RELEASE)(image);
}

typedef struct {
    DWORD width, height, format, count, swap, windowed, refresh, interval;
} ASKED;

static void words_of(DWORD *words, const ASKED *asked) {
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = asked->width;
    words[1] = asked->height;
    words[2] = asked->format;
    words[3] = asked->count;
    words[5] = asked->swap;
    words[6] = (DWORD)window;
    words[7] = asked->windowed;
    words[11] = asked->refresh;
    words[12] = asked->interval;
}

static void told(const DWORD *words) {
    DWORD got[PRESENT8_WORDS];
    DWORD i;
    for (i = 0; i < PRESENT8_WORDS; i++) {
        got[i] = i == 6 ? words[i] == (DWORD)window : words[i];
    }
    values(" words", got, PRESENT8_WORDS);
}

static void create(const char *name, const ASKED *asked) {
    DWORD words[PRESENT8_WORDS];
    DWORD hr;
    words_of(words, asked);
    dev = NULL;
    call(name);
    hr = SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x20, (DWORD)words, (DWORD)&dev);
    done(name, hr);
    told(words);
    state();
    drain();
    put("pumped\r\n");
    state();
}

static void reset(const char *name, const ASKED *asked) {
    DWORD words[PRESENT8_WORDS];
    DWORD hr;
    words_of(words, asked);
    call(name);
    hr = SLOT(CALL1, dev, DEVICE8_RESET)(dev, (DWORD)words);
    done(name, hr);
    told(words);
    state();
    drain();
    put("pumped\r\n");
    state();
}

static void release(const char *name) {
    if (dev == NULL) {
        return;
    }
    call(name);
    done(name, SLOT(CALL0, dev, DEVICE8_RELEASE)(dev));
    dev = NULL;
    state();
    drain();
    put("pumped\r\n");
    state();
}

/* 前の窓を壊してから、`name` の窓を作って前面に出す。窓は一つだけにする (画面の大きさの知らせは全ての親の無い窓に届く)。 */
static void open(const char *name, DWORD style) {
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    /* 窓を作るときに届くメッセージは、前面の移り方で変わるので書かない。 */
    quiet = 1;
    wc.style = 0;
    wc.proc = heard;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    if (window != NULL) {
        DestroyWindow(window);
        drain();
        quiet = 1;
    }
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = NULL;
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = name;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, name, name, style, 26, 26, 336, 279, NULL, NULL, module, NULL);
    ShowWindow(window, SW_SHOW);
    take_last_input();
    SetForegroundWindow(window);
    drain();
}

void entry(void) {
    static const ASKED REFUSED[] = {
        {641, 480, 22, 1, 1, 0, 0, 0}, {640, 480, 21, 1, 1, 0, 0, 0},  {640, 480, 0, 1, 1, 0, 0, 0},
        {0, 0, 22, 1, 1, 0, 0, 0},     {640, 480, 22, 4, 1, 0, 0, 0},  {640, 480, 22, 1, 1, 0, 7, 0},
        {640, 480, 22, 1, 1, 0, 0, 5}, {640, 480, 22, 1, 0, 0, 0, 0},
        {641, 480, 21, 1, 1, 0, 0, 0}, {641, 480, 23, 1, 1, 0, 0, 0},  {640, 480, 23, 1, 1, 0, 7, 0},
        {640, 480, 22, 1, 1, 0, 0, 3}, {640, 480, 22, 1, 1, 0, 0, 16}, {640, 480, 22, 1, 1, 0, 63, 0},
    };
    static const ASKED ACCEPTED[] = {
        {640, 480, 22, 0, 1, 0, 0, 0}, {640, 480, 23, 1, 2, 0, 60, 1}, {640, 480, 22, 1, 3, 0, 0, 0x80000000u},
        {640, 480, 23, 1, 1, 0, 0, 0}, {640, 480, 22, 1, 2, 0, 0, 0},  {640, 480, 22, 1, 1, 0, 64, 0},
        {640, 480, 22, 1, 1, 0, 0, 1}, {640, 480, 22, 1, 1, 0, 60, 0},
        {640, 480, 22, 1, 4, 0, 0, 0},
        {640, 480, 22, 1, 1, 0, 65, 2}, {640, 480, 22, 1, 1, 0, 75, 4}, {640, 480, 22, 1, 1, 0, 0, 8},
    };
    static const ASKED FULL = {640, 480, 22, 1, 1, 0, 0, 0};
    static const ASKED LARGE = {800, 600, 22, 1, 1, 0, 0, 0};
    static const ASKED WINDOW = {320, 240, 22, 1, 1, 1, 0, 0};
    static const DWORD STYLES[] = {0x00CF0000u, 0x80000000u, 0x00C00000u};
    static const char *const NAMES[] = {"SakeOverlapped", "SakePopup", "SakeCaption", "SakeThick"};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8full: start\r\n");
    SetCursorPos(500, 400);
    open("SakeFull", 0x00CA0000u);
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    switched = 1;
    state();
    for (i = 0; i < sizeof REFUSED / sizeof REFUSED[0]; i++) {
        create("refused", &REFUSED[i]);
        release("refused.release");
    }
    for (i = 0; i < sizeof ACCEPTED / sizeof ACCEPTED[0]; i++) {
        create("accepted", &ACCEPTED[i]);
        release("accepted.release");
    }
    create("full", &FULL);
    if (dev != NULL) {
        front(1);
        reset("large", &LARGE);
        front(1);
        reset("windowed", &WINDOW);
        front(0);
        reset("again", &FULL);
        front(1);
        release("release");
    }
    create("between", &WINDOW);
    if (dev != NULL) {
        static const ASKED THIRD = {640, 480, 22, 1, 1, 0, 0, 3};
        static const ASKED FIFTH = {640, 480, 22, 1, 1, 0, 75, 5};
        static const ASKED ODD_WINDOW = {320, 240, 22, 1, 1, 1, 60, 5};
        static const ASKED NARROW = {641, 480, 22, 1, 1, 0, 0, 0};
        static const ASKED SLOW = {640, 480, 22, 1, 1, 0, 60, 0};
        reset("between.third", &THIRD);
        reset("between.full", &FULL);
        reset("between.fifth", &FIFTH);
        reset("between.window", &ODD_WINDOW);
        reset("between.unmoded.windowed", &NARROW);
        reset("between.back", &FULL);
        reset("between.unmoded.full", &NARROW);
        reset("between.slow", &SLOW);
        reset("between.recovered", &FULL);
        release("between.release");
    }
    for (i = 0; i < sizeof STYLES / sizeof STYLES[0]; i++) {
        line("style", STYLES[i]);
        open(NAMES[i], STYLES[i]);
        create("styled", &FULL);
        if (dev != NULL) {
            reset("styled.large", &LARGE);
            release("styled.release");
        }
    }
    put("d3d8full: end\r\n");
    ExitProcess(42);
}
