/*
 * DirectDraw 7 の照会: GetCaps・GetDisplayMode・EnumSurfaces・GetFourCCCodes の規則を測る。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。画面の大きさやメモリの量は
 * 参照機の答えで、そのまま写す機械の規則を測る。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_3DDEVICE 0x2000u

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static DWORD enum_count;
static DWORD enum_flags_seen[8];
static DWORD enum_seen;

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* EnumSurfaces のコールバック — 面の caps を集める。 */
static HRESULT WINAPI surfaces_cb(SURFACE *surface, DDSURFACEDESC2 *desc, void *ctx) {
    DWORD at = enum_count & 7;
    (void)ctx;
    enum_flags_seen[at] = desc->caps.caps;
    enum_count = enum_count + 1;
    if (surface) {
        enum_seen = enum_seen + 1;
    }
    return 1;
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    DDSURFACEDESC2 mode;
    DDSURFACEDESC2 desc;
    SURFACE *s1;
    SURFACE *s2;
    HRESULT hr;
    DWORD i;
    DWORD codes[4];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));

    /* GetCaps — 正しい構造の大きさをまず測る。バッファはたっぷり用意する */
    {
        static BYTE buf[2048];
        DWORD si;
        for (si = 0x100; si <= 0x200; si = si + 4) {
            HRESULT shr;
            zero_bytes(buf, sizeof buf);
            *(DWORD *)buf = si;
            shr = dd7->vtbl->get_caps(dd7, buf, NULL);
            if (shr == 0) {
                put("caps-ok-size=");
                put_hex(si);
                put("\r\n");
            }
        }
        line("caps-scan-done", 1);
        /* 0x17c (DX7) で全部読む — 参照機の答えをそのまま写す */
        {
            DWORD wi;
            zero_bytes(buf, sizeof buf);
            *(DWORD *)buf = 0x17c;
            hr = dd7->vtbl->get_caps(dd7, buf, NULL);
            line("caps7", (DWORD)hr);
            for (wi = 0; wi < 0x17c / 4; wi = wi + 1) {
                DWORD v = *(DWORD *)(buf + wi * 4);
                if (v != 0) {
                    put("c7.");
                    put_hex(wi);
                    put("=");
                    put_hex(v);
                    put("\r\n");
                }
            }
            /* HEL 側も — 違いがあるか */
            zero_bytes(buf, sizeof buf);
            *(DWORD *)buf = 0x17c;
            {
                static BYTE hel[2048];
                zero_bytes(hel, sizeof hel);
                *(DWORD *)hel = 0x17c;
                line("caps7-hel", (DWORD)dd7->vtbl->get_caps(dd7, NULL, hel));
                for (wi = 0; wi < 0x17c / 4; wi = wi + 1) {
                    DWORD v = *(DWORD *)(hel + wi * 4);
                    if (v != 0) {
                        put("h7.");
                        put_hex(wi);
                        put("=");
                        put_hex(v);
                        put("\r\n");
                    }
                }
            }
        }
        line("caps-null", (DWORD)dd7->vtbl->get_caps(dd7, NULL, NULL));
        zero_bytes(buf, sizeof buf);
        line("caps-nosize", (DWORD)dd7->vtbl->get_caps(dd7, buf, NULL));
    }

    /* GetDisplayMode */
    zero_bytes(&mode, sizeof mode);
    mode.size = sizeof mode;
    line("mode", (DWORD)dd7->vtbl->get_display_mode(dd7, &mode));
    put("mode=");
    put_hex(mode.width);
    put(",");
    put_hex(mode.height);
    put(",");
    put_hex(mode.format.bit_count);
    put(" flags=");
    put_hex(mode.flags);
    put(" pf=");
    put_hex(mode.format.flags);
    put("\r\n");

    /* EnumSurfaces — 面を2つ作ってから列挙する */
    zero_bytes(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    desc.width = 8;
    desc.height = 4;
    desc.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    s1 = NULL;
    line("s1", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &s1, NULL));
    desc.width = 16;
    desc.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE;
    s2 = NULL;
    line("s2", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &s2, NULL));
    /* DDENUMSURFACES_ALL=1 で全部、コールバックは 1 を返す (続ける) */
    enum_count = 0;
    enum_seen = 0;
    line("enum-all", (DWORD)dd7->vtbl->enum_surfaces(dd7, 0x11, NULL, NULL, surfaces_cb));
    line("enum-n", enum_count);
    put("enum-caps=");
    for (i = 0; i < enum_count && i < 4; i = i + 1) {
        put(" ");
        put_hex(enum_flags_seen[i]);
    }
    put("\r\n");
    /* コールバックが 0 を返すと止まるか — 別の小さなコールバックで */
    line("enum-null", (DWORD)dd7->vtbl->enum_surfaces(dd7, 0x11, NULL, NULL, NULL));

    /* GetFourCCCodes */
    codes[0] = 4;
    codes[1] = 0;
    codes[2] = 0;
    codes[3] = 0;
    line("fourcc", (DWORD)dd7->vtbl->get_four_cc_codes(dd7, &codes[0], &codes[1]));
    put("fourcc-n=");
    put_hex(codes[0]);
    put("\r\n");
    (void)s1;
    (void)s2;
    ExitProcess(42);
    return 42;
}
