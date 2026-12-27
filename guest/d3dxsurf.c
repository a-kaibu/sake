/*
 * D3DXLoadSurfaceFromSurface (d3dx9_35.dll) が面を呼ぶ順と書く画素、D3DXCreateBuffer の作るバッファ。
 *
 * 装置は d3dxtexfake.h、テクスチャは d3dxtexobject.h の自作の物。
 */
#include "d3dxtexobject.h"

IMPORT HRESULT WINAPI D3DXLoadSurfaceFromSurface(void *to, const void *to_palette, const long *to_rect, void *from, const void *from_palette, const long *from_rect, DWORD filter, DWORD key);
IMPORT HRESULT WINAPI D3DXCreateBuffer(DWORD size, void **buffer);

typedef void *(WINAPI *POINTER_OF)(void *buffer);
typedef DWORD(WINAPI *SIZE_OF)(void *buffer);
typedef DWORD(WINAPI *RELEASE_OF)(void *buffer);

static struct texture *source(DWORD width, DWORD height, DWORD format) {
    void *texture = NULL;
    DWORD i;
    struct texture *t;
    make_texture(device, width, height, 1, 0, format, POOL_MANAGED, &texture, NULL);
    t = texture;
    for (i = 0; i < LEVEL_BYTES; i++) {
        t->bits[0][i] = (BYTE)(i * 37u + 11u);
    }
    return t;
}

static HRESULT WINAPI surf_device(void *self, void **found) {
    said("surf.device", level_of(self), NULL, 0);
    *found = device;
    return 0;
}
static DWORD WINAPI surf_type(void *self) {
    said("surf.gettype", level_of(self), NULL, 0);
    return 1;
}

static void last(HRESULT hr) {
    line("error", GetLastError());
    line("=", (DWORD)hr);
    contents();
}

/* 呼ばれると思っていない装置の手は、番号を言って終わる。 */
#define SLOT(n) static void WINAPI slot##n(void) { line("slot", n); ExitProcess(42); }
SLOT(4)
SLOT(5)
SLOT(10)
SLOT(11)
SLOT(12)
SLOT(13)
SLOT(14)
SLOT(15)
SLOT(16)
SLOT(17)
SLOT(18)
SLOT(19)
SLOT(20)
SLOT(21)
SLOT(22)
SLOT(24)
SLOT(25)
SLOT(26)
SLOT(27)
SLOT(28)
SLOT(29)
SLOT(33)
SLOT(35)
SLOT(36)
SLOT(37)
SLOT(38)
SLOT(39)
SLOT(40)
SLOT(41)
SLOT(42)
SLOT(43)
SLOT(44)
SLOT(45)
SLOT(46)
SLOT(47)
SLOT(48)
SLOT(49)
SLOT(50)
SLOT(51)
SLOT(52)
SLOT(53)
SLOT(54)
SLOT(55)
SLOT(56)
SLOT(57)
SLOT(58)
SLOT(59)
SLOT(60)
SLOT(61)
SLOT(62)
SLOT(63)
SLOT(64)
SLOT(65)
SLOT(66)
SLOT(67)
SLOT(68)
SLOT(69)
SLOT(70)
SLOT(71)
SLOT(72)
SLOT(73)
SLOT(74)
SLOT(75)
SLOT(76)
SLOT(77)
SLOT(78)
SLOT(79)
SLOT(80)
SLOT(81)
SLOT(82)
SLOT(83)
SLOT(84)
SLOT(85)
SLOT(86)
SLOT(87)
SLOT(88)
SLOT(89)
SLOT(90)
SLOT(91)
SLOT(92)
SLOT(93)
SLOT(94)
SLOT(95)
SLOT(96)
SLOT(97)
SLOT(98)
SLOT(99)
SLOT(100)
SLOT(101)
SLOT(102)
SLOT(103)
SLOT(104)
SLOT(105)
SLOT(106)
SLOT(107)
SLOT(108)
SLOT(109)
SLOT(110)
SLOT(111)
SLOT(112)
SLOT(113)
SLOT(114)
SLOT(115)
SLOT(116)
SLOT(117)
SLOT(118)
static HRESULT WINAPI cooperative(void *self) {
    (void)self;
    put("TestCooperativeLevel\r\n");
    return 0;
}
static void fill_slots(void) {
    table[3] = (void *)cooperative;
    table[4] = (void *)slot4;
    table[5] = (void *)slot5;
    table[10] = (void *)slot10;
    table[11] = (void *)slot11;
    table[12] = (void *)slot12;
    table[13] = (void *)slot13;
    table[14] = (void *)slot14;
    table[15] = (void *)slot15;
    table[16] = (void *)slot16;
    table[17] = (void *)slot17;
    table[18] = (void *)slot18;
    table[19] = (void *)slot19;
    table[20] = (void *)slot20;
    table[21] = (void *)slot21;
    table[22] = (void *)slot22;
    table[24] = (void *)slot24;
    table[25] = (void *)slot25;
    table[26] = (void *)slot26;
    table[27] = (void *)slot27;
    table[28] = (void *)slot28;
    table[29] = (void *)slot29;
    table[33] = (void *)slot33;
    table[35] = (void *)slot35;
    table[36] = (void *)slot36;
    table[37] = (void *)slot37;
    table[38] = (void *)slot38;
    table[39] = (void *)slot39;
    table[40] = (void *)slot40;
    table[41] = (void *)slot41;
    table[42] = (void *)slot42;
    table[43] = (void *)slot43;
    table[44] = (void *)slot44;
    table[45] = (void *)slot45;
    table[46] = (void *)slot46;
    table[47] = (void *)slot47;
    table[48] = (void *)slot48;
    table[49] = (void *)slot49;
    table[50] = (void *)slot50;
    table[51] = (void *)slot51;
    table[52] = (void *)slot52;
    table[53] = (void *)slot53;
    table[54] = (void *)slot54;
    table[55] = (void *)slot55;
    table[56] = (void *)slot56;
    table[57] = (void *)slot57;
    table[58] = (void *)slot58;
    table[59] = (void *)slot59;
    table[60] = (void *)slot60;
    table[61] = (void *)slot61;
    table[62] = (void *)slot62;
    table[63] = (void *)slot63;
    table[64] = (void *)slot64;
    table[65] = (void *)slot65;
    table[66] = (void *)slot66;
    table[67] = (void *)slot67;
    table[68] = (void *)slot68;
    table[69] = (void *)slot69;
    table[70] = (void *)slot70;
    table[71] = (void *)slot71;
    table[72] = (void *)slot72;
    table[73] = (void *)slot73;
    table[74] = (void *)slot74;
    table[75] = (void *)slot75;
    table[76] = (void *)slot76;
    table[77] = (void *)slot77;
    table[78] = (void *)slot78;
    table[79] = (void *)slot79;
    table[80] = (void *)slot80;
    table[81] = (void *)slot81;
    table[82] = (void *)slot82;
    table[83] = (void *)slot83;
    table[84] = (void *)slot84;
    table[85] = (void *)slot85;
    table[86] = (void *)slot86;
    table[87] = (void *)slot87;
    table[88] = (void *)slot88;
    table[89] = (void *)slot89;
    table[90] = (void *)slot90;
    table[91] = (void *)slot91;
    table[92] = (void *)slot92;
    table[93] = (void *)slot93;
    table[94] = (void *)slot94;
    table[95] = (void *)slot95;
    table[96] = (void *)slot96;
    table[97] = (void *)slot97;
    table[98] = (void *)slot98;
    table[99] = (void *)slot99;
    table[100] = (void *)slot100;
    table[101] = (void *)slot101;
    table[102] = (void *)slot102;
    table[103] = (void *)slot103;
    table[104] = (void *)slot104;
    table[105] = (void *)slot105;
    table[106] = (void *)slot106;
    table[107] = (void *)slot107;
    table[108] = (void *)slot108;
    table[109] = (void *)slot109;
    table[110] = (void *)slot110;
    table[111] = (void *)slot111;
    table[112] = (void *)slot112;
    table[113] = (void *)slot113;
    table[114] = (void *)slot114;
    table[115] = (void *)slot115;
    table[116] = (void *)slot116;
    table[117] = (void *)slot117;
    table[118] = (void *)slot118;
}
static HRESULT WINAPI update_surface(void *self, void *from, const long *rect, void *to, const long *point) {
    DWORD list[3];
    (void)self;
    list[0] = level_of(to);
    list[1] = rect ? (DWORD)rect[0] : D;
    list[2] = point ? (DWORD)point[0] : D;
    said("UpdateSurface", level_of(from), list, 3);
    return 0;
}
static HRESULT WINAPI render_target_data(void *self, void *from, void *to) {
    DWORD list[1];
    (void)self;
    list[0] = level_of(to);
    said("GetRenderTargetData", level_of(from), list, 1);
    return 0;
}
static HRESULT WINAPI stretch_rect(void *self, void *from, const long *from_rect, void *to, const long *to_rect, DWORD filter) {
    DWORD list[4];
    (void)self;
    list[0] = level_of(to);
    list[1] = from_rect ? (DWORD)from_rect[0] : D;
    list[2] = to_rect ? (DWORD)to_rect[0] : D;
    list[3] = filter;
    said("StretchRect", level_of(from), list, 4);
    return 0;
}

/* 置き場 `from_pool` の面から置き場 `to_pool` の面へ。 */
static void pooled(const char *name, DWORD from_pool, DWORD to_pool, DWORD to_side, DWORD to_format, DWORD filter) {
    struct texture *from, *to;
    void *texture = NULL;
    void *other = NULL;
    HRESULT hr;
    put(name);
    put("\r\n");
    make_texture(device, 4, 4, 1, 0, A8R8G8B8, from_pool, &other, NULL);
    from = other;
    make_texture(device, to_side, to_side, 1, 0, to_format, to_pool, &texture, NULL);
    to = texture;
    SetLastError(0);
    hr = D3DXLoadSurfaceFromSurface(&to->surface[0], NULL, NULL, &from->surface[0], NULL, NULL, filter, 0);
    last(hr);
}

static void loaded(const char *name, DWORD width, DWORD height, DWORD format, const long *to_rect, DWORD to_width, DWORD to_height, DWORD to_format, const long *from_rect, DWORD filter, DWORD key) {
    struct texture *from, *to;
    void *texture = NULL;
    HRESULT hr;
    put(name);
    put("\r\n");
    from = source(width, height, format);
    make_texture(device, to_width, to_height, 1, 0, to_format, POOL_MANAGED, &texture, NULL);
    to = texture;
    SetLastError(0);
    hr = D3DXLoadSurfaceFromSurface(&to->surface[0], NULL, to_rect, &from->surface[0], NULL, from_rect, filter, key);
    last(hr);
}

static void buffer(const char *name, DWORD size) {
    void *out = (void *)0x11111111u;
    HRESULT hr;
    put(name);
    put("\r\n");
    SetLastError(0);
    hr = D3DXCreateBuffer(size, &out);
    line("error", GetLastError());
    line("=", (DWORD)hr);
    if (out == NULL || out == (void *)0x11111111u) {
        line("out", (DWORD)out);
    } else {
        void **table = *(void ***)out;
        line("size", ((SIZE_OF)table[4])(out));
        line("pointer", ((POINTER_OF)table[3])(out) != NULL);
        line("release", ((RELEASE_OF)table[2])(out));
    }
}

static void cases(void) {
    static const long inner[4] = {1, 0, 3, 2};
    static const long corner[4] = {0, 0, 2, 2};
    static const long outside[4] = {0, 0, 5, 2};
    HRESULT hr;
    loaded("same", 4, 4, A8R8G8B8, NULL, 4, 4, A8R8G8B8, NULL, 1, 0);
    loaded("to 565", 4, 4, A8R8G8B8, NULL, 4, 4, R5G6B5, NULL, 0xFFFFFFFFu, 0);
    loaded("from 565", 4, 4, R5G6B5, NULL, 4, 4, A8R8G8B8, NULL, 1, 0);
    loaded("shrink", 4, 4, A8R8G8B8, NULL, 2, 2, A8R8G8B8, NULL, 0xFFFFFFFFu, 0);
    loaded("grow point", 2, 2, A8R8G8B8, NULL, 4, 4, A8R8G8B8, NULL, 2, 0);
    loaded("rects", 4, 4, A8R8G8B8, corner, 4, 4, A8R8G8B8, inner, 1, 0);
    loaded("key", 4, 4, A8R8G8B8, NULL, 4, 4, A8R8G8B8, NULL, 1, 0xEF14395Eu);
    loaded("filter 0", 4, 4, A8R8G8B8, NULL, 4, 4, A8R8G8B8, NULL, 0, 0);
    loaded("to rect outside", 4, 4, A8R8G8B8, outside, 4, 4, A8R8G8B8, NULL, 1, 0);
    loaded("from rect outside", 4, 4, A8R8G8B8, NULL, 4, 4, A8R8G8B8, outside, 1, 0);
    loaded("dxt1 to 8888", 4, 4, DXT1, NULL, 4, 4, A8R8G8B8, NULL, 1, 0);
    loaded("8888 to dxt1", 4, 4, A8R8G8B8, NULL, 4, 4, DXT1, NULL, 1, 0);
    loaded("dxt1 to dxt1", 4, 4, DXT1, NULL, 4, 4, DXT1, NULL, 1, 0);
    put("null surfaces\r\n");
    SetLastError(0);
    hr = D3DXLoadSurfaceFromSurface(NULL, NULL, NULL, NULL, NULL, NULL, 1, 0);
    last(hr);
    pooled("default to default", POOL_DEFAULT, POOL_DEFAULT, 4, A8R8G8B8, 1);
    pooled("default to default shrink", POOL_DEFAULT, POOL_DEFAULT, 2, A8R8G8B8, 1);
    pooled("default to default 565", POOL_DEFAULT, POOL_DEFAULT, 4, R5G6B5, 1);
    pooled("system to default", POOL_SYSTEMMEM, POOL_DEFAULT, 4, A8R8G8B8, 1);
    pooled("system to system", POOL_SYSTEMMEM, POOL_SYSTEMMEM, 4, A8R8G8B8, 1);
    pooled("managed to default", POOL_MANAGED, POOL_DEFAULT, 4, A8R8G8B8, 1);
    buffer("buffer 16", 16);
    buffer("buffer 0", 0);
    buffer("buffer huge", 0x7FFFFFF0u);
    put("buffer null out\r\n");
    SetLastError(0);
    hr = D3DXCreateBuffer(4, NULL);
    line("error", GetLastError());
    line("=", (DWORD)hr);
    pooled("default to system", POOL_DEFAULT, POOL_SYSTEMMEM, 4, A8R8G8B8, 1);
}

void entry(void) {
    setup("d3dxsurf");
    objects();
    fill_slots();
    surface_table[3] = (void *)surf_device;
    surface_table[10] = (void *)surf_type;
    table[30] = (void *)update_surface;
    table[32] = (void *)render_target_data;
    table[34] = (void *)stretch_rect;
    cases();
    put("d3dxsurf: end\r\n");
    ExitProcess(42);
}
