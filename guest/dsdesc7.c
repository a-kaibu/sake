/*
 * DirectSoundCreate の装置 (DSOUND.dll の序数 1) に DirectX 7 の 0x24 バイトの DSBUFFERDESC を渡す縦の測定 (体験版 0b71、椎名里緒の
 * 作り方): 一次バッファの旗 (DSBCAPS_GLOBALFOCUS などとの組) の行列、二次バッファと GetCaps・IDirectSoundBuffer8 の照会・複製、
 * 他の大きさの答え。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

static const GUID IID_DSB8 = {0x6825a449, 0x7524, 0x4d82, {0x92, 0x0f, 0x50, 0xe3, 0x6a, 0xb3, 0xab, 0x1e}};

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *DSCREATE)(const void *guid, void **out, void *outer);
typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *RELF)(void *self);
typedef DWORD(WINAPI *ADDF)(void *self);
typedef HRESULT(WINAPI *COOP)(void *self, HWND hwnd, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, void *desc, void **out, void *outer);
typedef HRESULT(WINAPI *GETFMT)(void *self, void *wfx, DWORD size, DWORD *written);
typedef HRESULT(WINAPI *SETFMT)(void *self, const void *wfx);
typedef HRESULT(WINAPI *GETBCAPS)(void *self, void *caps);
typedef HRESULT(WINAPI *GETDWORD)(void *self, DWORD *out);
typedef HRESULT(WINAPI *DUPFN)(void *self, void *buffer, void **out);

static void poke16(void *bytes, DWORD at, DWORD value) {
    WORD *p = (WORD *)((BYTE *)bytes + at);
    *p = (WORD)value;
}

static void poke32(void *bytes, DWORD at, DWORD value) {
    DWORD *p = (DWORD *)((BYTE *)bytes + at);
    *p = value;
}

static DWORD peek32(const void *bytes, DWORD at) {
    return *(const DWORD *)((const BYTE *)bytes + at);
}

static void caps_row(void *buf, const char *name) {
    BYTE caps[0x14];
    DWORD i;
    HRESULT hr;
    for (i = 0; i < sizeof caps; i++) {
        caps[i] = 0;
    }
    poke32(caps, 0, 0x14);
    hr = ((GETBCAPS)(*(void ***)buf)[3])(buf, caps);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" flags=");
    put_hex(peek32(caps, 4));
    put(" bytes=");
    put_hex(peek32(caps, 8));
    put(" unlock=");
    put_hex(peek32(caps, 12));
    put(" cpu=");
    put_hex(peek32(caps, 16));
    put("\r\n");
}

static void waveformat(BYTE *wfx, DWORD rate, DWORD channels, DWORD bits) {
    DWORD i;
    for (i = 0; i < 18; i++) {
        wfx[i] = 0;
    }
    poke16(wfx, 0, 1);
    poke16(wfx, 2, channels);
    poke32(wfx, 4, rate);
    poke16(wfx, 12, channels * bits / 8);
    poke32(wfx, 8, rate * channels * bits / 8);
    poke16(wfx, 14, bits);
}

static void release(void *obj) {
    if (obj != NULL) {
        ((RELF)(*(void ***)obj)[2])(obj);
    }
}

/* DSBUFFERDESC (大きさ size、旗 flags、バイト bytes、形式 wfx) で作り、できれば GetCaps も書く。 */
static void *make(void *ds, const char *name, DWORD size, DWORD flags, DWORD bytes, BYTE *wfx) {
    BYTE desc[0x28];
    void *buf = (void *)0x1234;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < sizeof desc; i++) {
        desc[i] = 0;
    }
    poke32(desc, 0, size);
    poke32(desc, 4, flags);
    poke32(desc, 8, bytes);
    poke32(desc, 0x10, (DWORD)wfx);
    hr = ((CSB)(*(void ***)ds)[3])(ds, desc, &buf, NULL);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" out=");
    put_hex(buf == NULL ? 0u : (buf == (void *)0x1234 ? 2u : 1u));
    put("\r\n");
    if (hr != 0) {
        return NULL;
    }
    caps_row(buf, "  caps");
    return buf;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    BYTE wfx[18];
    WNDCLASSA wc = {0};
    HWND window;
    HANDLE module;
    DSCREATE byordinal;
    void *ds = NULL;
    void *second;
    void *b8 = NULL;
    void *copy = NULL;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDsdesc7";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDsdesc7", "ds", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    module = LoadLibraryA("dsound.dll");
    byordinal = (DSCREATE)GetProcAddress(module, (LPCSTR)1);
    line("ordinal.same", (void *)byordinal == GetProcAddress(module, "DirectSoundCreate"));
    line("create", (DWORD)byordinal(NULL, &ds, NULL));
    line("coop", (DWORD)((COOP)(*(void ***)ds)[6])(ds, window, 2));
    release(make(ds, "primary.24", 0x24, 0x1, 0, NULL));
    release(make(ds, "primary.24.globalfocus", 0x24, 0x8001, 0, NULL));
    release(make(ds, "primary.14.globalfocus", 0x14, 0x8001, 0, NULL));
    release(make(ds, "primary.24.volume", 0x24, 0x81, 0, NULL));
    release(make(ds, "primary.24.sticky", 0x24, 0x4001, 0, NULL));
    waveformat(wfx, 22050, 2, 16);
    second = make(ds, "second.24", 0x24, 0x80e0, 88808, wfx);
    release(make(ds, "second.14", 0x14, 0x80e0, 88808, wfx));
    release(make(ds, "second.20", 0x20, 0x80e0, 88808, wfx));
    release(make(ds, "second.28", 0x28, 0x80e0, 88808, wfx));
    if (second != NULL) {
        hr = ((QIFN)(*(void ***)second)[0])(second, &IID_DSB8, &b8);
        line("second.qi_dsb8", (DWORD)hr);
        hr = ((DUPFN)(*(void ***)ds)[5])(ds, second, &copy);
        line("second.duplicate", (DWORD)hr);
        if (hr == 0) {
            caps_row(copy, "  caps");
            release(copy);
        }
        line("second.release", ((RELF)(*(void ***)second)[2])(second));
    }
    line("release", ((RELF)(*(void ***)ds)[2])(ds));
    ExitProcess(42);
}
