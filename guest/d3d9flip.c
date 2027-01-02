/*
 * DISCARD の裏の面が二つと三つ、FLIP の裏の面が一つから三つの装置の Present の縦断シナリオ (d3d9)。裏の面が二つの装置 (窓に描く、DISCARD、裏の面二つ、D24X8、
 * D3DPRESENTFLAG_DISCARD_DEPTHSTENCIL、間隔なし) と、三つの装置で、0 番の裏の面を違う色で塗って Present する度に、全ての裏の面の
 * 画素と、窓の画素を書く。最後に矩形と領域を渡す Present を呼ぶ。
 */
#include "d3d9target.h"
#include "input.h"

static DWORD pixel_of(void *surface) {
    DWORD locked[2] = {0, 0};
    DWORD value = 0xDEADDEADu;
    if (SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)surface, (DWORD)memory) == 0
        && SLOT(CALL3, memory, SURFACE9_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10) == 0) {
        value = word_at((const BYTE *)locked[1], locked[0], 5, 9) & 0xFFFFFFu;
        SLOT(CALL0, memory, SURFACE9_UNLOCK_RECT)(memory);
    }
    return value;
}

static void show(const char *name, void *const *backs, DWORD count) {
    DWORD pixels[3];
    DWORD i;
    for (i = 0; i < count; i++) {
        pixels[i] = pixel_of(backs[i]);
    }
    d3d_words(name, 0, pixels, count);
}

/* 矩形か領域を渡す Present の戻り値と、裏の面と窓の画素。 */
static void parts(void *const *backs, DWORD count) {
    static const RECT source = {0, 0, 32, 48}, dest = {32, 0, 64, 48};
    static const struct {
        DWORD size, type, used, bytes;
        RECT bound, part;
    } region = {32, 1, 1, 16, {0, 0, 16, 48}, {0, 0, 16, 48}};
    const void *calls[3][3] = {{&source, NULL, NULL}, {NULL, &dest, NULL}, {NULL, NULL, &region}};
    DWORD i;
    for (i = 0; i < 3; i++) {
        HDC dc;
        SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 3, 0xFF336699u + i * 0x111111u, 0x3F800000u, 0);
        SetLastError(1234);
        line("part", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, (DWORD)calls[i][0], (DWORD)calls[i][1], 0, (DWORD)calls[i][2]));
        line("error", GetLastError());
        show("after", backs, count);
        dc = GetDC(window);
        line("left", GetPixel(dc, 5, 9));
        line("right", GetPixel(dc, 40, 30));
        ReleaseDC(window, dc);
    }
}

static void chain(DWORD swap, DWORD count) {
    static const DWORD COLORS[5] = {0xFF102030u, 0xFF80FF00u, 0xFF0080C0u, 0xFFFFFFFFu, 0xFF654321u};
    DWORD words[14];
    void *backs[3] = {NULL, NULL, NULL};
    void *again = NULL;
    HDC dc;
    DWORD i;
    line("swap", swap);
    line("chain", count);
    d3d_fill(words, 14, 0);
    words[0] = 64;
    words[1] = 48;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = count;
    words[6] = swap;
    words[7] = (DWORD)window;
    words[8] = 1;
    words[9] = 1;
    words[10] = 77;
    words[11] = 2;
    words[13] = 0x80000000u;
    line("device", SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x50, (DWORD)words, (DWORD)&dev));
    if (dev == NULL) {
        ExitProcess(1);
    }
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 64, 48, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&memory, 0);
    for (i = 0; i < count; i++) {
        line("back", SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, i, 0, (DWORD)&backs[i]));
    }
    for (i = 0; i < 5; i++) {
        SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 3, COLORS[i], 0x3F800000u, 0);
        show("cleared", backs, count);
        SetLastError(1234);
        line("present", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0));
        line("error", GetLastError());
        show("presented", backs, count);
        dc = GetDC(window);
        line("window", GetPixel(dc, 5, 9));
        ReleaseDC(window, dc);
        SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&again);
        line("same", (DWORD)(again == backs[0]));
        SLOT(CALL0, again, D3D9_RELEASE)(again);
    }
    parts(backs, count);
    for (i = 0; i < count; i++) {
        d3d_release("back.release", backs[i]);
    }
    d3d_release("memory.release", memory);
    d3d_release("dev.release", dev);
    dev = NULL;
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeD3d9flip"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9flip: start\r\n");
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d9flip", "d3d9", 0x80000000u, 0, 0, 64, 48, NULL, NULL, instance, NULL);
    ShowWindow(window, SW_SHOWNORMAL);
    d3d = Direct3DCreate9(32);
    chain(1, 2);
    chain(1, 3);
    chain(2, 1);
    chain(2, 2);
    chain(2, 3);
    d3d_release("d3d.release", d3d);
    put("d3d9flip: end\r\n");
    ExitProcess(42);
}
