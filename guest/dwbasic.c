/*
 * DWriteCreateFactory と、工場の IUnknown。番地は書かず、同じかと NULL かだけを書く。32 ビットと x64 の両方から呼ぶので、ポインタは
 * ポインタの型で渡す。
 */
#include "answer.h"

IMPORT DWORD WINAPI DWriteCreateFactory(DWORD type, const DWORD *iid, void **factory);

typedef DWORD(WINAPI *Count)(void *self);
typedef DWORD(WINAPI *Ask)(void *self, const DWORD *iid, void **out);

#define METHOD(type, object, at) ((type)(*(void ***)(object))[at])
#define UNTOUCHED ((void *)0xCCCCCCCCu)

enum { QUERY_INTERFACE, ADD_REF, RELEASE };

static const DWORD unknown_iid[4] = {0x00000000u, 0x00000000u, 0x000000C0u, 0x46000000u};
static const DWORD factory_iid[4] = {0xB859EE5Au, 0x4B5BD838u, 0xDC1AE8A2u, 0x48DB937Du};
static const DWORD nothing_iid[4] = {0x12345678u, 0x12345678u, 0x12345678u, 0x12345678u};

static void *created(const char *name, DWORD type, const DWORD *iid) {
    void *made = UNTOUCHED;
    DWORD hr;
    DWORD error;
    SetLastError(MARK);
    hr = DWriteCreateFactory(type, iid, &made);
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
    void *other = UNTOUCHED;
    line("addref", METHOD(Count, factory, ADD_REF)(factory));
    line("release", METHOD(Count, factory, RELEASE)(factory));
    line("unknown.hr", METHOD(Ask, factory, QUERY_INTERFACE)(factory, unknown_iid, &other));
    line("unknown.same", other == factory);
    line("unknown.release", METHOD(Count, other, RELEASE)(other));
    other = UNTOUCHED;
    line("nothing.hr", METHOD(Ask, factory, QUERY_INTERFACE)(factory, nothing_iid, &other));
    line("nothing.null", other == NULL);
}

void entry(void) {
    void *shared;
    void *again;
    void *isolated;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    created("type", 2, factory_iid);
    created("iid", 0, nothing_iid);
    shared = created("shared", 0, factory_iid);
    again = created("again", 0, factory_iid);
    isolated = created("isolated", 1, factory_iid);
    if (shared != NULL && again != NULL && isolated != NULL) {
        line("shared.same", shared == again);
        line("isolated.same", shared == isolated);
        methods(shared);
        line("shared.release", METHOD(Count, shared, RELEASE)(shared));
        line("again.release", METHOD(Count, again, RELEASE)(again));
        line("isolated.release", METHOD(Count, isolated, RELEASE)(isolated));
    }
    ExitProcess(42);
}
