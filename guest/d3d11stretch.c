/* 裏の面と寸法の違うウィンドウへの Present が、窓にどの画素を出すか。 */
#include "user.h"
#include "d3d11.h"
#include "gdi.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT DWORD WINAPI D3D11CreateDeviceAndSwapChain(void *adapter, DWORD type, HANDLE software, DWORD flags, const DWORD *levels, DWORD count, DWORD sdk, const DWORD *desc, void **chain, void **device, DWORD *level, void **context);

typedef DWORD(WINAPI *PRESENT)(void *chain, DWORD interval, DWORD flags);
typedef DWORD(WINAPI *GET_BUFFER)(void *chain, DWORD index, const IID *iid, void **out);
typedef void(WINAPI *UPDATE_CALL)(void *context, void *resource, DWORD sub, const void *box, const void *data, DWORD row, DWORD depth);

static const IID IID_TEXTURE2D = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};

static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
}

static void try(DWORD effect, DWORD wide, DWORD high, DWORD across, DWORD down, DWORD smooth) {
    static const DWORD LEVELS[] = {0xb000};
    static DWORD words[15], pixels[64 * 48];
    void *chain = NULL, *device = NULL, *context = NULL, *back = NULL;
    HWND window;
    HDC dc;
    DWORD x, y;
    window = CreateWindowExA(0x8, "stretch", "", 0x80000000u, 0, 0, across, down, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(window, 5);
    words[0] = wide;
    words[1] = high;
    words[4] = 28;
    words[7] = 1;
    words[9] = 0x20;
    words[10] = 2;
    words[11] = (DWORD)window;
    words[12] = 1;
    words[13] = effect;
    put_value("effect", effect);
    put_value("wide", wide);
    put_value("high", high);
    put_value("across", across);
    put_value("down", down);
    put_value("smooth", smooth);
    put_value("make", D3D11CreateDeviceAndSwapChain(NULL, 5, NULL, 0, LEVELS, 1, 7, words, &chain, &device, NULL, &context));
    done();
    for (y = 0; y < high; y++) {
        for (x = 0; x < wide; x++) {
            /* smooth は隣と 1 ずつ変わる傾き (重みが読める)、他は隣と大きく違う色。 */
            DWORD red = smooth ? (x * 255 / (wide - 1)) : ((x * 97 + y * 13) & 255);
            DWORD green = smooth ? (y * 255 / (high - 1)) : ((x * 31 + y * 151) & 255);
            DWORD blue = ((x + y) & 1) ? 255 : 0;
            pixels[y * wide + x] = 0xff000000u | (blue << 16) | (green << 8) | red;
        }
    }
    SLOT(GET_BUFFER, chain, 9)(chain, 0, &IID_TEXTURE2D, &back);
    SLOT(UPDATE_CALL, context, CONTEXT2_UPDATE_SUBRESOURCE)(context, back, 0, NULL, pixels, wide * 4, 0);
    pump();
    put_value("present", SLOT(PRESENT, chain, 8)(chain, 0, 0));
    done();
    pump();
    Sleep(300);
    dc = GetDC(window);
    for (y = 0; y < down; y++) {
        for (x = 0; x < across; x++) {
            put_value("p", GetPixel(dc, (int)x, (int)y));
        }
        done();
    }
    ReleaseDC(window, dc);
    SLOT(COUNT, back, RELEASE)(back);
    SLOT(COUNT, context, RELEASE)(context);
    SLOT(COUNT, chain, RELEASE)(chain);
    SLOT(COUNT, device, RELEASE)(device);
    DestroyWindow(window);
    pump();
}

void entry(void) {
    static WNDCLASSA wc;
    DWORD effect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "stretch";
    RegisterClassA(&wc);
    for (effect = 0; effect <= 4; effect++) {
        if (effect == 2) {
            continue;
        }
        try(effect, 4, 3, 16, 12, 0);
        try(effect, 4, 3, 10, 7, 0);
        try(effect, 5, 4, 13, 11, 1);
        try(effect, 16, 12, 7, 5, 1);
        try(effect, 12, 9, 6, 9, 0);
        try(effect, 8, 6, 8, 6, 0);
    }
    ExitProcess(42);
}
