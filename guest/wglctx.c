/*
 * 描画の文脈の縦断シナリオ (opengl32 の wgl の関数)。機械に 3D の装置が無いので「GDI Generic」の実装だけが答える。
 *
 * - create.*: 形式を選んでいない DC、NULL、DC でないハンドル、ウィンドウ、DIB のメモリ DC から作る。
 * - current.*: 文脈を今のものにする・外す。続く context と dc は、今の文脈と DC が渡したものか (0 無し、1 同じ、2 別)。
 * - delete.*: 今の文脈、別のスレッドの今の文脈、消した文脈、NULL。
 * - thread.*: 別のスレッドで今のものにした文脈を、こちらのスレッドで使う。スレッドが終わった後。
 * - pf.*・layer.*・palette.*・share.*・copy.*・swap.*: opengl32 自身の画素の形式と、重ねの面と、共有と入れ替え。
 *
 * 各行の前に最後のエラーを 0x1234 にする。
 */
#include "out.h"
#include "glcanvas.h"
#include "wgl.h"

#define MARK 0x1234u
#define BAD ((void *)0x1234)
#define INFINITE 0xFFFFFFFFu

static void answer(const char *kind, const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(kind);
    put(".");
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void now(const char *name, HDC dc, HGLRC context) {
    HGLRC got;
    HDC got_dc;
    DWORD context_error;
    DWORD dc_error;
    SetLastError(MARK);
    got = wglGetCurrentContext();
    context_error = GetLastError();
    SetLastError(MARK);
    got_dc = wglGetCurrentDC();
    dc_error = GetLastError();
    put("now.");
    put(name);
    put(" context=");
    put_hex(got == NULL ? 0 : got == context ? 1 : 2);
    put(" error=");
    put_hex(context_error);
    put(" dc=");
    put_hex(got_dc == NULL ? 0 : got_dc == dc ? 1 : 2);
    put(" error=");
    put_hex(dc_error);
    put("\r\n");
}

static HGLRC create(const char *name, HDC dc) {
    HGLRC context;
    SetLastError(MARK);
    context = wglCreateContext(dc);
    answer("create", name, context != NULL);
    return context;
}

static void current(const char *name, HDC dc, HGLRC context) {
    SetLastError(MARK);
    answer("current", name, (DWORD)wglMakeCurrent(dc, context));
    now(name, dc, context);
}

static void delete(const char *name, HGLRC context) {
    SetLastError(MARK);
    answer("delete", name, (DWORD)wglDeleteContext(context));
}

static void select(const char *name, HDC dc, int index) {
    PIXELFORMATDESCRIPTOR format;
    SetLastError(MARK);
    DescribePixelFormat(dc, index, sizeof format, &format);
    SetLastError(MARK);
    answer("select", name, (DWORD)SetPixelFormat(dc, index, &format));
}

typedef struct {
    HDC dc;
    HGLRC context;
    HANDLE made;
    HANDLE leave;
    BOOL release;
} Shared;

static DWORD WINAPI worker(LPVOID parameter) {
    Shared *shared = parameter;
    now("thread_start", shared->dc, shared->context);
    current("thread", shared->dc, shared->context);
    SetEvent(shared->made);
    WaitForSingleObject(shared->leave, INFINITE);
    now("thread_end", shared->dc, shared->context);
    if (shared->release) {
        current("thread_release", NULL, NULL);
    }
    return 0;
}

static void on_thread(HDC dc, HDC other, HGLRC context, HGLRC second, BOOL release) {
    Shared shared;
    HANDLE thread;
    DWORD id;
    shared.dc = dc;
    shared.context = context;
    shared.made = CreateEventA(NULL, FALSE, FALSE, NULL);
    shared.leave = CreateEventA(NULL, FALSE, FALSE, NULL);
    shared.release = release;
    thread = CreateThread(NULL, 0, worker, &shared, 0, &id);
    WaitForSingleObject(shared.made, INFINITE);
    now("while_other", dc, context);
    current("busy", dc, context);
    current("busy_other_dc", other, context);
    current("busy_not_dc", BAD, context);
    current("busy_null_dc", NULL, context);
    current("same_dc_second_context", dc, second);
    current("none", NULL, NULL);
    delete("busy", context);
    SetEvent(shared.leave);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    CloseHandle(shared.made);
    CloseHandle(shared.leave);
    current("after_thread", dc, context);
    current("none", NULL, NULL);
}

static void formats(const char *name, HDC dc) {
    PIXELFORMATDESCRIPTOR format;
    int count;
    SetLastError(MARK);
    count = wglDescribePixelFormat(dc, 1, sizeof format, &format);
    answer("pf.describe", name, (DWORD)count);
    SetLastError(MARK);
    answer("pf.describe_past", name, (DWORD)wglDescribePixelFormat(dc, 37, sizeof format, &format));
    SetLastError(MARK);
    answer("pf.describe_null", name, (DWORD)wglDescribePixelFormat(dc, 1, sizeof format, NULL));
    SetLastError(MARK);
    answer("pf.choose", name, (DWORD)wglChoosePixelFormat(dc, &format));
    SetLastError(MARK);
    answer("pf.get", name, (DWORD)wglGetPixelFormat(dc));
}

static void layers(const char *name, HDC dc) {
    static const int planes[] = {-1, 0, 1, 15};
    BYTE layer[32];
    COLORREF colors[4] = {1, 2, 3, 4};
    int i;
    for (i = 0; i < 4; i++) {
        HGLRC context;
        put("plane ");
        put_hex((DWORD)planes[i]);
        put("\r\n");
        SetLastError(MARK);
        answer("layer.describe", name, (DWORD)wglDescribeLayerPlane(dc, 1, planes[i], sizeof layer, layer));
        SetLastError(MARK);
        answer("layer.describe_past", name, (DWORD)wglDescribeLayerPlane(dc, 99, planes[i], sizeof layer, layer));
        SetLastError(MARK);
        answer("palette.get", name, (DWORD)wglGetLayerPaletteEntries(dc, planes[i], 0, 4, colors));
        SetLastError(MARK);
        answer("palette.set", name, (DWORD)wglSetLayerPaletteEntries(dc, planes[i], 0, 4, colors));
        SetLastError(MARK);
        answer("palette.realize", name, (DWORD)wglRealizeLayerPalette(dc, planes[i], TRUE));
        SetLastError(MARK);
        context = wglCreateLayerContext(dc, planes[i]);
        answer("layer.create", name, context != NULL);
        if (context != NULL) {
            delete("layer", context);
        }
    }
}

static void swaps(const char *name, HDC dc) {
    static const UINT planes[] = {0, 1, 2, 3, 0x10000, 0x10001, 0xFFFFFFFFu};
    int i;
    SetLastError(MARK);
    answer("swap.buffers", name, (DWORD)wglSwapBuffers(dc));
    for (i = 0; i < 7; i++) {
        put("planes ");
        put_hex(planes[i]);
        put(" ");
        SetLastError(MARK);
        answer("swap.layer", name, (DWORD)wglSwapLayerBuffers(dc, planes[i]));
    }
}

static void multiple(HDC a, HDC b) {
    WGLSWAP swaps[17];
    int i;
    for (i = 0; i < 17; i++) {
        swaps[i].dc = i == 1 ? NULL : i == 2 ? b : a;
        swaps[i].flags = i == 3 ? 0 : 1;
    }
    for (i = 0; i <= 17; i++) {
        put("count ");
        put_hex((DWORD)i);
        put(" ");
        SetLastError(MARK);
        answer("swap", "multiple", wglSwapMultipleBuffers((UINT)i, swaps));
    }
}

/* 一つだけの入れ替えの、DC とフラグの組。 */
static void one_swap(const char *name, HDC dc) {
    static const UINT flags[] = {0, 1, 2, 3, 0x10000, 0xFFFFFFFFu};
    WGLSWAP swap;
    int i;
    for (i = 0; i < 6; i++) {
        put("flags ");
        put_hex(flags[i]);
        put(" ");
        swap.dc = dc;
        swap.flags = flags[i];
        SetLastError(MARK);
        answer("swap.one", name, wglSwapMultipleBuffers(1, &swap));
    }
}

static void pairs(const char *name, HGLRC from, HGLRC to) {
    SetLastError(MARK);
    answer("copy", name, (DWORD)wglCopyContext(from, to, 0xFFFFFFFFu));
    SetLastError(MARK);
    answer("copy_nothing", name, (DWORD)wglCopyContext(from, to, 0));
    SetLastError(MARK);
    /* 同じ文脈どうしの wglShareLists は、Windows ではその場で不正なアドレスに触れて落ちる。 */
    if (from != to || from == NULL || from == BAD) {
        answer("share", name, (DWORD)wglShareLists(from, to));
    }
}

void entry(void) {
    HWND first;
    HWND second;
    HDC window;
    HDC other;
    HDC again;
    HDC dib;
    HDC dib_other;
    HBITMAP bitmap;
    HBITMAP bitmap_other;
    HGLRC a;
    HGLRC b;
    HGLRC c;
    HGLRC d;
    HGLRC e;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("class", gl_class("SakeWgl", 0x20u) != 0);
    first = gl_window("SakeWgl");
    second = gl_window("SakeWgl");
    window = GetDC(first);
    other = GetDC(second);
    dib = gl_dib(32, 16, 16, &bitmap);
    dib_other = gl_dib(24, 16, 16, &bitmap_other);

    now("start", window, NULL);
    current("none_at_start", NULL, NULL);
    create("null", NULL);
    create("not_dc", BAD);
    create("no_format", window);
    create("dib_no_format", dib);
    formats("before", window);
    formats("null", NULL);
    layers("before", window);
    layers("null", NULL);
    swaps("before", window);
    swaps("null", NULL);
    swaps("dib_before", dib);
    one_swap("before", window);
    one_swap("null", NULL);
    one_swap("dib_before", dib);

    select("window", window, 3);
    select("other", other, 1);
    select("dib", dib, 1);
    select("dib_other", dib_other, 13);
    a = create("window", window);
    b = create("window_second", window);
    c = create("other", other);
    d = create("dib", dib);
    e = create("dib_other", dib_other);
    line("different", a != b && b != c && a != c && d != e);

    current("dc_only", window, NULL);
    current("context_only", NULL, a);
    current("not_dc", BAD, a);
    current("not_context", window, BAD);
    current("window", window, a);
    current("window", window, a);
    current("not_context_while", window, BAD);
    current("not_dc_while", BAD, a);
    current("second", window, b);
    current("other_format", other, a);
    current("back", window, a);
    current("dib_other_format", dib, a);
    current("dc_only_while", window, NULL);
    current("back", window, a);
    current("release", NULL, NULL);
    current("dib", dib, d);
    current("dib_other", dib_other, e);
    current("dib_mixed", dib, e);
    current("release", NULL, NULL);

    formats("after", window);
    layers("after", window);
    layers("dib", dib);
    swaps("double", window);
    swaps("single", other);
    swaps("dib", dib);
    multiple(window, other);
    one_swap("double", window);
    one_swap("single", other);
    one_swap("dib", dib);
    SetLastError(MARK);
    answer("layer.describe", "format_0", (DWORD)wglDescribeLayerPlane(window, 0, 0, 0, NULL));

    /* 同じウィンドウの別の DC。 */
    again = GetDC(first);
    current("same_window_other_dc", again, a);
    current("release", NULL, NULL);

    current("window", window, a);
    on_thread(other, window, c, b, TRUE);
    on_thread(other, window, c, b, FALSE);
    current("window", window, a);

    pairs("null", NULL, NULL);
    pairs("bad", BAD, BAD);
    pairs("to_null", a, NULL);
    pairs("from_null", NULL, b);
    pairs("self", a, a);
    pairs("other_format", b, c);
    pairs("second", a, b);
    pairs("second_again", a, b);
    pairs("back", b, a);
    pairs("to_current", b, a);

    delete("null", NULL);
    delete("bad", BAD);
    delete("current", a);
    now("deleted", window, a);
    delete("again", a);
    current("deleted", window, a);
    pairs("deleted", a, b);
    current("second", window, b);
    line("release_dc", (DWORD)ReleaseDC(first, window));
    now("released_dc", window, b);
    line("destroy", (DWORD)DestroyWindow(first));
    now("destroyed", window, b);
    current("destroyed", window, b);
    current("none", NULL, NULL);
    current("destroyed_again", window, b);
    delete("second", b);
    delete("other", c);
    current("dib", dib, d);
    line("delete_dc", (DWORD)DeleteDC(dib));
    now("deleted_dc", dib, d);
    current("deleted_dc", dib, d);
    delete("dib", d);
    now("end", dib, d);
    delete("dib_other", e);
    put("wglctx: exit\r\n");
    ExitProcess(42);
}
