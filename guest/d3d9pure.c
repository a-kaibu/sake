/*
 * Direct3D 9 の pure な装置の縦断シナリオ (d3d9)。体験版 4907 は 800x600・24 ビットの深度・HARDWARE_VERTEXPROCESSING |
 * PUREDEVICE の窓の装置を作る。その組と、振る舞いの旗・深度の形式を変えた組で、作った装置の答え・面・Clear を書く。
 *
 * 番地とハンドルは書かず、同じかだけを書く。
 */
#include "out.h"
#include "d3d9.h"

IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

/* D3DPRESENT_PARAMETERS の組: 振る舞いの旗、幅、高さ、形式、数、出し方、深度の面、深度の形式、旗、間隔。 */
static const DWORD setups[][10] = {
    {0x50, 800, 600, 22, 2, 1, 1, 77, 2, 0x80000000u},
    {0x50, 800, 600, 22, 2, 1, 1, 75, 2, 0x80000000u},
    {0x54, 0, 0, 0, 0, 3, 1, 80, 0, 0},
    {0x40, 800, 600, 22, 1, 1, 1, 75, 0, 1},
    {0x24, 640, 480, 22, 1, 3, 1, 77, 0, 0},
    {0x50, 800, 600, 22, 1, 1, 1, 75, 0, 1},
    {0x50, 800, 600, 22, 1, 1, 1, 75, 0, 0},
    {0x50, 0, 0, 0, 0, 3, 1, 80, 0, 1},
};

static void *dev;

static DWORD count_of(void *object) {
    SLOT(CALL0, object, D3D9_ADD_REF)(object);
    return SLOT(CALL0, object, D3D9_RELEASE)(object);
}

static void desc(const char *name, void *surface) {
    DWORD words[8];
    DWORD hr;
    d3d_fill(words, 8, 0xCCCCCCCCu);
    hr = SLOT(CALL1, surface, SURFACE9_GET_DESC)(surface, (DWORD)words);
    d3d_words(name, hr, words, 8);
}

/* 出力先 `got` に書かれた物: NULL は 0、触っていなければ 2、他は 1。 */
static DWORD given(void *got) {
    return got == NULL ? 0u : (got == (void *)0xCCCCCCCCu ? 2u : 1u);
}

static void clear(const char *name, DWORD flags, DWORD color, DWORD stencil) {
    line(name, SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, flags, color, 0x3F800000u, stencil));
}

/* 描く先を SYSTEMMEM の面に写し、左上と右下の画素を書く。 */
static void pixels(void *target, DWORD w, DWORD h) {
    void *memory = NULL;
    DWORD got[2] = {0, 0};
    DWORD locked[2] = {0, 0};
    DWORD hr = SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, w, h, D3DFMT_X8R8G8B8, 2, (DWORD)&memory, 0);
    if (hr != 0) {
        line(" memory", hr);
        return;
    }
    line(" read", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)target, (DWORD)memory));
    hr = SLOT(CALL3, memory, SURFACE9_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10);
    if (hr == 0) {
        got[0] = *(DWORD *)locked[1];
        got[1] = *(DWORD *)(locked[1] + (h - 1) * locked[0] + 4 * (w - 1));
        SLOT(CALL0, memory, SURFACE9_UNLOCK_RECT)(memory);
    }
    d3d_words(" pixels", hr, got, 2);
    d3d_release(" memory.release", memory);
}

static void transforms(void) {
    static const DWORD scale[16] = {0x40000000u, 0, 0, 0, 0, 0x40000000u, 0, 0, 0, 0, 0x40000000u, 0, 0, 0, 0, 0x3F800000u};
    DWORD words[16];
    DWORD hr;
    d3d_fill(words, 16, 0xCCCCCCCCu);
    hr = SLOT(CALL2, dev, DEVICE9_GET_TRANSFORM)(dev, 256, (DWORD)words);
    d3d_words(" transform.first", hr, words, 16);
    line(" transform", SLOT(CALL2, dev, DEVICE9_SET_TRANSFORM)(dev, 256, (DWORD)scale));
    d3d_fill(words, 16, 0xCCCCCCCCu);
    hr = SLOT(CALL2, dev, DEVICE9_GET_TRANSFORM)(dev, 256, (DWORD)words);
    d3d_words(" transform.get", hr, words, 16);
}

static void run(void *d3d, HWND window, const DWORD *setup) {
    static const unsigned short control = 0x027F;
    DWORD words[16];
    DWORD hr;
    void *target = (void *)0xCCCCCCCCu;
    void *depth = (void *)0xCCCCCCCCu;
    void *back = (void *)0xCCCCCCCCu;
    void *block = (void *)0xCCCCCCCCu;
    d3d_fill(words, 14, 0);
    words[0] = setup[1];
    words[1] = setup[2];
    words[2] = setup[3];
    words[3] = setup[4];
    words[6] = setup[5];
    words[7] = (DWORD)window;
    words[8] = 1;
    words[9] = setup[6];
    words[10] = setup[7];
    words[11] = setup[8];
    words[13] = setup[9];
    __asm__ volatile("fldcw %0" : : "m"(control));
    line("setup", setup[0]);
    SetLastError(1234);
    dev = NULL;
    hr = SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, setup[0], (DWORD)words, (DWORD)&dev);
    line(" error", GetLastError());
    words[7] = (HWND)words[7] == window;
    d3d_words(" device", hr, words, 14);
    if (hr != 0) {
        return;
    }
    line(" cooperative", SLOT(CALL0, dev, DEVICE9_TEST_COOPERATIVE_LEVEL)(dev));
    hr = SLOT(CALL1, dev, DEVICE9_GET_CREATION_PARAMETERS)(dev, (DWORD)words);
    words[2] = (HWND)words[2] == window;
    d3d_words(" creation", hr, words, 4);
    line(" back", SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&back));
    line(" back.given", given(back));
    line(" target", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 0, (DWORD)&target));
    line(" target.given", given(target));
    line(" target.same", target == back);
    line(" depth", SLOT(CALL1, dev, DEVICE9_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&depth));
    line(" depth.given", given(depth));
    line(" dev.refs", count_of(dev));
    d3d_fill(words, 6, 0xCCCCCCCCu);
    hr = SLOT(CALL1, dev, DEVICE9_GET_VIEWPORT)(dev, (DWORD)words);
    d3d_words(" viewport", hr, words, 6);
    transforms();
    line(" block", SLOT(CALL2, dev, DEVICE9_CREATE_STATE_BLOCK)(dev, 1, (DWORD)&block));
    line(" block.given", given(block));
    if (given(block) == 1) {
        d3d_release(" block.release", block);
    }
    clear(" clear", 3, 0x002D32AAu, 0);
    if (given(back) == 1) {
        desc(" back.desc", back);
        pixels(back, setup[1] == 0 ? 640 : setup[1], setup[2] == 0 ? 480 : setup[2]);
        clear(" clear.stencil", 7, 0x00804020u, 1);
        pixels(back, setup[1] == 0 ? 640 : setup[1], setup[2] == 0 ? 480 : setup[2]);
        clear(" clear.only", 4, 0, 1);
        d3d_release(" back.release", back);
    }
    if (given(target) == 1) {
        d3d_release(" target.release", target);
    }
    if (given(depth) == 1) {
        desc(" depth.desc", depth);
        d3d_release(" depth.release", depth);
    }
    d3d_release(" release", dev);
}

void entry(void) {
    HINSTANCE instance;
    WNDCLASSA wc;
    HWND window;
    RECT client;
    void *d3d;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9pure: start\r\n");
    instance = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeD3d9pure";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeD3d9pure", "d3d9pure", 0x00CA0000u, 26, 26, 656, 519, NULL, NULL, instance, NULL);
    line("window", window != NULL);
    GetClientRect(window, &client);
    line("client.w", (DWORD)client.right);
    line("client.h", (DWORD)client.bottom);
    d3d = Direct3DCreate9(32);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    for (i = 0; i < sizeof setups / sizeof setups[0]; i++) {
        run(d3d, window, setups[i]);
    }
    d3d_release("d3d.release", d3d);
    put("d3d9pure: end\r\n");
    ExitProcess(42);
}
