/*
 * DirectSoundCreate8 の縦の測定 (体験版 f5b8 の Crowd の作り方): 作成の行列 (NULL・集約)、照会 (IDirectSound・
 * IDirectSound8・IUnknown・同じポインタか)、協調レベル、DSBUFFERDESC (0x24 と 0x14) の一次バッファと SetFormat・GetFormat、
 * 0x24 の guid3DAlgorithm、二次バッファ (0x24 と 0x14) と GetCaps・IDirectSoundBuffer8 の照会、VerifyCertification、参照の数。
 *
 * 出力には、実行のたびに変わる値 (アドレス、ハンドルの数値、再生位置の絶対値) を含めない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_DS = {0x279afa83, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_DS8 = {0xc50a7e93, 0xf395, 0x4834, {0x9e, 0xf6, 0x7f, 0xa9, 0x9d, 0xe5, 0x09, 0x66}};
static const GUID IID_DSB = {0x279afa85, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_DSB8 = {0x6825a449, 0x7524, 0x4d82, {0x92, 0x0f, 0x50, 0xe3, 0x6a, 0xb3, 0xab, 0x1e}};
/* DS3DALG_NO_VIRTUALIZATION */
static const GUID ALG_NOVIRT = {0xc241333f, 0x1c1b, 0x11d2, {0x94, 0xf5, 0x00, 0xc0, 0x4f, 0xc2, 0x8a, 0xca}};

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
    DSCREATE create8;
    void *ds = NULL;
    void *other = NULL;
    HRESULT hr;
    BYTE wfx[18];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dsound8: start\r\n");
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
    wc.class_name = "SakeDsound8";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDsound8", "dsound8", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    line("window", window != NULL);
    dsound = LoadLibraryA("dsound.dll");
    create8 = (DSCREATE)GetProcAddress(dsound, "DirectSoundCreate8");
    line("proc", create8 != NULL);
    if (create8 == NULL) {
        ExitProcess(42);
    }
    line("create-null-out", (DWORD)create8(NULL, NULL, NULL));
    hr = create8(NULL, &other, (void *)1);
    pair("create-outer", hr, other);
    release(other);
    other = NULL;
    hr = create8(NULL, &ds, NULL);
    pair("create", hr, ds);
    if (ds == NULL) {
        ExitProcess(42);
    }
    {
        void *self8 = NULL;
        void *self = NULL;
        void *unk = NULL;
        void *dsb = NULL;
        void **vt = *(void ***)ds;
        hr = ((QIFN)vt[0])(ds, &IID_DS8, &self8);
        pair("qi-ds8", hr, self8);
        hr = ((QIFN)vt[0])(ds, &IID_DS, &self);
        pair("qi-ds", hr, self);
        hr = ((QIFN)vt[0])(ds, &IID_UNKNOWN, &unk);
        pair("qi-unknown", hr, unk);
        hr = ((QIFN)vt[0])(ds, &IID_DSB, &dsb);
        pair("qi-dsb", hr, dsb);
        line("qi-ds8-same", self8 == ds);
        line("qi-ds-same", self == ds);
        line("qi-unk-same", unk == ds);
        release(self8);
        release(self);
        release(unk);
        release(dsb);
    }
    {
        DWORD certified = 0xcccccccc;
        hr = ((GETDWORD)(*(void ***)ds)[11])(ds, &certified);
        put("verify=");
        put_hex((DWORD)hr);
        put(" value=");
        put_hex(certified);
        put("\r\n");
    }
    line("coop", (DWORD)((COOP)(*(void ***)ds)[6])(ds, window, 2));
    {
        void *primary = make(ds, "primary-24", 0x24, 1, 0, NULL, NULL);
        void *primary14 = make(ds, "primary-14", 0x14, 1, 0, NULL, NULL);
        void *primary_alg = make(ds, "primary-alg", 0x24, 1, 0, NULL, &ALG_NOVIRT);
        release(primary14);
        release(primary_alg);
        if (primary != NULL) {
            format_row(primary, "primary-format");
            waveformat(wfx, 44100, 2, 16);
            line("primary-setformat", (DWORD)((SETFMT)(*(void ***)primary)[14])(primary, wfx));
            format_row(primary, "primary-format-set");
            caps_row(primary, "primary-caps");
            line("primary-release", ((RELF)(*(void ***)primary)[2])(primary));
        }
    }
    {
        void *second;
        void *second14;
        void *second_alg;
        waveformat(wfx, 22050, 2, 16);
        second = make(ds, "second-24", 0x24, 0x100e0, 88200, wfx, NULL);
        second14 = make(ds, "second-14", 0x14, 0x100e0, 88200, wfx, NULL);
        second_alg = make(ds, "second-alg", 0x24, 0x100e0, 88200, wfx, &ALG_NOVIRT);
        if (second != NULL) {
            void *b8 = NULL;
            void *b = NULL;
            void **vt = *(void ***)second;
            caps_row(second, "second-caps");
            format_row(second, "second-format");
            hr = ((QIFN)vt[0])(second, &IID_DSB8, &b8);
            pair("second-qi-dsb8", hr, b8);
            hr = ((QIFN)vt[0])(second, &IID_DSB, &b);
            pair("second-qi-dsb", hr, b);
            line("second-qi-dsb8-same", b8 == second);
            release(b8);
            release(b);
        }
        if (second14 != NULL) {
            void *b8 = NULL;
            hr = ((QIFN)(*(void ***)second14)[0])(second14, &IID_DSB8, &b8);
            pair("second14-qi-dsb8", hr, b8);
            caps_row(second14, "second14-caps");
            release(b8);
        }
        release(second_alg);
        release(second14);
        if (second != NULL) {
            line("second-release", ((RELF)(*(void ***)second)[2])(second));
        }
    }
    line("ds-release", ((RELF)(*(void ***)ds)[2])(ds));
    put("dsound8: end\r\n");
    ExitProcess(42);
}
