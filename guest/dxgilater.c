/*
 * Windows 10 で足された DXGI のインターフェイス (IDXGIFactory3 から 6 と IDXGIAdapter3・4) の照会と、その方法の答え。
 *
 * アダプタの記述とメモリの量は機械で変わるので、CI の Windows (windows-2025) だけで測り、値そのものは書かない。
 */
#include "user.h"
#include "d3d11.h"

typedef DWORD(WINAPI *CREATION_FLAGS)(void *factory);
typedef DWORD(WINAPI *BY_LUID)(void *factory, DWORD low, LONG high, const void *iid, void **out);
typedef DWORD(WINAPI *WARP)(void *factory, const void *iid, void **out);
typedef DWORD(WINAPI *FEATURE)(void *factory, DWORD feature, void *data, DWORD size);
typedef DWORD(WINAPI *BY_PREFERENCE)(void *factory, DWORD index, DWORD preference, const void *iid, void **out);
typedef DWORD(WINAPI *VIDEO_MEMORY)(void *adapter, DWORD node, DWORD segment, void *info);
typedef DWORD(WINAPI *RESERVE)(void *adapter, DWORD node, DWORD segment, unsigned __int64 reservation);

enum { FACTORY3_CREATION_FLAGS = 25, FACTORY4_BY_LUID, FACTORY4_WARP, FACTORY5_FEATURE, FACTORY6_BY_PREFERENCE };
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT DWORD WINAPI CreateDXGIFactory(const IID *iid, void **out);

enum { ADAPTER3_PROTECT_EVENT = 12, ADAPTER3_PROTECT_STOP, ADAPTER3_QUERY_MEMORY, ADAPTER3_SET_RESERVATION, ADAPTER3_BUDGET_EVENT, ADAPTER3_BUDGET_STOP, ADAPTER4_GET_DESC3 };

typedef DWORD(WINAPI *REGISTER)(void *adapter, HANDLE event, DWORD *cookie);
typedef void(WINAPI *UNREGISTER)(void *adapter, DWORD cookie);

static const IID IID_FACTORY0 = {0x7B7166EC, 0x21C7, 0x44AE, {0xB2, 0x1A, 0xC9, 0xAE, 0x32, 0x1A, 0xE3, 0x69}};
static const IID IID_FACTORY3 = {0x25483823, 0xCD46, 0x4C7D, {0x86, 0xCA, 0x47, 0xAA, 0x95, 0xB8, 0x37, 0xBD}};
static const IID IID_FACTORY4 = {0x1BC6EA02, 0xEF36, 0x464F, {0xBF, 0x0C, 0x21, 0xCA, 0x39, 0xE5, 0x16, 0x8A}};
static const IID IID_FACTORY5 = {0x7632E1F5, 0xEE65, 0x4DCA, {0x87, 0xFD, 0x84, 0xCD, 0x75, 0xF8, 0x83, 0x8D}};
static const IID IID_FACTORY6 = {0xC1B6694F, 0xFF09, 0x44A9, {0xB0, 0x3C, 0x77, 0x90, 0x0A, 0x0A, 0x1D, 0x17}};
static const IID IID_ADAPTER3 = {0x645967A4, 0x1392, 0x4310, {0xA7, 0x98, 0x80, 0x53, 0xCE, 0x3E, 0x93, 0xFD}};
static const IID IID_ADAPTER4 = {0x3C8D99D1, 0x4FBF, 0x4181, {0xA8, 0x2C, 0xAF, 0x66, 0xBF, 0x7B, 0xD2, 0x4E}};
static const IID IID_ADAPTER1 = {0x29038F61, 0x3839, 0x4626, {0x91, 0xFD, 0x08, 0x68, 0x79, 0x01, 0x1A, 0x05}};
static const IID IID_UNKNOWN_ = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};

static int compare(const void *left, const void *right, DWORD size) {
    const unsigned char *a = left, *b = right;
    DWORD i;
    for (i = 0; i < size; i++) {
        if (a[i] != b[i]) {
            return 1;
        }
    }
    return 0;
}

static void release(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

static DWORD refs_of(void *object) {
    SLOT(COUNT, object, ADD_REF)(object);
    return SLOT(COUNT, object, RELEASE)(object);
}

static void asked(const char *name, void *object, const IID *iid) {
    void *found = (void *)0x11, *unknown = NULL;
    DWORD answer = SLOT(QUERY, object, QUERY_INTERFACE)(object, iid, &found);
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("same", found == object);
        SLOT(QUERY, found, QUERY_INTERFACE)(found, &IID_UNKNOWN_, &unknown);
        put_value("identity", unknown == object);
        release(unknown);
        put_value("refs", refs_of(object));
        release(found);
    } else {
        put_value("null", found == NULL);
    }
    done();
}

static void adapter_of(const char *name, DWORD answer, void *adapter) {
    static DWORD desc[80];
    put(name);
    put_value("hr", answer);
    put_value("null", adapter == NULL);
    if (answer == 0) {
        fill(desc, sizeof desc, 0);
        SLOT(GET, adapter, ADAPTER2_GET_DESC1)(adapter, desc);
        put_value("flags", desc[73]);
        put_value("refs", refs_of(adapter));
    }
    done();
    release(answer == 0 ? adapter : NULL);
}

static void events(void *adapter) {
    static const DWORD slots[2] = {ADAPTER3_PROTECT_EVENT, ADAPTER3_BUDGET_EVENT};
    DWORD kind, cookie, answer;
    HANDLE event = CreateEventA(NULL, TRUE, FALSE, NULL);
    for (kind = 0; kind < 2; kind++) {
        cookie = 0;
        answer = SLOT(REGISTER, adapter, slots[kind])(adapter, event, &cookie);
        put("register");
        put_value("kind", kind);
        put_value("hr", answer);
        put_value("cookie", cookie != 0);
        put_value("signaled", WaitForSingleObject(event, 0) == 0);
        done();
        ResetEvent(event);
        SLOT(UNREGISTER, adapter, slots[kind] + 1)(adapter, cookie);
        SLOT(UNREGISTER, adapter, slots[kind] + 1)(adapter, cookie);
        cookie = 0x77;
        answer = SLOT(REGISTER, adapter, slots[kind])(adapter, NULL, &cookie);
        put("register.null");
        put_value("hr", answer);
        put_value("cookie", cookie);
        done();
    }
    CloseHandle(event);
}

static void third(void *adapter) {
    static DWORD second[80], third_desc[80];
    DWORD answer;
    fill(second, sizeof second, 0xCC);
    fill(third_desc, sizeof third_desc, 0xCC);
    SLOT(GET, adapter, ADAPTER2_GET_DESC2)(adapter, second);
    answer = SLOT(GET, adapter, ADAPTER4_GET_DESC3)(adapter, third_desc);
    put("desc3");
    put_value("hr", answer);
    put_value("flags2", second[73]);
    put_value("flags3", third_desc[73]);
    put_value("same", compare(second, third_desc, 73 * 4) == 0);
    put_words(third_desc + 74, 2);
    done();
}

static void memory(void *adapter, DWORD segment) {
    unsigned __int64 info[4];
    DWORD answer;
    fill(info, sizeof info, 0xCC);
    answer = SLOT(VIDEO_MEMORY, adapter, ADAPTER3_QUERY_MEMORY)(adapter, 0, segment, info);
    put("memory");
    put_value("segment", segment);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("budget", info[0] != 0);
        put_value("usage", info[1] == 0);
        put_value("available", info[2] != 0);
        put_value("reserved", (DWORD)info[3]);
    }
    done();
}

typedef struct {
    DWORD width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags;
} CHAIN;
typedef DWORD(WINAPI *CREATE_FOR_HWND)(void *factory, void *device, HWND hwnd, const CHAIN *desc, const void *full, void *output, void **chain);
typedef DWORD(WINAPI *PRESENT)(void *chain, DWORD interval, DWORD flags);
typedef DWORD(WINAPI *RESIZE)(void *chain, DWORD buffers, DWORD width, DWORD height, DWORD format, DWORD flags);

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

static void presented(void *chain, DWORD interval, DWORD flags) {
    DWORD answer = SLOT(PRESENT, chain, SWAP_CHAIN3_PRESENT)(chain, interval, flags);
    put("present");
    put_value("interval", interval);
    put_value("flags", flags);
    put_value("hr", answer);
    done();
}

/* 出し方 `effect` と旗 `flags` の鎖を作り、旗を付けた Present と ResizeBuffers を尋ねる。 */
static void tearing_chain(void *factory, HWND window, DWORD effect, DWORD flags) {
    static const DWORD kinds[][2] = {{0, 0}, {0, 0x200}, {1, 0x200}, {0, 0x201}};
    CHAIN desc = {0, 0, 0x1C, 0, 1, 0, 0x20, 2, 0, effect, 0, flags};
    void *chain = NULL;
    DWORD i, answer = SLOT(CREATE_FOR_HWND, factory, FACTORY2_CREATE_SWAP_CHAIN_FOR_HWND)(factory, device, window, &desc, NULL, NULL, &chain);
    put("chain");
    put_value("effect", effect);
    put_value("flags", flags);
    put_value("hr", answer);
    done();
    if (answer != 0) {
        return;
    }
    for (i = 0; i < 4; i++) {
        presented(chain, kinds[i][0], kinds[i][1]);
    }
    line("resize.same", SLOT(RESIZE, chain, SWAP_CHAIN3_RESIZE_BUFFERS)(chain, 0, 0, 0, 0, flags));
    line("resize.without", SLOT(RESIZE, chain, SWAP_CHAIN3_RESIZE_BUFFERS)(chain, 0, 0, 0, 0, 0));
    line("resize.with", SLOT(RESIZE, chain, SWAP_CHAIN3_RESIZE_BUFFERS)(chain, 0, 0, 0, 0, 0x800));
    presented(chain, 0, 0x200);
    release(chain);
}

void entry(void) {
    void *factory = NULL, *adapter = NULL, *found = NULL;
    static DWORD desc[80];
    DWORD i, value, size, answer, low = 0;
    LONG high = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    asked("factory3", factory, &IID_FACTORY3);
    asked("factory4", factory, &IID_FACTORY4);
    asked("factory5", factory, &IID_FACTORY5);
    asked("factory6", factory, &IID_FACTORY6);
    line("creation.flags", SLOT(CREATION_FLAGS, factory, FACTORY3_CREATION_FLAGS)(factory));
    for (size = 0; size <= 8; size += 4) {
        value = 0xCCCCCCCCu;
        answer = SLOT(FEATURE, factory, FACTORY5_FEATURE)(factory, 0, &value, size);
        put("tearing");
        put_value("size", size);
        put_value("hr", answer);
        put_value("value", value);
        done();
    }
    value = 0xCCCCCCCCu;
    answer = SLOT(FEATURE, factory, FACTORY5_FEATURE)(factory, 1, &value, 4);
    put("feature1");
    put_value("hr", answer);
    put_value("value", value);
    done();
    for (i = 0; SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS1)(factory, i, &adapter) == 0; i++) {
        line("adapter", i);
        fill(desc, sizeof desc, 0);
        SLOT(GET, adapter, ADAPTER2_GET_DESC1)(adapter, desc);
        low = desc[71];
        high = (LONG)desc[72];
        asked("adapter3", adapter, &IID_ADAPTER3);
        asked("adapter4", adapter, &IID_ADAPTER4);
        found = (void *)0x11;
        answer = SLOT(BY_LUID, factory, FACTORY4_BY_LUID)(factory, low, high, &IID_ADAPTER1, &found);
        put("luid");
        put_value("same", found == adapter);
        done();
        adapter_of("by.luid", answer, found);
        memory(adapter, 0);
        memory(adapter, 1);
        memory(adapter, 2);
        for (value = 0; value < 2; value++) {
            answer = SLOT(RESERVE, adapter, ADAPTER3_SET_RESERVATION)(adapter, 0, value, 0x1000);
            line("reserve", answer);
            memory(adapter, value);
        }
        answer = SLOT(RESERVE, adapter, ADAPTER3_SET_RESERVATION)(adapter, 1, 0, 0x1000);
        line("reserve.node1", answer);
        events(adapter);
        third(adapter);
        release(adapter);
    }
    found = (void *)0x11;
    answer = SLOT(BY_LUID, factory, FACTORY4_BY_LUID)(factory, 0x12345678u, 0x9ABC, &IID_ADAPTER1, &found);
    adapter_of("by.luid.none", answer, found);
    found = (void *)0x11;
    answer = SLOT(WARP, factory, FACTORY4_WARP)(factory, &IID_ADAPTER1, &found);
    adapter_of("warp", answer, found);
    for (value = 0; value <= 3; value++) {
        for (i = 0; i < 4; i++) {
            found = (void *)0x11;
            answer = SLOT(BY_PREFERENCE, factory, FACTORY6_BY_PREFERENCE)(factory, i, value, &IID_ADAPTER1, &found);
            put("preference");
            put_value("value", value);
            put_value("index", i);
            done();
            adapter_of("  found", answer, found);
            if (answer != 0) {
                break;
            }
        }
    }
    {
        static WNDCLASSA wc;
        HWND window;
        wc.proc = DefWindowProcA;
        wc.instance = GetModuleHandleA(NULL);
        wc.class_name = "later";
        RegisterClassA(&wc);
        window = CreateWindowExA(0, "later", "later", 0x00CF0000u, 10, 10, 206, 109, NULL, NULL, GetModuleHandleA(NULL), NULL);
        ShowWindow(window, 5);
        open_device();
        tearing_chain(factory, window, 4, 0x800);
        tearing_chain(factory, window, 3, 0x800);
        tearing_chain(factory, window, 0, 0x800);
        tearing_chain(factory, window, 4, 0);
    }
    {
        void *old = NULL;
        CreateDXGIFactory(&IID_FACTORY0, &old);
        asked("old.factory3", old, &IID_FACTORY3);
        asked("old.factory4", old, &IID_FACTORY4);
        asked("old.factory5", old, &IID_FACTORY5);
        asked("old.factory6", old, &IID_FACTORY6);
        line("old.warp.null", SLOT(WARP, old, FACTORY4_WARP)(old, &IID_ADAPTER1, NULL));
        line("old.luid.null", SLOT(BY_LUID, old, FACTORY4_BY_LUID)(old, 0, 0, &IID_ADAPTER1, NULL));
        line("old.preference.null", SLOT(BY_PREFERENCE, old, FACTORY6_BY_PREFERENCE)(old, 0, 0, &IID_ADAPTER1, NULL));
        found = (void *)0x11;
        line("old.warp.iid", SLOT(WARP, old, FACTORY4_WARP)(old, &IID_FACTORY3, &found));
        put_value("  null", found == NULL);
        done();
        release(old);
    }
    for (i = 0; SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS1)(factory, i, &adapter) == 0; i++) {
        unsigned __int64 info[4];
        DWORD kind, cookie;
        HANDLE event = CreateEventA(NULL, TRUE, FALSE, NULL);
        line("node1.memory", SLOT(VIDEO_MEMORY, adapter, ADAPTER3_QUERY_MEMORY)(adapter, 1, 0, info));
        for (kind = 0; kind < 2; kind++) {
            static const DWORD slots[2] = {ADAPTER3_PROTECT_EVENT, ADAPTER3_BUDGET_EVENT};
            DWORD turn;
            for (turn = 0; turn < 3; turn++) {
                cookie = 0x77;
                value = SLOT(REGISTER, adapter, slots[kind])(adapter, turn == 2 ? (HANDLE)0x1234 : event, &cookie);
                put("again");
                put_value("kind", kind);
                put_value("hr", value);
                put_value("cookie", cookie);
                put_value("signaled", WaitForSingleObject(event, 0) == 0);
                done();
                ResetEvent(event);
            }
        }
        for (kind = 0; kind < 2; kind++) {
            static const DWORD slots[2] = {ADAPTER3_PROTECT_EVENT, ADAPTER3_BUDGET_EVENT};
            line("no.cookie", SLOT(REGISTER, adapter, slots[kind])(adapter, event, NULL));
        }
        for (kind = 0; kind < 2; kind++) {
            static const DWORD slots[2] = {ADAPTER3_PROTECT_EVENT, ADAPTER3_BUDGET_EVENT};
            SetLastError(0x55);
            value = SLOT(REGISTER, adapter, slots[kind])(adapter, (HANDLE)0x1234, &cookie);
            put("closed");
            put_value("hr", value);
            put_value("error", GetLastError());
            done();
        }
        CloseHandle(event);
        release(adapter);
    }
    release(factory);
    ExitProcess(42);
}
