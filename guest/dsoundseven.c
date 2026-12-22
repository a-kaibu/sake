/*
 * DirectSoundCreate の装置の DSBUFFERDESC (体験版 2199 の AnimeGameSystem)。2199 は dsound.dll の番号 1 を取り込み、
 * DirectSoundCreate の装置の CreateSoundBuffer に 0x24 バイトの DSBUFFERDESC を、guid3DAlgorithm の 16 バイトを埋めずに
 * (前の中身のまま) 渡す。
 *
 * 番号 1 が DirectSoundCreate か、0x24 と 0x14 の記述の一次と二次のバッファを、算法が 0・DS3DALG_NO_VIRTUALIZATION・
 * 知らない値のとき作れるかと、作ったバッファの GetCaps・GetFormat を書く。DSBCAPS_CTRL3D のあるときも書く。
 *
 * 出力には、実行のたびに変わる値 (アドレス、ハンドルの数値) を含めない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

/* DS3DALG_NO_VIRTUALIZATION */
static const GUID ALG_NOVIRT = {0xc241333f, 0x1c1b, 0x11d2, {0x94, 0xf5, 0x00, 0xc0, 0x4f, 0xc2, 0x8a, 0xca}};
/* 体験版が残した中身。 */
static const GUID ALG_JUNK = {0x00000001, 0x3a43, 0x505c, {0x72, 0x6f, 0x67, 0x72, 0x61, 0x6d, 0x20, 0x46}};

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *DSCREATE)(const void *guid, void **out, void *outer);
typedef DWORD(WINAPI *RELF)(void *self);
typedef HRESULT(WINAPI *COOP)(void *self, HWND hwnd, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, void *desc, void **out, void *outer);
typedef HRESULT(WINAPI *GETFMT)(void *self, void *wfx, DWORD size, DWORD *written);
typedef HRESULT(WINAPI *GETBCAPS)(void *self, void *caps);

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

static DWORD peek16(const void *bytes, DWORD at) {
    return *(const WORD *)((const BYTE *)bytes + at);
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

static void format_row(void *buf, const char *name) {
    BYTE got[18];
    DWORD written = 0;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < sizeof got; i++) {
        got[i] = 0xcc;
    }
    hr = ((GETFMT)(*(void ***)buf)[5])(buf, got, sizeof got, &written);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" written=");
    put_hex(written);
    put(" tag=");
    put_hex(peek16(got, 0));
    put(" ch=");
    put_hex(peek16(got, 2));
    put(" rate=");
    put_hex(peek32(got, 4));
    put(" avg=");
    put_hex(peek32(got, 8));
    put(" align=");
    put_hex(peek16(got, 12));
    put(" bits=");
    put_hex(peek16(got, 14));
    put(" extra=");
    put_hex(peek16(got, 16));
    put("\r\n");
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

void entry(void) {
    HINSTANCE instance;
    WNDCLASSA wc;
    HWND window;
    HANDLE dsound;
    DSCREATE create;
    void *ds = NULL;
    void *buf;
    HRESULT hr;
    BYTE wfx[18];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dsoundseven: start\r\n");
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
    wc.class_name = "SakeDsoundSeven";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDsoundSeven", "dsoundseven", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    line("window", window != NULL);
    dsound = LoadLibraryA("dsound.dll");
    create = (DSCREATE)GetProcAddress(dsound, (LPCSTR)1);
    line("ordinal", create != NULL && (void *)create == GetProcAddress(dsound, "DirectSoundCreate"));
    if (create == NULL) {
        ExitProcess(42);
    }
    hr = create(NULL, &ds, NULL);
    pair("create", hr, ds);
    if (ds == NULL) {
        ExitProcess(42);
    }
    line("coop", (DWORD)((COOP)(*(void ***)ds)[6])(ds, window, 3));
    buf = make(ds, "primary", 0x24, 1, 0, NULL, NULL);
    if (buf != NULL) {
        format_row(buf, "primary.format");
        caps_row(buf, "primary.caps");
        release(buf);
    }
    release(make(ds, "primary.novirt", 0x24, 1, 0, NULL, &ALG_NOVIRT));
    release(make(ds, "primary.junk", 0x24, 1, 0, NULL, &ALG_JUNK));
    waveformat(wfx, 22050, 2, 16);
    release(make(ds, "second.short", 0x14, 0x18188, 0x8000, wfx, NULL));
    release(make(ds, "second.zero", 0x24, 0x18188, 0x8000, wfx, NULL));
    release(make(ds, "second.novirt", 0x24, 0x18188, 0x8000, wfx, &ALG_NOVIRT));
    buf = make(ds, "second.junk", 0x24, 0x18188, 0x8000, wfx, &ALG_JUNK);
    if (buf != NULL) {
        format_row(buf, "second.junk.format");
        caps_row(buf, "second.junk.caps");
        release(buf);
    }
    waveformat(wfx, 48000, 1, 16);
    buf = make(ds, "voice.junk", 0x24, 0x181c8, 0x70000, wfx, &ALG_JUNK);
    if (buf != NULL) {
        caps_row(buf, "voice.junk.caps");
        release(buf);
    }
    release(make(ds, "ctrl3d.zero", 0x24, 0x18190, 0x8000, wfx, NULL));
    release(make(ds, "ctrl3d.novirt", 0x24, 0x18190, 0x8000, wfx, &ALG_NOVIRT));
    release(make(ds, "ctrl3d.junk", 0x24, 0x18190, 0x8000, wfx, &ALG_JUNK));
    line("release", ((RELF)(*(void ***)ds)[2])(ds));
    put("dsoundseven: end\r\n");
    ExitProcess(42);
}
