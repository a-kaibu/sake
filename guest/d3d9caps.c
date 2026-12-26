/*
 * Direct3D 9 のアダプターへの問いの縦断シナリオ (d3d9 の Direct3DCreate9 と IDirect3D9)。体験版 4907 (DXUT) は起動の
 * メニューと装置の列挙で、表示モード・GetDeviceCaps (HAL・REF・SW)・CheckDeviceType・CheckDeviceFormat・
 * CheckDepthStencilMatch・CheckDeviceMultiSampleType を順に問う。体験版 47d8 と e155 は同じ問いで続けるかを決める。
 *
 * CI の Windows の描画装置 (Microsoft Basic Render Driver) の答えを全て書く。
 */
#include "out.h"
#include "d3d9.h"

IMPORT HANDLE WINAPI MonitorFromWindow(HWND hwnd, DWORD flags);

static void *d3d;

static const DWORD display[] = {22, 21, 35, 23, 24, 25, 26, 20};
static const DWORD depths[] = {80, 73, 77, 75, 79, 71, 70, 82, 83, 15};

/* 型ごとに使い道と資源の形の問いをまとめた答え (成功は 0、NOTAVAILABLE は 1、NOAUTOGEN は 3、INVALIDCALL は 4、
 * INVALIDDEVICE は 5、他は 2)。 */
static const struct {
    DWORD usage;
    DWORD type;
} uses[] = {
    {0, 3}, {0, 1}, {0, 5}, {0, 4}, {1, 1}, {1, 3}, {2, 1}, {2, 3}, {0x200, 3}, {0x200, 1}, {0x400, 3}, {0x80000, 3},
    {0x80001, 1}, {0x20000, 3}, {0x40000, 3}, {0x10000, 3}, {0x4000, 3}, {0x100000, 3},
};

static const DWORD formats[] = {
    20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 40, 41, 50, 51, 52, 60, 61, 62, 63, 64, 67,
    70, 71, 73, 75, 77, 79, 80, 81, 82, 83, 100, 101, 102, 110, 111, 112, 113, 114, 115, 116, 117,
    0x31545844, 0x32545844, 0x33545844, 0x34545844, 0x35545844, 0x59565955, 0x32595559, 0x47424752, 0x42475247, 0x3154454D,
    0x36314c41, 0x36315220,
};

static char digit(DWORD hr) {
    if (hr == 0) {
        return '0';
    }
    if (hr == 0x8876086Au) {
        return '1';
    }
    if (hr == 0x8876086Cu) {
        return '4';
    }
    if (hr == 0x8876086Bu) {
        return '5';
    }
    return hr == 0x0876086Fu ? '3' : '2';
}

static void put_digits(char *digits, DWORD count) {
    digits[count] = 0;
    put(digits);
    put("\r\n");
}

/*
 * D3DADAPTER_IDENTIFIER9 (1100 バイト) の文字列と、NUL の後ろの初めのバイト、残りの語、構造体の後ろの語。DriverVersion の下位の語は
 * Windows の更新のたびに変わるので書かない。
 */
static void identifier(DWORD adapter, DWORD flags) {
    static const DWORD texts[] = {0, 512, 1024};
    static DWORD words[277];
    DWORD i, hr;
    d3d_fill(words, 277, 0xCCCCCCCCu);
    hr = SLOT(CALL3, d3d, D3D9_GET_ADAPTER_IDENTIFIER)(d3d, adapter, flags, (DWORD)words);
    put("identifier.");
    put_hex(adapter);
    put(" ");
    put_hex(flags);
    put("=");
    put_hex(hr);
    put("\r\n");
    for (i = 0; hr == 0 && i < 3; i++) {
        const char *text = (const char *)words + texts[i];
        DWORD end = 0;
        while (text[end] != 0) {
            end++;
        }
        put(" text=");
        put(text);
        put(" after=");
        put_hex((unsigned char)text[end + 1]);
        put("\r\n");
    }
    d3d_words(" numbers", hr, words + 265, 12);
}

static void modes(void) {
    DWORD i, k;
    for (i = 0; i < sizeof display / sizeof display[0]; i++) {
        DWORD count = SLOT(CALL2, d3d, D3D9_GET_ADAPTER_MODE_COUNT)(d3d, 0, display[i]);
        put("modes.");
        put_hex(display[i]);
        put(" count=");
        put_hex(count);
        put("\r\n");
        for (k = 0; k <= count && k < 200; k++) {
            DWORD mode[4];
            DWORD hr;
            d3d_fill(mode, 4, 0xCCCCCCCCu);
            hr = SLOT(CALL4, d3d, D3D9_ENUM_ADAPTER_MODES)(d3d, 0, display[i], k, (DWORD)mode);
            /* 失敗したときは初めの値の決まらない語を書くので、答えだけを出す。 */
            d3d_words(" mode", hr, mode, hr == 0 ? 4 : 0);
        }
    }
}

static void types(DWORD device) {
    DWORD i, k;
    char digits[64];
    for (i = 0; i < sizeof display / sizeof display[0]; i++) {
        for (k = 0; k < sizeof display / sizeof display[0]; k++) {
            digits[2 * k] = digit(SLOT(CALL5, d3d, D3D9_CHECK_DEVICE_TYPE)(d3d, 0, device, display[i], display[k], 0));
            digits[2 * k + 1] = digit(SLOT(CALL5, d3d, D3D9_CHECK_DEVICE_TYPE)(d3d, 0, device, display[i], display[k], 1));
        }
        put("type.");
        put_hex(device);
        put(" adapter=");
        put_hex(display[i]);
        put(" ");
        put_digits(digits, 2 * k);
    }
}

static void checks(DWORD device, DWORD adapter) {
    DWORD i, k;
    char digits[64];
    for (i = 0; i < sizeof formats / sizeof formats[0]; i++) {
        for (k = 0; k < sizeof uses / sizeof uses[0]; k++) {
            digits[k] = digit(SLOT(CALL6, d3d, D3D9_CHECK_DEVICE_FORMAT)(d3d, 0, device, adapter, uses[k].usage, uses[k].type, formats[i]));
        }
        put("format.");
        put_hex(device);
        put(" ");
        put_hex(adapter);
        put(" ");
        put_hex(formats[i]);
        put(" ");
        put_digits(digits, k);
    }
}

static void depth_match(DWORD device, DWORD adapter) {
    DWORD i, k;
    char digits[64];
    for (i = 0; i < sizeof display / sizeof display[0]; i++) {
        for (k = 0; k < sizeof depths / sizeof depths[0]; k++) {
            digits[k] = digit(SLOT(CALL5, d3d, D3D9_CHECK_DEPTH_STENCIL_MATCH)(d3d, 0, device, adapter, display[i], depths[k]));
        }
        put("depth.");
        put_hex(device);
        put(" ");
        put_hex(adapter);
        put(" ");
        put_hex(display[i]);
        put(" ");
        put_digits(digits, k);
    }
}

static void samples(DWORD device) {
    static const DWORD targets[] = {21, 22, 23, 35, 113, 80, 77, 75, 73, 20, 24, 25, 26, 31, 34, 36, 70, 71, 79, 82, 83, 111, 112, 114, 115, 116};
    DWORD i, k, windowed;
    for (i = 0; i < sizeof targets / sizeof targets[0]; i++) {
        for (windowed = 0; windowed < 2; windowed++) {
            put("samples.");
            put_hex(device);
            put(" ");
            put_hex(targets[i]);
            put(" ");
            put_hex(windowed);
            for (k = 0; k <= 16; k++) {
                char text[2];
                DWORD quality = 0xCCCCCCCCu;
                text[0] = digit(SLOT(CALL6, d3d, D3D9_CHECK_DEVICE_MULTI_SAMPLE_TYPE)(d3d, 0, device, targets[i], windowed, k, (DWORD)&quality));
                text[1] = 0;
                put(" ");
                put(text);
                put(",");
                put_hex(quality);
            }
            put("\r\n");
        }
    }
}

void entry(void) {
    static const DWORD versions[] = {0, 1, 31, 32, 33, 0x80000020u, 0x8000001Fu, 0x80000000u, 9, 120, 220};
    DWORD words[76];
    DWORD i, hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9caps: start\r\n");
    for (i = 0; i < sizeof versions / sizeof versions[0]; i++) {
        void *got;
        SetLastError(1234);
        got = Direct3DCreate9(versions[i]);
        put("create.");
        put_hex(versions[i]);
        put("=");
        put_hex((DWORD)(got != NULL));
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
        if (got != NULL) {
            d3d_release("release", got);
        }
    }
    d3d = Direct3DCreate9(32);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    line("adapters", SLOT(CALL0, d3d, D3D9_GET_ADAPTER_COUNT)(d3d));
    d3d_fill(words, 76, 0xCCCCCCCCu);
    hr = SLOT(CALL2, d3d, D3D9_GET_ADAPTER_DISPLAY_MODE)(d3d, 0, (DWORD)words);
    d3d_words("display", hr, words, 5);
    line("display.adapter1", SLOT(CALL2, d3d, D3D9_GET_ADAPTER_DISPLAY_MODE)(d3d, 1, (DWORD)words));
    identifier(0, 0);
    identifier(0, 2);
    identifier(0, 1);
    identifier(1, 0);
    line("monitor", (HANDLE)SLOT(CALL1, d3d, D3D9_GET_ADAPTER_MONITOR)(d3d, 0) == MonitorFromWindow(NULL, 1));
    line("monitor.adapter1", SLOT(CALL1, d3d, D3D9_GET_ADAPTER_MONITOR)(d3d, 1));
    line("modes.adapter1", SLOT(CALL2, d3d, D3D9_GET_ADAPTER_MODE_COUNT)(d3d, 1, D3DFMT_X8R8G8B8));
    modes();
    for (i = 0; i <= 5; i++) {
        d3d_fill(words, 76, 0xCCCCCCCCu);
        hr = SLOT(CALL3, d3d, D3D9_GET_DEVICE_CAPS)(d3d, 0, i, (DWORD)words);
        put("caps.");
        put_hex(i);
        d3d_words("", hr, words, 76);
    }
    line("mode.adapter1", SLOT(CALL4, d3d, D3D9_ENUM_ADAPTER_MODES)(d3d, 1, D3DFMT_X8R8G8B8, 0, (DWORD)words));
    line("type.adapter1", SLOT(CALL5, d3d, D3D9_CHECK_DEVICE_TYPE)(d3d, 1, 1, D3DFMT_X8R8G8B8, D3DFMT_X8R8G8B8, 1));
    line("format.adapter1", SLOT(CALL6, d3d, D3D9_CHECK_DEVICE_FORMAT)(d3d, 1, 1, D3DFMT_X8R8G8B8, 0, 3, D3DFMT_A8R8G8B8));
    line("depth.adapter1", SLOT(CALL5, d3d, D3D9_CHECK_DEPTH_STENCIL_MATCH)(d3d, 1, 1, D3DFMT_X8R8G8B8, D3DFMT_X8R8G8B8, 80));
    line("samples.adapter1", SLOT(CALL6, d3d, D3D9_CHECK_DEVICE_MULTI_SAMPLE_TYPE)(d3d, 1, 1, D3DFMT_X8R8G8B8, 1, 0, 0));
    line("caps.adapter1", SLOT(CALL3, d3d, D3D9_GET_DEVICE_CAPS)(d3d, 1, 1, (DWORD)words));
    for (i = 1; i <= 4; i++) {
        types(i);
    }
    for (i = 1; i <= 3; i++) {
        checks(i, D3DFMT_X8R8G8B8);
        checks(i, 23);
        depth_match(i, D3DFMT_X8R8G8B8);
        depth_match(i, 23);
        samples(i);
    }
    line("samples.null", SLOT(CALL6, d3d, D3D9_CHECK_DEVICE_MULTI_SAMPLE_TYPE)(d3d, 0, 1, D3DFMT_X8R8G8B8, 1, 0, 0));
    for (i = 0; i < sizeof display / sizeof display[0]; i++) {
        d3d_words("convert", SLOT(CALL4, d3d, D3D9_CHECK_DEVICE_FORMAT_CONVERSION)(d3d, 0, 1, display[i], D3DFMT_X8R8G8B8), &display[i], 1);
    }
    d3d_release("release", d3d);
    put("d3d9caps: end\r\n");
    ExitProcess(42);
}
