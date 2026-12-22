/*
 * 小さな GUI の縦断シナリオ (C5): 見えるポップアップの画像を DIB に持ち、WM_PAINT で
 * BeginPaint の DC へ写す。マウスのクリックで DIB に四角を描いて InvalidateRect し、キーで色を
 * 変え (消去つきの InvalidateRect)、UpdateWindow で直ちに描かせ、GetDC の DC へ直に描く。
 * 描いた画素はウィンドウの DC の GetPixel で読む。'S' のキーで短い音を CALLBACK_WINDOW で鳴らす。
 *
 * ウィンドウの手続きは受け取った全てのメッセージを書く (環境のメッセージは除く)。ハンドルは
 * 値を書かず、0 か・そうでないかだけを書く。時刻も書かない。
 */
#include "out.h"
#include "input.h"
#include "paint.h"
#include "winmm.h"

#define WIDTH 160
#define HEIGHT 120
#define LEFT 100
#define TOP 100
#define BACKGROUND RGB(0x20, 0x40, 0x60)
#define SOUND_BYTES 400
#define VK_SHIFT 0x10

static HWND window;
static HANDLE idle;
static HDC memory;
static BYTE *bits;
static COLORREF color = RGB(0xFF, 0x00, 0x00);
static DWORD depth;
/* 真の間は、手続きのメッセージと描画を書かない (見せて前面にするまで。下の main を見よ)。 */
static int quiet;
static HWAVEOUT wave;
static WAVEHDR header;
static BYTE sound[SOUND_BYTES];
static BITMAPINFO256 info;
/* 真なら、手続きは WM_ERASEBKGND で背景を消したとして 1 を返す。 */
static int erases;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static int environmental(UINT msg) {
    return msg == WM_GETICON || msg >= 0xC000u;
}

static void message(UINT msg, WPARAM wparam, LPARAM lparam) {
    if (quiet || environmental(msg)) {
        return;
    }
    put("proc");
    put_value(" depth", depth);
    put_value(" msg", msg);
    if (msg == WM_ERASEBKGND || msg == WM_NCPAINT) {
        put(wparam != 0 ? " wparam=handle" : " wparam=0");
    } else if (msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST && msg != WM_MOUSEWHEEL) {
        put_value(" wparam", wparam);
        put_value(" at", (DWORD)lparam);
    } else if (msg >= WM_KEYFIRST && msg <= WM_KEYLAST) {
        put_value(" wparam", wparam);
    } else if (msg == WM_ACTIVATE || msg == WM_NCACTIVATE || msg == WM_ACTIVATEAPP || msg == WM_SHOWWINDOW) {
        put_value(" wparam", wparam);
    } else if (msg == 0x03BBu || msg == 0x03BCu || msg == MM_WOM_DONE) {
        put(wparam != 0 ? " wparam=handle" : " wparam=0");
        put(lparam == (LPARAM)&header ? " lparam=header" : lparam == 0 ? " lparam=0" : " lparam=other");
    }
    put("\r\n");
}

static void fill(HDC dc, LONG left, LONG top, LONG right, LONG bottom, COLORREF value) {
    RECT rect;
    HBRUSH brush = CreateSolidBrush(value);
    rect.left = left;
    rect.top = top;
    rect.right = right;
    rect.bottom = bottom;
    FillRect(dc, &rect, brush);
    DeleteObject(brush);
}

static void paint(HWND hwnd) {
    PAINTSTRUCT ps;
    HDC dc;
    depth++;
    dc = BeginPaint(hwnd, &ps);
    depth--;
    if (quiet) {
        BitBlt(dc, ps.paint.left, ps.paint.top, ps.paint.right - ps.paint.left, ps.paint.bottom - ps.paint.top, memory, ps.paint.left, ps.paint.top, SRCCOPY);
        EndPaint(hwnd, &ps);
        return;
    }
    put(dc != NULL ? "paint dc=handle" : "paint dc=0");
    put(ps.hdc == dc ? " same=1" : " same=0");
    put_value(" erase", (DWORD)ps.erase);
    put_rect(" rect", &ps.paint);
    put("\r\n");
    line("paint.blt", (DWORD)BitBlt(dc, ps.paint.left, ps.paint.top, ps.paint.right - ps.paint.left, ps.paint.bottom - ps.paint.top, memory, ps.paint.left,
                                    ps.paint.top, SRCCOPY));
    line("paint.end", (DWORD)EndPaint(hwnd, &ps));
}

static void click(LONG x, LONG y) {
    RECT rect;
    fill(memory, x - 8, y - 8, x + 8, y + 8, color);
    rect.left = x - 8;
    rect.top = y - 8;
    rect.right = x + 8;
    rect.bottom = y + 8;
    line("click.invalidate", (DWORD)InvalidateRect(window, &rect, FALSE));
}

static void play(void) {
    WAVEFORMATEX format;
    DWORD i;
    MMRESULT result;
    format.format_tag = WAVE_FORMAT_PCM;
    format.channels = 1;
    format.samples_per_sec = 8000;
    format.avg_bytes_per_sec = 8000;
    format.block_align = 1;
    format.bits_per_sample = 8;
    format.size = 0;
    result = waveOutOpen(&wave, WAVE_MAPPER, &format, (DWORD_PTR)window, 0, CALLBACK_WINDOW);
    line("sound.open", result);
    if (result != 0) {
        return;
    }
    for (i = 0; i < SOUND_BYTES; i++) {
        sound[i] = (BYTE)((i / 10) % 2 != 0 ? 0xC0 : 0x40);
    }
    header.data = (char *)sound;
    header.buffer_length = SOUND_BYTES;
    header.flags = 0;
    header.loops = 0;
    line("sound.prepare", waveOutPrepareHeader(wave, &header, sizeof(WAVEHDR)));
    line("sound.write", waveOutWrite(wave, &header, sizeof(WAVEHDR)));
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    message(msg, wparam, lparam);
    switch (msg) {
    case WM_PAINT:
        paint(hwnd);
        return 0;
    case WM_LBUTTONDOWN:
        click((LONG)(short)(lparam & 0xFFFF), (LONG)(short)((DWORD)lparam >> 16));
        return 0;
    case WM_KEYDOWN:
        if (wparam == 'G') {
            color = RGB(0x00, 0xFF, 0x00);
            line("green.invalidate", (DWORD)InvalidateRect(hwnd, NULL, TRUE));
        } else if (wparam == 'S') {
            play();
        }
        return 0;
    case MM_WOM_DONE:
        line("sound.unprepare", waveOutUnprepareHeader(wave, &header, sizeof(WAVEHDR)));
        line("sound.close", waveOutClose(wave));
        return 0;
    case WM_ERASEBKGND:
        if (erases) {
            return 1;
        }
        break;
    case WM_DESTROY:
        PostQuitMessage(7);
        return 0;
    default:
        break;
    }
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    return result;
}

/* 入力が届くのを待ってから、列のメッセージを全て取り出して配る。 */
static void pump(const char *phase) {
    MSG msg;
    WaitForSingleObject(idle, 200);
    put(phase);
    put("\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

/* ウィンドウの DC の画素を読む。 */
static void pixels(const char *phase) {
    static const LONG points[][2] = {{0, 0}, {31, 21}, {40, 30}, {47, 37}, {48, 38}, {4, 4}, {120, 90}, {80, 100}, {159, 119}, {160, 120}};
    HDC dc = GetDC(window);
    DWORD i;
    put(phase);
    put(dc != NULL ? " dc=handle" : " dc=0");
    for (i = 0; i < sizeof(points) / sizeof(points[0]); i++) {
        put(" ");
        put_hex(GetPixel(dc, points[i][0], points[i][1]));
    }
    put("\r\n");
    line("release", (DWORD)ReleaseDC(window, dc));
}

static void key(WORD vk) {
    static INPUT inputs[2];
    DWORD i;
    for (i = 0; i < 2; i++) {
        inputs[i].type = INPUT_KEYBOARD;
        inputs[i].u.ki.vk = vk;
        inputs[i].u.ki.scan = 0;
        inputs[i].u.ki.flags = i == 0 ? 0 : KEYEVENTF_KEYUP;
        inputs[i].u.ki.time = 0;
        inputs[i].u.ki.extra = 0;
    }
    line("send", SendInput(2, inputs, sizeof(INPUT)));
}

/* カーソルを動かし、動いたことの WM_MOUSEMOVE を配ってからクリックする (動きとボタンの
 * WM_MOUSEMOVE の順が、届く時機で変わらないように)。 */
static void press(LONG x, LONG y) {
    static INPUT inputs[2];
    DWORD i;
    line("cursor", (DWORD)SetCursorPos(LEFT + x, TOP + y));
    pump("after.cursor");
    for (i = 0; i < 2; i++) {
        inputs[i].type = INPUT_MOUSE;
        inputs[i].u.mi.dx = 0;
        inputs[i].u.mi.dy = 0;
        inputs[i].u.mi.mouse_data = 0;
        inputs[i].u.mi.flags = i == 0 ? MOUSEEVENTF_LEFTDOWN : MOUSEEVENTF_LEFTUP;
        inputs[i].u.mi.time = 0;
        inputs[i].u.mi.extra = 0;
    }
    line("send", SendInput(2, inputs, sizeof(INPUT)));
}

/* `rect` を `erase` で無効にして、直ちに描かせる。 */
static void update(const char *name, LONG left, LONG top, LONG right, LONG bottom, BOOL erase) {
    RECT rect;
    rect.left = left;
    rect.top = top;
    rect.right = right;
    rect.bottom = bottom;
    put(name);
    put("\r\n");
    line("update.invalidate", (DWORD)InvalidateRect(window, &rect, erase));
    line("update", (DWORD)UpdateWindow(window));
}

static HBITMAP image(void) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = WIDTH;
    info.header.height = -HEIGHT;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    return CreateDIBSection(NULL, &info, DIB_RGB_COLORS, (LPVOID *)&bits, NULL, 0);
}

void entry(void) {
    WNDCLASSA wc;
    MSG msg;
    RECT rect;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gui: start\r\n");
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeGui";
    line("class", RegisterClassA(&wc) != 0);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, image());
    fill(memory, 0, 0, WIDTH, HEIGHT, BACKGROUND);
    window = CreateWindowExA(0, "SakeGui", "gui", WS_POPUP, LEFT, TOP, WIDTH, HEIGHT, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("window", window != NULL);
    /* 見せて前面にする間の活性化のメッセージは、前の実行のプロセスが前面だったかで変わる
     * (CI の実機: 前の実行が最後の入力を受けていると、ShowWindow は前面にせずに活性化し
     * (WM_NCACTIVATE が 0)、SetForegroundWindow が後で前面にする)。活性化の順は入力の
     * シナリオ (guest/input.c) が確かめるので、ここでは前面になった後の状態だけを書く。
     * このプロセスが最後の入力を受けたことにする (どのウィンドウにも意味の無い Shift)。 */
    quiet = 1;
    key(VK_SHIFT);
    pump("after.shift");
    /* カーソルはウィンドウの外 (前の実行の位置に依らない)。 */
    line("cursor.start", (DWORD)SetCursorPos(512, 384));
    line("show", (DWORD)ShowWindow(window, SW_SHOWNORMAL));
    pump("after.show");
    line("foreground", (DWORD)SetForegroundWindow(window));
    pump("after.foreground");
    quiet = 0;
    put(GetForegroundWindow() == window ? "foreground.window=self\r\n" : "foreground.window=other\r\n");
    put(GetFocus() == window ? "focus=self\r\n" : "focus=other\r\n");
    pixels("pixels.show");

    press(40, 30);
    pump("after.click");
    pixels("pixels.click");

    key('G');
    pump("after.green");
    pixels("pixels.green");

    press(120, 90);
    pump("after.click.green");
    pixels("pixels.click.green");

    rect.left = 70;
    rect.top = 90;
    rect.right = 90;
    rect.bottom = 110;
    fill(memory, 70, 90, 90, 110, RGB(0xFF, 0xFF, 0x00));
    line("update.invalidate", (DWORD)InvalidateRect(window, &rect, FALSE));
    line("update", (DWORD)UpdateWindow(window));
    line("update.again", (DWORD)UpdateWindow(window));
    pump("after.update");
    pixels("pixels.update");

    dc = GetDC(window);
    fill(dc, 0, 0, 8, 8, RGB(0x00, 0x00, 0xFF));
    line("direct.pixel", GetPixel(dc, 4, 4));
    line("direct.release", (DWORD)ReleaseDC(window, dc));
    pump("after.direct");
    pixels("pixels.direct");

    update("erase.unhandled", 10, 10, 20, 20, TRUE);
    erases = 1;
    update("erase.handled", 10, 10, 20, 20, TRUE);
    update("erase.handled.none", 10, 10, 20, 20, FALSE);
    erases = 0;
    update("erase.none", 10, 10, 20, 20, FALSE);

    /* 離れた二つの矩形: rcPaint は二つを囲み、描く範囲は二つだけか。 */
    fill(memory, 10, 50, 60, 60, RGB(0xFF, 0x00, 0xFF));
    rect.left = 10;
    rect.top = 50;
    rect.right = 20;
    rect.bottom = 60;
    line("apart.first", (DWORD)InvalidateRect(window, &rect, FALSE));
    rect.left = 50;
    rect.right = 60;
    line("apart.second", (DWORD)InvalidateRect(window, &rect, FALSE));
    line("apart.update", (DWORD)UpdateWindow(window));
    dc = GetDC(window);
    line("apart.left", GetPixel(dc, 15, 55));
    line("apart.gap", GetPixel(dc, 35, 55));
    line("apart.right", GetPixel(dc, 55, 55));
    line("apart.release", (DWORD)ReleaseDC(window, dc));

    line("sound.devices", waveOutGetNumDevs());
    key('S');
    pump("after.sound");
    pump("after.sound.done");

    line("destroy", (DWORD)DestroyWindow(window));
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        DispatchMessageA(&msg);
    }
    line("quit", (DWORD)msg.wparam);
    line("unregister", (DWORD)UnregisterClassA("SakeGui", wc.instance));
    put("gui: done\r\n");
    leave_keyboard_last();
    ExitProcess(42);
}
