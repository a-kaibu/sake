/*
 * 画素の形式の関数の縦断シナリオ (gdi32 の ChoosePixelFormat・DescribePixelFormat・GetPixelFormat・SetPixelFormat・
 * SwapBuffers)。機械に 3D の装置が無いので、opengl32 の「GDI Generic」の形式だけが見える。
 *
 * - module.<時>: opengl32.dll が載っているか (gdi32 は最初に要るときに自分で読み込む)。
 * - format.<番号>: ウィンドウの DC の全ての形式の 40 バイト。他の DC では、違う形式だけを differs.<DC>.<番号> に書く。
 * - describe.*: 番号の外、大きさ、NULL、DC でないハンドル。大きさは、書き換わった先頭と末尾も書く。
 * - choose.*: 求める値を一つずつ変えた答え。
 * - set.*・get.*・swap.*: 形式を選ぶ前と後、番号の外、同じ形式をもう一度、違う形式、DC を取り直した後。
 *
 * 各行の前に最後のエラーを 0x1234 にする。
 */
#include "out.h"
#include "glcanvas.h"

#define MARK 0x1234u
#define NOT_A_DC ((HDC)0x1234)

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

static void module(const char *when) {
    put("module.");
    line(when, GetModuleHandleA("opengl32.dll") != NULL);
}

static void fill(void *to, BYTE value, DWORD count) {
    volatile BYTE *bytes = to;
    DWORD i;
    for (i = 0; i < count; i++) {
        bytes[i] = value;
    }
}

static BOOL same(const void *a, const void *b, DWORD count) {
    const BYTE *left = a;
    const BYTE *right = b;
    DWORD i;
    for (i = 0; i < count; i++) {
        if (left[i] != right[i]) {
            return FALSE;
        }
    }
    return TRUE;
}

static void show_format(const char *kind, int index, const PIXELFORMATDESCRIPTOR *format) {
    const DWORD *words = (const DWORD *)format;
    int i;
    put(kind);
    put(".");
    put_hex((DWORD)index);
    for (i = 0; i < 10; i++) {
        put(" ");
        put_hex(words[i]);
    }
    put("\r\n");
}

static PIXELFORMATDESCRIPTOR window_formats[128];
static int window_count;

static void all_formats(HDC dc) {
    int i;
    SetLastError(MARK);
    window_count = DescribePixelFormat(dc, 1, sizeof(PIXELFORMATDESCRIPTOR), &window_formats[1]);
    answer("describe", "count", (DWORD)window_count);
    for (i = 1; i <= window_count && i < 128; i++) {
        DescribePixelFormat(dc, i, sizeof(PIXELFORMATDESCRIPTOR), &window_formats[i]);
        show_format("format", i, &window_formats[i]);
    }
}

static void differences(const char *name, HDC dc) {
    PIXELFORMATDESCRIPTOR format;
    int count;
    int i;
    SetLastError(MARK);
    count = DescribePixelFormat(dc, 1, sizeof format, &format);
    answer("differs", name, (DWORD)count);
    for (i = 1; i <= count; i++) {
        fill(&format, 0xCC, sizeof format);
        if (DescribePixelFormat(dc, i, sizeof format, &format) != count || i >= 128 || i > window_count ||
            !same(&format, &window_formats[i], sizeof format)) {
            show_format(name, i, &format);
        }
    }
}

static void describe(const char *name, HDC dc, int index, UINT size) {
    static BYTE buffer[128];
    int value;
    DWORD error;
    int first = -1;
    int last = -1;
    int i;
    fill(buffer, 0xCC, sizeof buffer);
    SetLastError(MARK);
    value = DescribePixelFormat(dc, index, size, (PIXELFORMATDESCRIPTOR *)buffer);
    error = GetLastError();
    for (i = 0; i < 128; i++) {
        if (buffer[i] != 0xCC) {
            first = first < 0 ? i : first;
            last = i;
        }
    }
    put("describe.");
    put(name);
    put("=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(error);
    put(" first=");
    put_hex((DWORD)first);
    put(" last=");
    put_hex((DWORD)last);
    put("\r\n");
}

static void describe_null(const char *name, HDC dc, int index, UINT size) {
    SetLastError(MARK);
    answer("describe_null", name, (DWORD)DescribePixelFormat(dc, index, size, NULL));
}

static void request(PIXELFORMATDESCRIPTOR *want) {
    fill(want, 0, sizeof *want);
    want->size = sizeof *want;
    want->version = 1;
    want->flags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL;
    want->color_bits = 24;
    want->depth_bits = 16;
}

static void choose(const char *name, DWORD value, HDC dc, const PIXELFORMATDESCRIPTOR *want) {
    PIXELFORMATDESCRIPTOR copy = *want;
    int got;
    DWORD error;
    SetLastError(MARK);
    got = ChoosePixelFormat(dc, &copy);
    error = GetLastError();
    put("choose.");
    put(name);
    put(".");
    put_hex(value);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    if (!same(&copy, want, sizeof copy)) {
        put(" written");
    }
    put("\r\n");
}

/* 求める値の、大きさ・版・フラグと、色から後のバイトを一つずつ変える。 */
static void choose_fields(HDC dc) {
    static const WORD sizes[] = {0, 1, 39, 41, 0xFFFF};
    static const BYTE values[] = {1, 8, 16, 24, 32, 64, 0xFF};
    static const char *const names[] = {"type", "color", "red", "red_shift", "green", "green_shift", "blue", "blue_shift", "alpha",
                                        "alpha_shift", "accum", "accum_red", "accum_green", "accum_blue", "accum_alpha", "depth",
                                        "stencil", "aux", "layer", "reserved"};
    PIXELFORMATDESCRIPTOR want;
    DWORD i;
    DWORD k;
    request(&want);
    choose("base", 0, dc, &want);
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        request(&want);
        want.size = sizes[i];
        choose("size", sizes[i], dc, &want);
        request(&want);
        want.version = sizes[i];
        choose("version", sizes[i], dc, &want);
    }
    for (i = 0; i < 32; i++) {
        request(&want);
        want.flags ^= 1u << i;
        choose("flags", want.flags, dc, &want);
        request(&want);
        want.flags = 1u << i;
        want.pixel_type = PFD_TYPE_COLORINDEX;
        want.color_bits = 8;
        choose("index_flags", want.flags, dc, &want);
    }
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        for (k = 0; k < sizeof values; k++) {
            request(&want);
            (&want.pixel_type)[i] = values[k];
            choose(names[i], values[k], dc, &want);
        }
    }
    for (i = 0; i < 3; i++) {
        request(&want);
        (&want.layer_mask)[i] = 0xFFFFFFFFu;
        choose("mask", i, dc, &want);
    }
    fill(&want, 0, sizeof want);
    choose("zero", 0, dc, &want);
    fill(&want, 0xFF, sizeof want);
    choose("ones", 0, dc, &want);
}

/* 実際のゲームが求める組。色・奥行き・型・二重の面・重ねと、ビットマップへの描画。 */
static void choose_grid(HDC dc) {
    static const BYTE colors[] = {0, 8, 16, 24, 32};
    static const BYTE depths[] = {0, 16, 24, 32};
    static const DWORD targets[] = {0, PFD_DRAW_TO_WINDOW, PFD_DRAW_TO_BITMAP};
    PIXELFORMATDESCRIPTOR want;
    DWORD c;
    DWORD d;
    DWORD t;
    DWORD other;
    for (t = 0; t < 3; t++) {
        for (c = 0; c < sizeof colors; c++) {
            for (d = 0; d < sizeof depths; d++) {
                for (other = 0; other < 8; other++) {
                    request(&want);
                    want.flags = PFD_SUPPORT_OPENGL | targets[t] | (other & 1 ? PFD_DOUBLEBUFFER : 0);
                    want.color_bits = colors[c];
                    want.depth_bits = depths[d];
                    want.alpha_bits = other & 2 ? 8 : 0;
                    want.accum_bits = other & 4 ? 32 : 0;
                    choose("grid", (t << 24) | ((DWORD)colors[c] << 16) | ((DWORD)depths[d] << 8) | other, dc, &want);
                }
            }
        }
    }
}

static void get(const char *name, HDC dc) {
    SetLastError(MARK);
    answer("get", name, (DWORD)GetPixelFormat(dc));
}

static void swap(const char *name, HDC dc) {
    SetLastError(MARK);
    answer("swap", name, (DWORD)SwapBuffers(dc));
}

static void set(const char *name, HDC dc, int index, const PIXELFORMATDESCRIPTOR *want) {
    SetLastError(MARK);
    answer("set", name, (DWORD)SetPixelFormat(dc, index, want));
    get(name, dc);
}

/* ビット数 bits の DIB で、どの番号の形式を選べるか。形式は一度しか選べないので、番号ごとに作り直す。 */
static void set_each(const char *name, int bits) {
    int i;
    for (i = 1; i <= window_count; i++) {
        HBITMAP bitmap;
        HDC dc = gl_dib(bits, 16, 16, &bitmap);
        BOOL ok;
        DWORD error;
        SetLastError(MARK);
        ok = SetPixelFormat(dc, i, &window_formats[i]);
        error = GetLastError();
        put("each.");
        put(name);
        put(".");
        put_hex((DWORD)i);
        put("=");
        put_hex((DWORD)ok);
        put(" error=");
        put_hex(error);
        put(" get=");
        put_hex((DWORD)GetPixelFormat(dc));
        put("\r\n");
        DeleteDC(dc);
        DeleteObject(bitmap);
    }
}

static void bad_handles(const char *name, HDC dc) {
    PIXELFORMATDESCRIPTOR want;
    request(&want);
    get(name, dc);
    describe(name, dc, 1, sizeof want);
    describe_null(name, dc, 1, sizeof want);
    choose(name, 0, dc, &want);
    set(name, dc, 1, &want);
    swap(name, dc);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND first;
    HWND second;
    HDC window;
    HDC other;
    HDC screen;
    HDC memory;
    HDC dib;
    HBITMAP bitmap;
    HBITMAP larger;
    HDC unused;
    int i;
    static const UINT sizes[] = {0, 1, 2, 39, 41, 100};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    request(&want);
    module("start");
    line("class", gl_class("SakeGl", 0x20u) != 0);
    line("class_shared", gl_class("SakeGlShared", 0) != 0);
    first = gl_window("SakeGl");
    second = gl_window("SakeGlShared");
    window = GetDC(first);
    other = GetDC(second);
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(NULL);
    dib = gl_dib(32, 16, 16, &bitmap);

    get("window", window);
    module("get");
    swap("window", window);
    module("swap");
    all_formats(window);
    module("describe");
    differences("shared", other);
    differences("screen", screen);
    differences("memory", memory);
    differences("dib", dib);

    describe("zero", window, 0, sizeof want);
    describe("minus", window, -1, sizeof want);
    describe("past", window, window_count + 1, sizeof want);
    describe("last", window, window_count, sizeof want);
    describe_null("zero", window, 0, sizeof want);
    describe_null("one", window, 1, sizeof want);
    describe_null("one_size_0", window, 1, 0);
    describe_null("past", window, window_count + 1, sizeof want);
    for (i = 0; i < 6; i++) {
        put("size ");
        put_hex(sizes[i]);
        put(" ");
        describe("size", window, 1, sizes[i]);
    }

    bad_handles("null", NULL);
    bad_handles("not_dc", NOT_A_DC);

    choose_fields(window);
    choose_grid(window);
    request(&want);
    choose("screen", 0, screen, &want);
    choose("memory", 0, memory, &want);
    choose("dib", 0, dib, &want);

    get("screen", screen);
    get("memory", memory);
    get("dib", dib);
    set("window_zero", window, 0, &want);
    set("window_minus", window, -1, &want);
    set("window_past", window, window_count + 1, &want);
    set("window_bitmap_only", window, 13, &want);
    set("window", window, 3, &want);
    set("window_again", window, 3, &want);
    set("window_other", window, 1, &want);
    set("window_past_after", window, window_count + 1, &want);
    swap("double", window);
    line("release", (DWORD)ReleaseDC(first, window));
    window = GetDC(first);
    get("window_reopened", window);
    set("shared_null", other, 1, NULL);
    swap("single", other);
    line("release", (DWORD)ReleaseDC(second, other));
    get("released", other);
    other = GetDC(second);
    get("shared_reopened", other);

    set("memory", memory, 1, &want);
    set("memory_mono", memory, 33, &want);
    set("dib_window_only", dib, 3, &want);
    set("dib", dib, 1, &want);
    set("dib_again", dib, 1, &want);
    set("dib_other", dib, 2, &want);
    swap("dib", dib);
    /* 別のビットマップを選んだ DC と、同じビットマップを選んだ別の DC。 */
    unused = gl_dib(24, 8, 8, &larger);
    get("dib_24", unused);
    DeleteDC(unused);
    SelectObject(dib, larger);
    get("dib_other_bitmap", dib);
    set("dib_other_bitmap", dib, 13, &want);
    SelectObject(memory, bitmap);
    get("bitmap_other_dc", memory);
    set("bitmap_other_dc", memory, 2, &want);

    set_each("32", 32);
    set_each("24", 24);
    set_each("16", 16);
    set_each("8", 8);
    set_each("4", 4);
    set_each("1", 1);
    set("screen", screen, 1, &want);
    swap("screen", screen);
    module("end");
    put("pixfmt: exit\r\n");
    ExitProcess(42);
}
