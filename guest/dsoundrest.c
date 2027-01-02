/*
 * DirectSound の残りの使い方: 定義の薄い旗の一次・二次バッファ、DSBUFFERDESC の他の大きさ、小さい GetCaps、
 * IUnknown の facade と一次バッファからの 8 の照会、装置を手放した後の一次バッファ。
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
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD at, DWORD bytes, void **one, DWORD *a, void **two, DWORD *b, DWORD flags);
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
    void *buf = (void *)0x1111;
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
    if (hr < 0) {
        line("  out", (DWORD)buf);
        buf = NULL;
    }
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

static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_DS = {0x279afa83, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_DS8 = {0xc50a7e93, 0xf395, 0x4834, {0x9e, 0xf6, 0x7f, 0xa9, 0x9d, 0xe5, 0x09, 0x66}};
static const GUID IID_DSB = {0x279afa85, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_DSB8 = {0x6825a449, 0x7524, 0x4d82, {0x92, 0x0f, 0x50, 0xe3, 0x6a, 0xb3, 0xab, 0x1e}};

static void query_row(void *object, const char *name, const GUID *iid, void *main) {
    void *got = NULL;
    HRESULT hr = ((QIFN)(*(void ***)object)[0])(object, iid, &got);
    pair(name, hr, got);
    if (got != NULL) {
        line("  same", got == object);
        line("  main", got == main);
        release(got);
    }
}

static void bit_rows(void *ds) {
    static const DWORD BITS[] = {0x400, 0x800, 0x1000, 0x2000, 0x20000, 0x80000, 0x100000, 0x80000000, 0x200, 0x200000, 0x400000, 0x800000, 0x1000000, 0x2000000, 0x4000000, 0x8000000, 0x10000000, 0x20000000, 0x40000000, 0xc, 0x50, 0x40004, 0x40008, 0x2008, 0x80008, 0xc000, 0x280, 0x2004};
    BYTE wfx[18];
    DWORD i, primary;
    waveformat(wfx, 22050, 1, 16);
    for (i = 0; i < 28; i++) {
        for (primary = 0; primary < 2; primary++) {
            void *buffer;
            line("bit", BITS[i] | primary);
            buffer = make(ds, "  create", 0x24, BITS[i] | primary, primary ? 0 : 8192, primary ? NULL : wfx, NULL);
            if (buffer != NULL) {
                caps_row(buffer, "  caps");
                release(buffer);
            }
        }
    }
}

static void effect_rows(void *ds) {
    static const DWORD FLAGS[] = {0x200, 0x204, 0x208, 0x210, 0x2000};
    static const DWORD SIZES[] = {100, 6614, 6615, 6616};
    BYTE wfx[18];
    DWORD i, j;
    waveformat(wfx, 22050, 1, 16);
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 4; j++) {
            void *buffer;
            line("effects", FLAGS[i]);
            line("  bytes", SIZES[j]);
            buffer = make(ds, "  create", 0x24, FLAGS[i], SIZES[j], wfx, NULL);
            if (buffer != NULL) {
                release(buffer);
            }
        }
    }
}

/* CTRLFX の最小の大きさを、形式を替えて端の前後で見る。 */
static void fx_sizes(void *ds) {
    static const DWORD FORMATS[][3] = {{22050, 1, 16}, {44100, 2, 16}, {8000, 1, 8}, {11025, 1, 8}, {96000, 2, 16}};
    static const DWORD CENTRE[] = {6614, 26460, 1200, 1654, 57600};
    BYTE wfx[18];
    DWORD i, k;
    for (i = 0; i < 5; i++) {
        waveformat(wfx, FORMATS[i][0], FORMATS[i][1], FORMATS[i][2]);
        for (k = 0; k < 5; k++) {
            void *buffer;
            DWORD bytes = CENTRE[i] - 3 + k;
            line("fx-format", i);
            line("  bytes", bytes);
            buffer = make(ds, "  create", 0x24, 0x200, bytes, wfx, NULL);
            if (buffer != NULL) {
                release(buffer);
            }
        }
    }
}

static void size_rows(void *ds) {
    static const DWORD SIZES[] = {0, 4, 0x10, 0x13, 0x15, 0x18, 0x1c, 0x20, 0x23, 0x25, 0x28, 0x100};
    BYTE wfx[18];
    DWORD i;
    waveformat(wfx, 22050, 1, 16);
    for (i = 0; i < 12; i++) {
        void *buffer;
        line("size", SIZES[i]);
        buffer = make(ds, "  create", SIZES[i], 0, 8192, wfx, NULL);
        if (buffer != NULL) {
            release(buffer);
        }
    }
}

static void caps_sizes(void *ds, void *buffer) {
    static const DWORD SIZES[] = {0, 4, 0x13, 0x14, 0x15, 0x5f, 0x60, 0x64, 0x100};
    DWORD i, j;
    for (i = 0; i < 9; i++) {
        BYTE caps[0x100];
        for (j = 0; j < sizeof caps; j++) {
            caps[j] = 0;
        }
        poke32(caps, 0, SIZES[i]);
        line("caps-size", SIZES[i]);
        line("  device", (DWORD)((GETBCAPS)(*(void ***)ds)[4])(ds, caps));
        line("  device-flags", peek32(caps, 4));
        for (j = 0; j < sizeof caps; j++) {
            caps[j] = 0;
        }
        poke32(caps, 0, SIZES[i]);
        line("  buffer", (DWORD)((GETBCAPS)(*(void ***)buffer)[3])(buffer, caps));
        line("  buffer-flags", peek32(caps, 4));
        line("  buffer-bytes", peek32(caps, 8));
    }
}

static void queries(void *ds, void *primary, void *second) {
    void *face = NULL;
    void *buffer_face = NULL;
    line("face", (DWORD)((QIFN)(*(void ***)ds)[0])(ds, &IID_UNKNOWN, &face));
    query_row(face, "face-ds", &IID_DS, ds);
    query_row(face, "face-ds8", &IID_DS8, ds);
    query_row(face, "face-unknown", &IID_UNKNOWN, ds);
    query_row(face, "face-buffer", &IID_DSB, ds);
    release(face);
    line("second-face", (DWORD)((QIFN)(*(void ***)second)[0])(second, &IID_UNKNOWN, &buffer_face));
    query_row(buffer_face, "second-face-dsb", &IID_DSB, second);
    query_row(buffer_face, "second-face-dsb8", &IID_DSB8, second);
    release(buffer_face);
    query_row(primary, "primary-dsb", &IID_DSB, primary);
    query_row(primary, "primary-dsb8", &IID_DSB8, primary);
    query_row(primary, "primary-unknown", &IID_UNKNOWN, primary);
}

static void orphan(void *ds, HWND window) {
    BYTE wfx[18];
    void *primary;
    void *first = (void *)0x1111;
    void *second = (void *)0x1212;
    DWORD one = 0x2222, two = 0x3333, status = 0x4444;
    line("level", (DWORD)((COOP)(*(void ***)ds)[6])(ds, window, 2));
    primary = make(ds, "orphan", 0x24, 1, 0, NULL, NULL);
    line("device-release", ((RELF)(*(void ***)ds)[2])(ds));
    if (primary == NULL) {
        return;
    }
    waveformat(wfx, 44100, 2, 16);
    line("orphan-set", (DWORD)((SETFMT)(*(void ***)primary)[14])(primary, wfx));
    format_row(primary, "orphan-format");
    line("orphan-lock", (DWORD)((LOCK)(*(void ***)primary)[11])(primary, 0, 16, &first, &one, &second, &two, 0));
    line("orphan-status", (DWORD)((GETDWORD)(*(void ***)primary)[9])(primary, &status));
    line("  first", (DWORD)first);
    line("  one", one);
    line("  second", (DWORD)second);
    line("  two", two);
    line("  status", status);
    line("orphan-release", ((RELF)(*(void ***)primary)[2])(primary));
}

void entry(void) {
    HINSTANCE instance;
    WNDCLASSA wc;
    HWND window;
    HANDLE dsound;
    DWORD version;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dsoundrest: start\r\n");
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
    wc.class_name = "SakeDsoundRest";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDsoundRest", "dsoundrest", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    dsound = LoadLibraryA("dsound.dll");
    for (version = 7; version <= 8; version++) {
        DSCREATE create = (DSCREATE)GetProcAddress(dsound, version == 7 ? "DirectSoundCreate" : "DirectSoundCreate8");
        void *ds = NULL;
        void *primary;
        void *second;
        BYTE wfx[18];
        line("version", version);
        line("made", (DWORD)create(NULL, &ds, NULL));
        if (ds == NULL) {
            continue;
        }
        line("level", (DWORD)((COOP)(*(void ***)ds)[6])(ds, window, 2));
        bit_rows(ds);
        size_rows(ds);
        effect_rows(ds);
        fx_sizes(ds);
        waveformat(wfx, 22050, 1, 16);
        primary = make(ds, "primary", 0x24, 1, 0, NULL, NULL);
        second = make(ds, "second", 0x24, 0, 8192, wfx, NULL);
        caps_sizes(ds, second);
        queries(ds, primary, second);
        release(second);
        release(primary);
        orphan(ds, window);
    }
    put("dsoundrest: end\r\n");
    ExitProcess(42);
}
