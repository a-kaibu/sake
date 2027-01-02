/*
 * Windows 10 で足された DXGI のインターフェイス (IDXGIFactory3 から 6 と IDXGIAdapter3・4) の照会と、その方法の答え。
 *
 * アダプタの記述とメモリの量は機械で変わるので、CI の Windows (windows-2025) だけで測り、値そのものは書かない。
 */
#include "user.h"
#include "d3d11.h"

typedef DWORD(WINAPI *QUERY)(void *object, const void *iid, void **out);
typedef DWORD(WINAPI *CREATION_FLAGS)(void *factory);
typedef DWORD(WINAPI *BY_LUID)(void *factory, DWORD low, LONG high, const void *iid, void **out);
typedef DWORD(WINAPI *WARP)(void *factory, const void *iid, void **out);
typedef DWORD(WINAPI *FEATURE)(void *factory, DWORD feature, void *data, DWORD size);
typedef DWORD(WINAPI *BY_PREFERENCE)(void *factory, DWORD index, DWORD preference, const void *iid, void **out);
typedef DWORD(WINAPI *VIDEO_MEMORY)(void *adapter, DWORD node, DWORD segment, void *info);
typedef DWORD(WINAPI *RESERVE)(void *adapter, DWORD node, DWORD segment, unsigned __int64 reservation);

enum { FACTORY3_CREATION_FLAGS = 25, FACTORY4_BY_LUID, FACTORY4_WARP, FACTORY5_FEATURE, FACTORY6_BY_PREFERENCE };
enum { ADAPTER3_QUERY_MEMORY = 14, ADAPTER3_SET_RESERVATION = 15 };

static const GUID IID_FACTORY3 = {0x25483823, 0xCD46, 0x4C7D, {0x86, 0xCA, 0x47, 0xAA, 0x95, 0xB8, 0x37, 0xBD}};
static const GUID IID_FACTORY4 = {0x1BC6EA02, 0xEF36, 0x464F, {0xBF, 0x0C, 0x21, 0xCA, 0x39, 0xE5, 0x16, 0x8A}};
static const GUID IID_FACTORY5 = {0x7632E1F5, 0xEE65, 0x4DCA, {0x87, 0xFD, 0x84, 0xCD, 0x75, 0xF8, 0x83, 0x8D}};
static const GUID IID_FACTORY6 = {0xC1B6694F, 0xFF09, 0x44A9, {0xB0, 0x3C, 0x77, 0x90, 0x0A, 0x0A, 0x1D, 0x17}};
static const GUID IID_ADAPTER3 = {0x645967A4, 0x1392, 0x4310, {0xA7, 0x98, 0x80, 0x53, 0xCE, 0x3E, 0x93, 0xFD}};
static const GUID IID_ADAPTER4 = {0x3C8D99D1, 0x4FBF, 0x4181, {0xA8, 0x2C, 0xAF, 0x66, 0xBF, 0x7B, 0xD2, 0x4E}};
static const GUID IID_ADAPTER1 = {0x29038F61, 0x3839, 0x4626, {0x91, 0xFD, 0x08, 0x68, 0x79, 0x01, 0x1A, 0x05}};
static const GUID IID_UNKNOWN = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};

static void release(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

static DWORD count(void *object) {
    SLOT(COUNT, object, ADD_REF)(object);
    return SLOT(COUNT, object, RELEASE)(object);
}

static void asked(const char *name, void *object, const GUID *iid) {
    void *found = (void *)0x11, *unknown = NULL;
    DWORD answer = SLOT(QUERY, object, QUERY_INTERFACE)(object, iid, &found);
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("same", found == object);
        SLOT(QUERY, found, QUERY_INTERFACE)(found, &IID_UNKNOWN, &unknown);
        put_value("identity", unknown == object);
        release(unknown);
        put_value("refs", count(object));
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
        put_value("refs", count(adapter));
    }
    done();
    release(answer == 0 ? adapter : NULL);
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
        low = desc[74];
        high = (LONG)desc[75];
        asked("adapter3", adapter, &IID_ADAPTER3);
        asked("adapter4", adapter, &IID_ADAPTER4);
        found = (void *)0x11;
        answer = SLOT(BY_LUID, factory, FACTORY4_BY_LUID)(factory, low, high, &IID_ADAPTER1, &found);
        put_value("same", found == adapter);
        done();
        adapter_of("by.luid", answer, found);
        memory(adapter, 0);
        memory(adapter, 1);
        memory(adapter, 2);
        answer = SLOT(RESERVE, adapter, ADAPTER3_SET_RESERVATION)(adapter, 0, 0, 0);
        line("reserve", answer);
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
    release(factory);
    ExitProcess(42);
}
