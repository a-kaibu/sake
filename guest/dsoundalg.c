/*
 * DSBUFFERDESC の guid3DAlgorithm と DSBCAPS_CTRL3D の組: DirectSoundCreate (7) と DirectSoundCreate8 の装置で、一次と二次の
 * バッファを HRTF・仮想化なし・知らない GUID で作り、答えと GetCaps の旗を書く。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"


IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void WINAPI Sleep(DWORD ms);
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
typedef HRESULT(WINAPI *PLAY)(void *self, DWORD reserved, DWORD priority, DWORD flags);
typedef HRESULT(WINAPI *STOP)(void *self);
typedef HRESULT(WINAPI *DUP)(void *self, void *source, void **out);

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


static void pair(const char *name, HRESULT hr, const void *out) {
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(",out");
    put_hex((DWORD)(out != NULL));
    put("\r\n");
}

static void release(void *obj) {
    if (obj != NULL) {
        ((RELF)(*(void ***)obj)[2])(obj);
    }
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

/* DSBUFFERDESC (大きさ size、旗 flags、バイト bytes、形式 wfx、3D の算法 alg) で作る。 */
static void *make(void *ds, const char *name, DWORD size, DWORD flags, DWORD bytes, BYTE *wfx, const GUID *alg) {
    BYTE desc[0x24];
    void *buf = NULL;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < sizeof desc; i++) {
        desc[i] = 0;
    }
    poke32(desc, 0, size);
    poke32(desc, 4, flags);
    poke32(desc, 8, bytes);
    poke32(desc, 0x10, (DWORD)wfx);
    if (alg != NULL) {
        const BYTE *src = (const BYTE *)alg;
        for (i = 0; i < 16; i++) {
            desc[0x14 + i] = src[i];
        }
    }
    hr = ((CSB)(*(void ***)ds)[3])(ds, desc, &buf, NULL);
    pair(name, hr, buf);
    return buf;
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

static const GUID ALG_FULL = {0xc241333f, 0x1c1b, 0x11d2, {0x94, 0xf5, 0x00, 0xc0, 0x4f, 0xc2, 0x8a, 0xca}};
static const GUID ALG_UNKNOWN = {0x12345678, 0x1234, 0x5678, {1, 2, 3, 4, 5, 6, 7, 8}};
static const GUID ALG_HRTF_FULL = {0xc2413340, 0x1c1b, 0x11d2, {0x94, 0xf5, 0x00, 0xc0, 0x4f, 0xc2, 0x8a, 0xca}};
static const GUID ALG_HRTF_LIGHT = {0xc2413342, 0x1c1b, 0x11d2, {0x94, 0xf5, 0x00, 0xc0, 0x4f, 0xc2, 0x8a, 0xca}};

static void play_row(void *buffer, const char *name) {
    line(name, (DWORD)((PLAY)(*(void ***)buffer)[12])(buffer, 0, 0, 0));
    line("  stop", (DWORD)((STOP)(*(void ***)buffer)[18])(buffer));
}

/* 複製を先に作り、二度の再生とその後の GetCaps、複製の再生を見る。 */
static void again(void *ds, void *buffer) {
    void *copy = NULL;
    line("  duplicate", (DWORD)((DUP)(*(void ***)ds)[5])(ds, buffer, &copy));
    play_row(buffer, "  play");
    caps_row(buffer, "  caps-after");
    play_row(buffer, "  play-again");
    line("  play-looping", (DWORD)((PLAY)(*(void ***)buffer)[12])(buffer, 0, 0, 1));
    line("  play-while-playing", (DWORD)((PLAY)(*(void ***)buffer)[12])(buffer, 0, 0, 1));
    line("  play-unlooped", (DWORD)((PLAY)(*(void ***)buffer)[12])(buffer, 0, 0, 0));
    line("  stop", (DWORD)((STOP)(*(void ***)buffer)[18])(buffer));
    line("  play-to-end", (DWORD)((PLAY)(*(void ***)buffer)[12])(buffer, 0, 0, 0));
    Sleep(500);
    line("  play-after-end", (DWORD)((PLAY)(*(void ***)buffer)[12])(buffer, 0, 0, 0));
    line("  stop", (DWORD)((STOP)(*(void ***)buffer)[18])(buffer));
    if (copy != NULL) {
        caps_row(copy, "  copy-caps");
        play_row(copy, "  copy-play");
        release(copy);
    }
}

static void each(void *ds, HWND window) {
    static const GUID *const ALGORITHMS[] = {NULL, &ALG_FULL, &ALG_HRTF_FULL, &ALG_HRTF_LIGHT, &ALG_UNKNOWN};
    /* 一次: CTRL3D 有無、二次: CTRL3D 有無と 3D の遅延の旗。 */
    static const DWORD FLAGS[] = {0x11, 0x1, 0x40011, 0x40001, 0x10, 0x0, 0x40010, 0x40000};
    BYTE wfx[18];
    DWORD i, j;
    line("level", (DWORD)((COOP)(*(void ***)ds)[6])(ds, window, 2));
    waveformat(wfx, 22050, 1, 16);
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 8; j++) {
            void *buffer;
            BOOL primary = (FLAGS[j] & 1) != 0;
            line("algorithm", i);
            line("  flags", FLAGS[j]);
            buffer = make(ds, "  create", 0x24, FLAGS[j], primary ? 0 : 8192, primary ? NULL : wfx, ALGORITHMS[i]);
            if (buffer != NULL) {
                caps_row(buffer, "  caps");
                if (!primary) {
                    again(ds, buffer);
                }
                release(buffer);
            }
        }
    }
}

void entry(void) {
    HINSTANCE instance;
    WNDCLASSA wc;
    HWND window;
    HANDLE dsound;
    DWORD version;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dsoundalg: start\r\n");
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
    wc.class_name = "SakeDsoundAlg";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDsoundAlg", "dsoundalg", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    dsound = LoadLibraryA("dsound.dll");
    for (version = 7; version <= 8; version++) {
        DSCREATE create = (DSCREATE)GetProcAddress(dsound, version == 7 ? "DirectSoundCreate" : "DirectSoundCreate8");
        void *ds = NULL;
        line("version", version);
        line("made", (DWORD)create(NULL, &ds, NULL));
        if (ds != NULL) {
            each(ds, window);
            release(ds);
        }
    }
    put("dsoundalg: end\r\n");
    ExitProcess(42);
}
