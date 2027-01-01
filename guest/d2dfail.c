/*
 * ウィンドウの描画先と合わせた描画先の、失敗や普段と違う状態の戻り値。隠れた、最小化した、無くなったウィンドウの
 * CheckWindowState と EndDraw と Resize、使い方と機能の度合いと形式を頼む IsSupported。
 */
#include "d2dtarget.h"

#define HIDE 0
#define MINIMIZE 6
#define RESTORE 9

IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

/* 使い方 0 から 3、機能の度合い、形式を頼んで、答えを一行の 0 と 1 に並べる。 */
static void supported(const char *name, void *target) {
    static const DWORD kinds[] = {0, 1, 2}, usages[] = {0, 1, 2, 3}, levels[] = {0, 0x9100, 0x9300, 0xA000, 0xB000};
    static const DWORD codes[] = {0, 28, 61, 87, 88}, alphas[] = {0, 1, 2, 3};
    DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0}, i, j, k;
    put(name);
    for (i = 0; i < 3; i++) {
        for (j = 0; j < 4; j++) {
            for (k = 0; k < 5; k++) {
                properties[0] = kinds[i];
                properties[5] = usages[j];
                properties[6] = levels[k];
                put(SLOT(CALL1, target, TARGET_IS_SUPPORTED)(target, (DWORD)properties) ? " 1" : " 0");
            }
        }
    }
    properties[0] = 0;
    properties[5] = 0;
    properties[6] = 0;
    put(" formats");
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 4; j++) {
            properties[1] = codes[i];
            properties[2] = alphas[j];
            put(SLOT(CALL1, target, TARGET_IS_SUPPORTED)(target, (DWORD)properties) ? " 1" : " 0");
        }
    }
    put("\r\n");
}

static void with_compatible(const char *name, void *target) {
    void *shared = UNTOUCHED;
    if (SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, 0, 0, 0, 1, (DWORD)&shared) == 0) {
        supported("compatible.gdi", shared);
        release_line("compatible.gdi.release", shared);
    }
    void *compatible = UNTOUCHED;
    supported(name, target);
    if (SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, 0, 0, 0, 0, (DWORD)&compatible) == 0) {
        supported(" compatible", compatible);
        release_line("compatible.release", compatible);
    }
}

/* 使い方と機能の度合いを指定して作ったウィンドウと DC の描画先が答えること。 */
static void made_so(DWORD usage, DWORD level) {
    DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0}, dc[7] = {0, 87, 1, 0, 0, 0, 0}, place[4], hr;
    void *made;
    place[0] = (DWORD)window;
    place[1] = 64;
    place[2] = 48;
    place[3] = 0;
    properties[5] = usage;
    properties[6] = level;
    words("made", properties, 7);
    hr = target_with(properties, place, &made);
    line("window.made", hr);
    if (hr == 0) {
        with_compatible("window", made);
        release_line("window.release", made);
    }
    dc[5] = usage;
    dc[6] = level;
    made = UNTOUCHED;
    hr = SLOT(CALL2, factory, FACTORY_CREATE_DC_RENDER_TARGET)(factory, (DWORD)dc, (DWORD)&made);
    line("dc.made", hr);
    if (hr == 0) {
        supported("dc", made);
        release_line("dc.release", made);
    }
}

static void state(const char *name, void *target) {
    line(name, SLOT(CALL0, target, TARGET_CHECK_WINDOW_STATE)(target));
}

static void draw(void *target) {
    begin(target);
    line("end", end(target));
}

/* 見せ方を変えるたびと、描くたびに、ウィンドウの状態を読む。 */
static void shown_as(const char *name, void *target, int command) {
    line(name, (DWORD)command);
    ShowWindow(window, command);
    state("changed", target);
    draw(target);
    state("drawn", target);
    draw(target);
    state("drawn.again", target);
}

static void occlusion(void *target) {
    static const DWORD size[2] = {32, 16}, other[2] = {48, 24};
    shown_as("hide", target, HIDE);
    ShowWindow(window, SW_SHOW);
    /* 最小化して描いた後、状態を読まずに戻すか、読んでから隠す。 */
    ShowWindow(window, MINIMIZE);
    draw(target);
    ShowWindow(window, RESTORE);
    state("unread.restored", target);
    state("unread.again", target);
    ShowWindow(window, MINIMIZE);
    draw(target);
    draw(target);
    ShowWindow(window, RESTORE);
    draw(target);
    state("redrawn", target);
    ShowWindow(window, MINIMIZE);
    state("redrawn.minimized", target);
    draw(target);
    state("redrawn.drawn", target);
    ShowWindow(window, HIDE);
    state("then.hidden", target);
    ShowWindow(window, SW_SHOW);
    state("then.shown", target);
    ShowWindow(window, RESTORE);
    state("then.restored", target);
    shown_as("show", target, SW_SHOW);
    shown_as("minimize", target, MINIMIZE);
    shown_as("restore", target, RESTORE);
    shown_as("minimize", target, MINIMIZE);
    ShowWindow(window, RESTORE);
    state("restored.undrawn", target);
    ShowWindow(window, MINIMIZE);
    state("minimized.undrawn", target);
    line("resize.minimized", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)size));
    state("resized", target);
    draw(target);
    state("resized.drawn", target);
    ShowWindow(window, RESTORE);
    state("restored", target);
    line("resize.restored", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)other));
    state("resized", target);
    draw(target);
    state("resized.drawn", target);
    /* 読まないまま戻して大きさを変えた後と、読んだ後にウィンドウを無くしたとき。 */
    ShowWindow(window, MINIMIZE);
    draw(target);
    ShowWindow(window, RESTORE);
    line("resize.unread", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)size));
    state("unread.resized", target);
    state("unread.resized.again", target);
    ShowWindow(window, MINIMIZE);
    draw(target);
    state("lost.read", target);
    line("destroy", DestroyWindow(window) != 0);
    state("destroyed", target);
    draw(target);
    state("destroyed.drawn", target);
    line("destroyed.resize", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)size));
    structure("destroyed.pixels", target, TARGET_GET_PIXEL_SIZE, 2);
    draw(target);
    state("destroyed.resized", target);
}

void entry(void) {
    void *target;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dfail");
    target = target_new();
    {
        static const DWORD usages[] = {0, 1, 2, 3}, levels[] = {0, 0x9100, 0xA000};
        DWORD i, j;
        for (i = 0; i < 4; i++) {
            for (j = 0; j < 3; j++) {
                made_so(usages[i], levels[j]);
            }
        }
    }
    occlusion(target);
    release_line("target.release", target);
    target_end("d2dfail");
    ExitProcess(42);
}
