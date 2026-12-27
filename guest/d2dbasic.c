/*
 * D2D1CreateFactory と、工場の IUnknown・ReloadSystemMetrics・GetDesktopDpi。番地は書かず、同じかと NULL かだけを書く。
 * 32 ビットと x64 の両方から呼ぶので、ポインタはポインタの型で渡す。
 */
#include "answer.h"

IMPORT DWORD WINAPI D2D1CreateFactory(DWORD type, const DWORD *iid, const DWORD *options, void **factory);

int _fltused = 0;

typedef DWORD(WINAPI *Count)(void *self);
typedef DWORD(WINAPI *Ask)(void *self, const DWORD *iid, void **out);
typedef void(WINAPI *Dpi)(void *self, DWORD *across, DWORD *down);

#define METHOD(type, object, at) ((type)(*(void ***)(object))[at])
#define UNTOUCHED ((void *)0xCCCCCCCCu)

enum { QUERY_INTERFACE, ADD_REF, RELEASE, RELOAD_SYSTEM_METRICS, GET_DESKTOP_DPI };

static const DWORD unknown_iid[4] = {0x00000000u, 0x00000000u, 0x000000C0u, 0x46000000u};
static const DWORD factory_iid[4] = {0x06152247u, 0x465A6F50u, 0x8B114592u, 0x07603BFDu};
static const DWORD factory2_iid[4] = {0x94F81A73u, 0x43769212u, 0x6AB1589Cu, 0x92390D3Au};
static const DWORD nothing_iid[4] = {0x12345678u, 0x12345678u, 0x12345678u, 0x12345678u};

static void *created(const char *name, DWORD type, const DWORD *iid, const DWORD *options) {
    void *made = UNTOUCHED;
    DWORD hr;
    DWORD error;
    SetLastError(1234);
    hr = D2D1CreateFactory(type, iid, options, &made);
    error = GetLastError();
    put(name);
    put("\r\n");
    line("  hr", hr);
    line("  error", error);
    line("  null", made == NULL);
    line("  untouched", made == UNTOUCHED);
    return made == UNTOUCHED ? NULL : made;
}

static void methods(void *factory) {
    void *same = NULL;
    DWORD across = 0;
    DWORD down = 0;
    line("addref", METHOD(Count, factory, ADD_REF)(factory));
    line("release", METHOD(Count, factory, RELEASE)(factory));
    line("unknown.hr", METHOD(Ask, factory, QUERY_INTERFACE)(factory, unknown_iid, &same));
    line("unknown.same", same == factory);
    line("unknown.release", METHOD(Count, factory, RELEASE)(factory));
    same = NULL;
    line("factory2.hr", METHOD(Ask, factory, QUERY_INTERFACE)(factory, factory2_iid, &same));
    line("factory2.same", same == factory);
    line("factory2.release", METHOD(Count, factory, RELEASE)(factory));
    same = UNTOUCHED;
    line("nothing.hr", METHOD(Ask, factory, QUERY_INTERFACE)(factory, nothing_iid, &same));
    line("nothing.untouched", same == UNTOUCHED);
    line("reload", METHOD(Count, factory, RELOAD_SYSTEM_METRICS)(factory));
    METHOD(Dpi, factory, GET_DESKTOP_DPI)(factory, &across, &down);
    line("dpi.across", across);
    line("dpi.down", down);
    line("last", METHOD(Count, factory, RELEASE)(factory));
}

void entry(void) {
    static const DWORD level = 1;
    static const DWORD unknown_level = 9;
    void *factory;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    factory = created("factory", 0, factory_iid, NULL);
    if (factory != NULL) {
        methods(factory);
    }
    factory = created("threaded", 1, factory2_iid, &level);
    if (factory != NULL) {
        line("release", METHOD(Count, factory, RELEASE)(factory));
    }
    created("type", 2, factory_iid, NULL);
    created("level", 0, factory_iid, &unknown_level);
    created("iid", 0, nothing_iid, NULL);
    ExitProcess(42);
}
