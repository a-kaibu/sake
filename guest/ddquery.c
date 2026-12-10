/*
 * DirectDraw 7 の残りの照会: GetDeviceIdentifier・GetMonitorFrequency・
 * GetGDISurface・FlipToGDISurface・GetSurfaceFromDC の規則を測る。
 *
 * DDDEVICEIDENTIFIER2 の配置は資料に頼らず、受け付ける大きさを走査してから
 * 書かれたバイトをそのまま写す。文字列は実行のたびに変わらないはず。
 */
#include "out.h"
#include "ddraw.h"

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    HRESULT hr;
    DWORD freq;
    SURFACE *gdi;
    DWORD si;
    DWORD wi;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));

    /* GetMonitorFrequency */
    freq = 0xdeadbeef;
    line("freq", (DWORD)dd7->vtbl->get_monitor_frequency(dd7, &freq));
    line("freq=", freq);

    /* GetGDISurface — 主面のない今は何が返るか */
    gdi = NULL;
    line("gdisurf", (DWORD)dd7->vtbl->get_gdi_surface(dd7, &gdi));
    line("gdisurf-null", (DWORD)(gdi == NULL));

    /* FlipToGDISurface — 主面がなくても呼べるか */
    line("flipgdi", (DWORD)dd7->vtbl->flip_to_gdi_surface(dd7));

    /* GetSurfaceFromDC — 知らない DC */
    gdi = NULL;
    line("fromdc", (DWORD)dd7->vtbl->get_surface_from_dc(dd7, NULL, &gdi));

    /* GetDeviceIdentifier — 大きさの走査 */
    {
        static BYTE buf[2048];
        DWORD found;
        found = 0;
        for (si = 0x20; si <= 0x800; si = si + 0x40) {
            zero_bytes(buf, sizeof buf);
            *(DWORD *)buf = si;
            hr = (HRESULT)dd7->vtbl->get_device_identifier(dd7, buf, 0);
            if ((DWORD)hr == 0) {
                put("did-ok-size=");
                put_hex(si);
                put("\r\n");
                found = si;
            }
        }
        line("did-scan-done", 1);
        line("did-null", (DWORD)dd7->vtbl->get_device_identifier(dd7, NULL, 0));
        if (found != 0) {
            zero_bytes(buf, sizeof buf);
            *(DWORD *)buf = found;
            line("did", (DWORD)dd7->vtbl->get_device_identifier(dd7, buf, 0));
            /* 非零の DWORD を全部出す — 文字列の ASCII は読めないが配置は分かる */
            for (wi = 0; wi < found / 4; wi = wi + 1) {
                DWORD v = *(DWORD *)(buf + wi * 4);
                if (v != 0) {
                    put("did.");
                    put_hex(wi);
                    put("=");
                    put_hex(v);
                    put("\r\n");
                }
            }
        }
    }

    ExitProcess(42);
    return 42;
}
