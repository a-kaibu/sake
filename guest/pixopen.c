/*
 * opengl32 を先に読み込んだプロセスでの、画素の形式の関数の縦断シナリオ (gdi32 の関数だけを呼ぶ)。
 *
 * 載っていないときの gdi32 は呼ぶたびに opengl32 を読み込んで外すので (guest/pixfmt.c)、選んだ形式も、本当の失敗の番号も
 * 見えない。ここでは同じ問いを、載せる前・載せた後・外した後・載せ直した後に聞く。
 *
 * - early.<番号>: 載せる前の GetPixelFormat の答えが、どの呼び出しの後で変わるか。
 * - open.*: 載せた後の describe・set・get・swap。DC を取り直した後、別のビットマップを選んだ後。
 * - closed.*・again.*: 外した後と、載せ直した後。
 * - rule.<求め>: フラグ・二枚の面・奥行きの組の ChoosePixelFormat。
 *
 * 各行の前に最後のエラーを 0x1234 にする。
 */
#include "out.h"
#include "glcanvas.h"

#define MARK 0x1234u

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void * pixels);
IMPORT BOOL WINAPI FreeLibrary(HANDLE library);

static const char *stage = "early";

static void answer(const char *kind, const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(stage);
    put(".");
    put(kind);
    put(".");
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void request(PIXELFORMATDESCRIPTOR *want) {
    BYTE *bytes = (BYTE *)want;
    DWORD i;
    for (i = 0; i < sizeof *want; i++) {
        ((volatile BYTE *)bytes)[i] = 0;
    }
    want->size = sizeof *want;
    want->version = 1;
    want->flags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL;
    want->color_bits = 32;
}

static void get(const char *name, HDC dc) {
    SetLastError(MARK);
    answer("get", name, (DWORD)GetPixelFormat(dc));
}

static void describe(const char *name, HDC dc, int index, UINT size) {
    static BYTE buffer[128];
    SetLastError(MARK);
    answer("describe", name, (DWORD)DescribePixelFormat(dc, index, size, (PIXELFORMATDESCRIPTOR *)buffer));
}

static void describe_null(const char *name, HDC dc, int index) {
    SetLastError(MARK);
    answer("describe_null", name, (DWORD)DescribePixelFormat(dc, index, sizeof(PIXELFORMATDESCRIPTOR), NULL));
}

static void choose(const char *name, HDC dc) {
    PIXELFORMATDESCRIPTOR want;
    request(&want);
    SetLastError(MARK);
    answer("choose", name, (DWORD)ChoosePixelFormat(dc, &want));
}

static void set(const char *name, HDC dc, int index) {
    PIXELFORMATDESCRIPTOR want;
    request(&want);
    SetLastError(MARK);
    answer("set", name, (DWORD)SetPixelFormat(dc, index, &want));
    get(name, dc);
}

static void swap(const char *name, HDC dc) {
    SetLastError(MARK);
    answer("swap", name, (DWORD)SwapBuffers(dc));
}

static void rules(HDC dc) {
    static const DWORD flags[] = {0, PFD_SUPPORT_GDI, PFD_DRAW_TO_BITMAP, 0x20000000u, 0x40000000u, 0x60000000u, 0x80000000u, 0x2u};
    static const BYTE depths[] = {0, 8, 16, 24, 32, 64};
    PIXELFORMATDESCRIPTOR want;
    DWORD f;
    DWORD d;
    DWORD twice;
    DWORD alpha;
    for (f = 0; f < sizeof flags / sizeof flags[0]; f++) {
        for (twice = 0; twice < 2; twice++) {
            for (alpha = 0; alpha < 2; alpha++) {
                put("rule.");
                put_hex(flags[f] | twice | PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL);
                put(alpha ? ".alpha" : ".plain");
                for (d = 0; d < sizeof depths; d++) {
                    request(&want);
                    want.flags |= flags[f] | twice;
                    want.alpha_bits = alpha ? 8 : 0;
                    want.depth_bits = depths[d];
                    put(" ");
                    put_hex((DWORD)ChoosePixelFormat(dc, &want));
                }
                put("\r\n");
            }
        }
    }
}

static void all(const char *name, HDC dc) {
    get(name, dc);
    describe(name, dc, 1, sizeof(PIXELFORMATDESCRIPTOR));
    describe_null(name, dc, 1);
    choose(name, dc);
    swap(name, dc);
}

void entry(void) {
    HWND first;
    HWND second;
    HDC window;
    HDC other;
    HDC again;
    HDC screen;
    HDC memory;
    HDC dib;
    HDC dib_24;
    HBITMAP bitmap;
    HBITMAP bitmap_24;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("class", gl_class("SakePixOpen", 0x20u) != 0);
    first = gl_window("SakePixOpen");
    second = gl_window("SakePixOpen");
    window = GetDC(first);
    other = GetDC(second);
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(NULL);
    dib = gl_dib(32, 16, 16, &bitmap);
    dib_24 = gl_dib(24, 16, 16, &bitmap_24);

    get("first", window);
    describe("null", NULL, 1, sizeof(PIXELFORMATDESCRIPTOR));
    get("after_describe", window);
    choose("null", NULL);
    get("after_choose", window);
    swap("null", NULL);
    get("after_swap", window);
    swap("memory", memory);
    swap("dib", dib);
    get("after_swap_dib", window);
    set("null", NULL, 1);
    get("after_set", window);

    stage = "open";
    SetLastError(MARK);
    library = LoadLibraryA("opengl32.dll");
    answer("load", "library", library != NULL);
    all("null", NULL);
    set("null", NULL, 1);
    all("screen", screen);
    all("memory", memory);
    all("window", window);
    all("dib", dib);
    describe("zero", window, 0, sizeof(PIXELFORMATDESCRIPTOR));
    describe("past", window, 37, sizeof(PIXELFORMATDESCRIPTOR));
    describe("size_0", window, 1, 0);
    describe("size_39", window, 1, 39);
    describe("size_41", window, 1, 41);
    describe("past_size_39", window, 37, 39);
    describe_null("zero", window, 0);
    describe_null("past", window, 37);
    set("zero", window, 0);
    set("past", window, 37);
    set("bitmap_only", window, 13);
    set("double", window, 3);
    set("double_again", window, 3);
    set("double_other", window, 1);
    set("double_past", window, 37);
    set("double_bitmap_only", window, 13);
    set("single", other, 1);
    all("double", window);
    all("single", other);
    again = GetDC(first);
    get("second_dc", again);
    set("second_dc", again, 1);
    ReleaseDC(first, again);
    ReleaseDC(first, window);
    window = GetDC(first);
    get("reopened", window);
    set("memory", memory, 1);
    set("memory_1", memory, 33);
    set("dib_window_only", dib, 3);
    set("dib_other_depth", dib, 13);
    set("dib_past", dib, 37);
    set("dib", dib, 2);
    set("dib_again", dib, 2);
    set("dib_other", dib, 1);
    all("dib_set", dib);
    /* 形式を選んだ DC に別のビットマップを選び、形式を選んだビットマップを別の DC に選ぶ。 */
    SelectObject(dib, CreateBitmap(1, 1, 1, 1, NULL));
    SelectObject(dib_24, bitmap);
    get("other_dc", dib_24);
    set("other_dc", dib_24, 1);
    SelectObject(dib, bitmap_24);
    get("other_bitmap", dib);
    set("other_bitmap", dib, 13);
    swap("other_bitmap", dib);
    set("screen", screen, 1);
    swap("screen_set", screen);
    rules(window);

    stage = "closed";
    SetLastError(MARK);
    answer("load", "free", (DWORD)FreeLibrary(library));
    line("gone", GetModuleHandleA("opengl32.dll") == NULL);
    get("double", window);
    get("single", other);
    get("dib", dib);
    swap("double", window);

    stage = "again";
    library = LoadLibraryA("opengl32.dll");
    get("double", window);
    get("single", other);
    get("dib", dib);
    swap("double", window);
    set("double", window, 1);
    line("destroy", (DWORD)DestroyWindow(first));
    get("destroyed", window);
    describe("destroyed", window, 1, sizeof(PIXELFORMATDESCRIPTOR));
    put("pixopen: exit\r\n");
    ExitProcess(42);
}
