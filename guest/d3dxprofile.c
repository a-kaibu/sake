/*
 * D3DXGetVertexShaderProfile・D3DXGetPixelShaderProfile・D3DXCheckVersion (d3dx9_35.dll)。
 *
 * プロファイルの名前は装置の GetDeviceCaps の答えで決まるので、好きな答えを返す自作の装置を渡して、版と 2.0 の能力の組を
 * 総当たりで測る。組の答えは 1 文字 (0 = *_2_0、a = *_2_a、b = *_2_b、? = 他) で書く。
 */
#include "out.h"
#include "guard.h"

typedef long HRESULT;
typedef unsigned char BYTE;

IMPORT const char *WINAPI D3DXGetVertexShaderProfile(void *device);
IMPORT const char *WINAPI D3DXGetPixelShaderProfile(void *device);
IMPORT int WINAPI D3DXCheckVersion(DWORD d3d, DWORD d3dx);

enum {
    CAPS_WORDS = 76,
    VS_VERSION = 49,
    PS_VERSION = 51,
    VS_CAPS = 62,
    VS_DYNAMIC = 63,
    VS_TEMPS = 64,
    VS_STATIC = 65,
    PS_CAPS = 66,
    PS_DYNAMIC = 67,
    PS_TEMPS = 68,
    PS_STATIC = 69,
    PS_SLOTS = 70
};

static DWORD caps[CAPS_WORDS];
static HRESULT reply;
static DWORD calls, added, released;

static HRESULT WINAPI query(void *self, const void *iid, void **found) {
    (void)self;
    (void)iid;
    *found = NULL;
    put("query\r\n");
    return (HRESULT)0x80004002;
}

static DWORD WINAPI add_ref(void *self) {
    (void)self;
    return ++added;
}

static DWORD WINAPI release(void *self) {
    (void)self;
    return ++released;
}

static HRESULT WINAPI get_caps(void *self, DWORD *to) {
    DWORD i;
    (void)self;
    calls++;
    for (i = 0; i < CAPS_WORDS; i++) {
        to[i] = caps[i];
    }
    return reply;
}

/* IDirect3DDevice9 の表の 7 番目が GetDeviceCaps。他の方法を呼べば番地 0 で止まる。 */
static void *table[119];
static void **device[1] = {table};

static void named(const char *label, const char *name) {
    put(label);
    put(name ? name : "(null)");
}

static void both(const char *label, DWORD vs, DWORD ps) {
    caps[VS_VERSION] = vs;
    caps[PS_VERSION] = ps;
    put(label);
    put_hex(vs);
    put(" ");
    put_hex(ps);
    named(" ", D3DXGetVertexShaderProfile(device));
    named(" ", D3DXGetPixelShaderProfile(device));
    put("\r\n");
}

static char code(const char *name) {
    if (!name || name[1] != 's' || name[2] != '_' || name[3] != '2' || name[4] != '_' || name[6]) {
        return '?';
    }
    return name[5] == '0' || name[5] == 'a' || name[5] == 'b' ? name[5] : '?';
}

static char row[65];
static DWORD filled;

static void flush(void) {
    if (filled) {
        row[filled] = 0;
        put(row);
        put("\r\n");
        filled = 0;
    }
}

static void add(char c) {
    row[filled++] = c;
    if (filled == 64) {
        flush();
    }
}

static const DWORD VS_DYNAMICS[] = {0, 23, 24};
static const DWORD VS_TEMP_COUNTS[] = {12, 13, 31, 32};
static const DWORD STATICS[] = {0, 1, 4};
static const DWORD PS_TEMP_COUNTS[] = {12, 21, 22, 31, 32};
static const DWORD SLOTS[] = {96, 511, 512};
static const DWORD PS_DYNAMICS[] = {0, 23, 24};

static void vertex(void) {
    DWORD a, b, c, d;
    put("vertex.2_0:\r\n");
    caps[VS_VERSION] = 0xFFFE0200u;
    for (a = 0; a < 2; a++) {
        for (b = 0; b < 3; b++) {
            for (c = 0; c < 4; c++) {
                for (d = 0; d < 3; d++) {
                    caps[VS_CAPS] = a;
                    caps[VS_DYNAMIC] = VS_DYNAMICS[b];
                    caps[VS_TEMPS] = VS_TEMP_COUNTS[c];
                    caps[VS_STATIC] = STATICS[d];
                    add(code(D3DXGetVertexShaderProfile(device)));
                }
            }
        }
    }
    flush();
}

static void pixel(void) {
    DWORD a, b, c, d, e;
    put("pixel.2_0:\r\n");
    caps[PS_VERSION] = 0xFFFF0200u;
    for (a = 0; a < 32; a++) {
        for (b = 0; b < 5; b++) {
            for (c = 0; c < 3; c++) {
                for (d = 0; d < 3; d++) {
                    for (e = 0; e < 3; e++) {
                        caps[PS_CAPS] = a;
                        caps[PS_TEMPS] = PS_TEMP_COUNTS[b];
                        caps[PS_SLOTS] = SLOTS[c];
                        caps[PS_DYNAMIC] = PS_DYNAMICS[d];
                        caps[PS_STATIC] = STATICS[e];
                        add(code(D3DXGetPixelShaderProfile(device)));
                    }
                }
            }
        }
    }
    flush();
}

static void version(DWORD d3d, DWORD d3dx) {
    put("check ");
    put_hex(d3d);
    put(" ");
    put_hex(d3dx);
    line("", (DWORD)D3DXCheckVersion(d3d, d3dx));
}

static const DWORD VERSIONS[] = {0, 0x0100, 0x0101, 0x0102, 0x0103, 0x0104, 0x0105, 0x0200, 0x0201, 0x02A0, 0x02FF, 0x0300, 0x0301, 0x0400, 0x0500};

static void tried(const char *name, void (*body)(void)) {
    if (escapes(body)) {
        put(name);
        line(".raised", raised);
    }
}

static void null_device(void) {
    named("null.vertex=", D3DXGetVertexShaderProfile(NULL));
}

static void null_pixel(void) {
    named("null.pixel=", D3DXGetPixelShaderProfile(NULL));
}

void entry(void) {
    DWORD i, pass;
    table[0] = (void *)query;
    table[1] = (void *)add_ref;
    table[2] = (void *)release;
    table[7] = (void *)get_caps;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxprofile: start\r\n");
    version(32, 35);
    version(31, 35);
    version(33, 35);
    version(32, 34);
    version(32, 36);
    version(0x80000020u, 35);
    version(0x80000020u, 0x80000023u);
    version(0, 0);
    both("zero ", 0xFFFE0300u, 0xFFFF0300u);
    line("asked", calls);
    for (pass = 0; pass < 2; pass++) {
        for (i = VS_CAPS; i <= PS_SLOTS; i++) {
            caps[i] = pass ? 0xFFFFFFFFu : 0;
        }
        for (i = 0; i < sizeof VERSIONS / sizeof VERSIONS[0]; i++) {
            both(pass ? "full " : "zero ", VERSIONS[i] ? 0xFFFE0000u | VERSIONS[i] : 0, VERSIONS[i] ? 0xFFFF0000u | VERSIONS[i] : 0);
        }
    }
    both("swapped ", 0xFFFF0300u, 0xFFFE0300u);
    both("bare ", 0x00000300u, 0x00000300u);
    vertex();
    pixel();
    reply = (HRESULT)0x8876086C;
    both("failed ", 0xFFFE0300u, 0xFFFF0300u);
    reply = 0;
    line("added", added);
    line("released", released);
    tried("null", null_device);
    tried("null", null_pixel);
    put("d3dxprofile: end\r\n");
    ExitProcess(42);
}
