/*
 * Direct3D 8 のアダプターへの問いの縦断シナリオ (d3d8 の Direct3DCreate8 と IDirect3D8)。
 *
 * CI の Windows の描画装置 (Microsoft Basic Render Driver) の答えを全て書く。形式の並びと答えの桁は d3d9caps.c と同じ。
 */
#include "out.h"
#include "d3d8.h"

IMPORT HANDLE WINAPI MonitorFromWindow(HWND hwnd, DWORD flags);

static void *d3d;

static const DWORD display[] = {22, 21, 23, 24, 25, 26, 20};
static const DWORD depths[] = {80, 73, 77, 75, 79, 71, 70};

/* 使い道。資源の形 (面 1・立体 2・テクスチャ 3・立体のテクスチャ 4・立方体のテクスチャ 5・頂点 6・番号 7) のそれぞれと組にして問う。 */
static const DWORD usages[] = {0, 1, 2, 3, 8, 0x10, 0x100, 0x200, 0x201, 0x202, 0x400, 0x4000};

/* 0 から 120 の番号の後に問う、四文字の形式。 */
static const DWORD fourccs[] = {
    0x31545844, 0x32545844, 0x33545844, 0x34545844, 0x35545844, 0x59565955, 0x32595559, 0x47424752, 0x42475247, 0x56555941,
    0x5A544E49, 0x36314644, 0x34324644, 0x5A574152, 0x4244564E, 0x5A534552, 0x4C4C554E, 0x31495441, 0x32495441, 0x434F5441,
    0x41535353, 0x41563252, 0x54534E49, 0x3231564E, 0x32315659, 0x30313050, 0x31544547, 0x34544547, 0x5348564E, 0x5548564E,
    0x5343564E, 0x36545844, 0xFFFFFFFF,
};
#define NUMBERED 121u
#define FORMATS (NUMBERED + sizeof fourccs / sizeof fourccs[0])

static char digit(DWORD hr) {
    switch (hr) {
    case 0:
        return '0';
    case 0x8876086Au:
        return '1';
    case 0x8876086Cu:
        return '4';
    case 0x8876086Bu:
        return '5';
    default:
        return '2';
    }
}

static void put_digits(char *digits, DWORD count) {
    digits[count] = 0;
    put(digits);
    put("\r\n");
}

/*
 * D3DADAPTER_IDENTIFIER8 (1068 バイト) の文字列と、NUL の後ろの初めのバイト、残りの語、構造体の後ろの語。DriverVersion の下位の語は
 * Windows の更新のたびに変わるので書かない。
 */
static void identifier(DWORD adapter, DWORD flags) {
    static DWORD words[270];
    DWORD i, hr;
    d3d_fill(words, 270, 0xCCCCCCCCu);
    hr = SLOT(CALL3, d3d, D3D8_GET_ADAPTER_IDENTIFIER)(d3d, adapter, flags, (DWORD)words);
    put("identifier.");
    put_hex(adapter);
    put(" ");
    put_hex(flags);
    put("=");
    put_hex(hr);
    put("\r\n");
    for (i = 0; hr == 0 && i < 2; i++) {
        const char *text = (const char *)words + 512 * i;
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
    if (hr != 0) {
        /* 失敗したときに構造体の初めから書かれるか。 */
        DWORD head[4];
        head[0] = words[0];
        head[1] = words[127];
        head[2] = words[128];
        head[3] = words[256];
        d3d_words(" head", hr, head, 4);
    }
    d3d_words(" numbers", hr, words + 257, 13);
}

/* X8R8G8B8 の表示の形。R5G6B5 の形がその後ろに同じ順で並ぶかは、同じ Windows でも実行によって違うので、続きがその並びか空かだけを書く。 */
static void modes(void) {
    static DWORD wide[64][4];
    DWORD count = SLOT(CALL1, d3d, D3D8_GET_ADAPTER_MODE_COUNT)(d3d, 0);
    DWORD first = 0;
    DWORD rest = 1;
    DWORD k;
    for (k = 0; k < count && k < 64; k++) {
        DWORD mode[5];
        DWORD hr;
        d3d_fill(mode, 5, 0xCCCCCCCCu);
        hr = SLOT(CALL3, d3d, D3D8_ENUM_ADAPTER_MODES)(d3d, 0, k, (DWORD)mode);
        if (mode[3] == 22) {
            DWORD i;
            d3d_words(" mode", hr, mode, 5);
            for (i = 0; i < 4; i++) {
                wide[k][i] = mode[i];
            }
            first++;
        } else {
            const DWORD *like = wide[k - first];
            rest = rest && hr == 0 && mode[3] == 23 && mode[0] == like[0] && mode[1] == like[1] && mode[2] == like[2];
        }
    }
    line("modes", first);
    line("modes.rest", rest && (count == first || count == 2 * first));
    d3d_fill(wide[0], 4, 0xCCCCCCCCu);
    k = SLOT(CALL3, d3d, D3D8_ENUM_ADAPTER_MODES)(d3d, 0, count, (DWORD)wide);
    d3d_words("mode.past", k, wide[0], 4);
}

static void types(DWORD device) {
    DWORD i, k;
    char digits[64];
    for (i = 0; i < sizeof display / sizeof display[0]; i++) {
        for (k = 0; k < sizeof display / sizeof display[0]; k++) {
            digits[2 * k] = digit(SLOT(CALL5, d3d, D3D8_CHECK_DEVICE_TYPE)(d3d, 0, device, display[i], display[k], 0));
            digits[2 * k + 1] = digit(SLOT(CALL5, d3d, D3D8_CHECK_DEVICE_TYPE)(d3d, 0, device, display[i], display[k], 1));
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
    DWORD i, k, type;
    char digits[128];
    for (i = 0; i < FORMATS; i++) {
        DWORD format = i < NUMBERED ? i : fourccs[i - NUMBERED];
        DWORD at = 0;
        for (k = 0; k < sizeof usages / sizeof usages[0]; k++) {
            for (type = 1; type <= 7; type++) {
                digits[at++] = digit(SLOT(CALL6, d3d, D3D8_CHECK_DEVICE_FORMAT)(d3d, 0, device, adapter, usages[k], type, format));
            }
        }
        put("format.");
        put_hex(device);
        put(" ");
        put_hex(adapter);
        put(" ");
        put_hex(format);
        put(" ");
        put_digits(digits, at);
    }
}

static void depth_match(DWORD device, DWORD adapter) {
    DWORD i, k;
    char digits[64];
    for (i = 0; i < sizeof display / sizeof display[0]; i++) {
        for (k = 0; k < sizeof depths / sizeof depths[0]; k++) {
            digits[k] = digit(SLOT(CALL5, d3d, D3D8_CHECK_DEPTH_STENCIL_MATCH)(d3d, 0, device, adapter, display[i], depths[k]));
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
    static const DWORD targets[] = {20, 21, 22, 23, 24, 25, 26, 70, 71, 73, 75, 77, 79, 80};
    DWORD i, k, windowed;
    char digits[64];
    for (i = 0; i < sizeof targets / sizeof targets[0]; i++) {
        for (windowed = 0; windowed < 2; windowed++) {
            for (k = 0; k <= 17; k++) {
                digits[k] = digit(SLOT(CALL5, d3d, D3D8_CHECK_DEVICE_MULTI_SAMPLE_TYPE)(d3d, 0, device, targets[i], windowed, k));
            }
            put("samples.");
            put_hex(device);
            put(" ");
            put_hex(targets[i]);
            put(" ");
            put_hex(windowed);
            put(" ");
            put_digits(digits, k);
        }
    }
}

void entry(void) {
    static const DWORD versions[] = {0, 1, 32, 119, 120, 121, 219, 220, 221, 0x80000078u, 0x800000DCu, 0x80000000u, 0xFFFFFFFFu};
    DWORD words[56];
    DWORD i, hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d8caps: start\r\n");
    for (i = 0; i < sizeof versions / sizeof versions[0]; i++) {
        void *got;
        SetLastError(1234);
        got = Direct3DCreate8(versions[i]);
        put("create.");
        put_hex(versions[i]);
        put("=");
        put_hex((DWORD)(got != NULL));
        /* 作れたときの最後のエラーは、同じ Windows でも実行によって 0 か ERROR_MOD_NOT_FOUND。 */
        if (got == NULL) {
            put(" error=");
            put_hex(GetLastError());
        }
        put("\r\n");
        if (got != NULL) {
            d3d_release("release", got);
        }
    }
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    d3d8_query("query.unknown", d3d, IID8_UNKNOWN);
    d3d8_query("query.d3d8", d3d, IID8_D3D);
    d3d8_query("query.device", d3d, IID8_DEVICE);
    line("adapters", SLOT(CALL0, d3d, D3D8_GET_ADAPTER_COUNT)(d3d));
    d3d_fill(words, 56, 0xCCCCCCCCu);
    hr = SLOT(CALL2, d3d, D3D8_GET_ADAPTER_DISPLAY_MODE)(d3d, 0, (DWORD)words);
    d3d_words("display", hr, words, 5);
    d3d_fill(words, 56, 0xCCCCCCCCu);
    hr = SLOT(CALL2, d3d, D3D8_GET_ADAPTER_DISPLAY_MODE)(d3d, 1, (DWORD)words);
    d3d_words("display.adapter1", hr, words, 5);
    identifier(0, 0);
    identifier(0, 2);
    identifier(0, 1);
    identifier(0, 4);
    identifier(1, 0);
    line("monitor", (HANDLE)SLOT(CALL1, d3d, D3D8_GET_ADAPTER_MONITOR)(d3d, 0) == MonitorFromWindow(NULL, 1));
    line("monitor.adapter1", SLOT(CALL1, d3d, D3D8_GET_ADAPTER_MONITOR)(d3d, 1));
    line("modes.adapter1", SLOT(CALL1, d3d, D3D8_GET_ADAPTER_MODE_COUNT)(d3d, 1));
    modes();
    for (i = 0; i <= 5; i++) {
        d3d_fill(words, 56, 0xCCCCCCCCu);
        hr = SLOT(CALL3, d3d, D3D8_GET_DEVICE_CAPS)(d3d, 0, i, (DWORD)words);
        put("caps.");
        put_hex(i);
        d3d_words("", hr, words, 56);
    }
    line("mode.adapter1", SLOT(CALL3, d3d, D3D8_ENUM_ADAPTER_MODES)(d3d, 1, 0, (DWORD)words));
    line("type.adapter1", SLOT(CALL5, d3d, D3D8_CHECK_DEVICE_TYPE)(d3d, 1, 1, D3DFMT_X8R8G8B8, D3DFMT_X8R8G8B8, 1));
    line("format.adapter1", SLOT(CALL6, d3d, D3D8_CHECK_DEVICE_FORMAT)(d3d, 1, 1, D3DFMT_X8R8G8B8, 0, 3, D3DFMT_A8R8G8B8));
    line("depth.adapter1", SLOT(CALL5, d3d, D3D8_CHECK_DEPTH_STENCIL_MATCH)(d3d, 1, 1, D3DFMT_X8R8G8B8, D3DFMT_X8R8G8B8, 80));
    line("samples.adapter1", SLOT(CALL5, d3d, D3D8_CHECK_DEVICE_MULTI_SAMPLE_TYPE)(d3d, 1, 1, D3DFMT_X8R8G8B8, 1, 0));
    d3d_fill(words, 56, 0xCCCCCCCCu);
    hr = SLOT(CALL3, d3d, D3D8_GET_DEVICE_CAPS)(d3d, 1, 1, (DWORD)words);
    d3d_words("caps.adapter1", hr, words, 3);
    line("register.null", SLOT(CALL1, d3d, D3D8_REGISTER_SOFTWARE_DEVICE)(d3d, 0));
    for (i = 0; i <= 4; i++) {
        types(i);
    }
    for (i = 1; i <= 3; i++) {
        checks(i, D3DFMT_X8R8G8B8);
        checks(i, 23);
        checks(i, D3DFMT_A8R8G8B8);
        depth_match(i, D3DFMT_X8R8G8B8);
        depth_match(i, 23);
        samples(i);
    }
    d3d_release("release", d3d);
    put("d3d8caps: end\r\n");
    ExitProcess(42);
}
