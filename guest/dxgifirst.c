/*
 * DXGI の工場・アダプタ・出力の縦断シナリオ (体験版 35b2 の Unity が Direct3D 11 の装置を作る前に呼ぶ順)。
 *
 * - CreateDXGIFactory1・CreateDXGIFactory の答え、参照の数、QueryInterface の通る形、知らない形と NULL。
 * - EnumAdapters1・EnumAdapters の全てのアダプタの説明 (GetDesc・GetDesc1) と出力 (GetDesc)。終わりの番号の答え。
 * - 同じ番号を二度尋ねたときの番地、アダプタの親、手放した後の数。
 *
 * アダプタの LUID と画面のハンドルは実行ごとに違うので、0 でないかだけを書く。画面の大きさは GetSystemMetrics と同じかを書く。名前は ASCII の外を ? で書く。
 */
#include "dxgi.h"

IMPORT DWORD WINAPI CreateDXGIFactory(const IID *iid, void **out);
IMPORT DWORD WINAPI CreateDXGIFactory1(const IID *iid, void **out);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI GlobalMemoryStatusEx(DWORD *status);
IMPORT HANDLE WINAPI MonitorFromWindow(HANDLE window, DWORD flags);

typedef struct {
    unsigned short description[128];
    DWORD vendor, device, subsystem, revision;
    DWORD video, system, shared;
    DWORD luid_low, luid_high;
    DWORD flags;
    DWORD beyond;
} ADAPTER;

typedef struct {
    unsigned short name[32];
    LONG left, top, right, bottom;
    BOOL attached;
    DWORD rotation;
    HANDLE monitor;
    DWORD beyond;
} OUTPUT;

static void put_wide(const unsigned short *text, DWORD most) {
    char one[2] = {0, 0};
    DWORD i;
    put("\"");
    for (i = 0; i < most && text[i] != 0; i++) {
        one[0] = text[i] >= 0x20 && text[i] < 0x7F ? (char)text[i] : '?';
        put(one);
    }
    put("\"");
}

static void fill(void *into, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i++) {
        ((unsigned char *)into)[i] = 0xCC;
    }
}

static void describe(void *adapter, DWORD slot, const char *name) {
    static ADAPTER desc;
    DWORD answer, i, tail = 1;
    fill(&desc, sizeof desc);
    answer = SLOT(GET, adapter, slot)(adapter, &desc);
    put(name);
    put_value("hr", answer);
    put(" ");
    put_wide(desc.description, 128);
    for (i = 0; i < 128 && desc.description[i] != 0; i++) {
    }
    for (; i < 128; i++) {
        tail &= desc.description[i] == 0;
    }
    put_value("zero_tail", tail);
    put_value("vendor", desc.vendor);
    put_value("device", desc.device);
    put_value("subsystem", desc.subsystem);
    put_value("revision", desc.revision);
    put_value("video", desc.video);
    put_value("system", desc.system);
    put_value("shared_any", desc.shared != 0);
    put_value("shared_raw", desc.shared);
    put_value("luid_raw", desc.luid_low);
    put_value("luid", (desc.luid_low | desc.luid_high) != 0);
    put_value("flags", desc.flags);
    put_value("beyond", desc.beyond);
    put("\r\n");
}

static void outputs(void *adapter) {
    static OUTPUT desc;
    DWORD i;
    for (i = 0; i < 8; i++) {
        void *output = (void *)0x11;
        DWORD answer = SLOT(ENUM, adapter, ADAPTER2_ENUM_OUTPUTS)(adapter, i, &output);
        put("  output");
        put_value("index", i);
        put_value("hr", answer);
        put_value("null", output == NULL);
        if (answer != 0) {
            put("\r\n");
            return;
        }
        fill(&desc, sizeof desc);
        put_value("desc", SLOT(GET, output, OUTPUT_GET_DESC)(output, &desc));
        put(" ");
        put_wide(desc.name, 32);
        put_value("left", (DWORD)desc.left);
        put_value("top", (DWORD)desc.top);
        put_value("wide", desc.right == GetSystemMetrics(0));
        put_value("high", desc.bottom == GetSystemMetrics(1));
        put_value("attached", (DWORD)desc.attached);
        put_value("rotation", desc.rotation);
        put_value("monitor", desc.monitor != NULL);
        put_value("monitor_raw", (DWORD)desc.monitor);
        put_value("right_raw", (DWORD)desc.right);
        put_value("bottom_raw", (DWORD)desc.bottom);
        put_value("beyond", desc.beyond);
        put_value("release", SLOT(COUNT, output, RELEASE)(output));
        put("\r\n");
    }
}

static void adapters(void *factory, DWORD slot) {
    DWORD i;
    for (i = 0; i < 8; i++) {
        void *adapter = (void *)0x11, *again = NULL, *parent = NULL;
        DWORD answer = SLOT(ENUM, factory, slot)(factory, i, &adapter);
        put("adapter");
        put_value("index", i);
        put_value("hr", answer);
        put_value("null", adapter == NULL);
        put_value("factory", count(factory));
        put("\r\n");
        if (answer != 0) {
            break;
        }
        describe(adapter, ADAPTER2_GET_DESC, "  desc ");
        put_value("  count", count(adapter));
        SLOT(ENUM, factory, slot)(factory, i, &again);
        put_value("again.same", again == adapter);
        put_value("release", SLOT(COUNT, again, RELEASE)(again));
        put_value("parent", SLOT(QUERY, adapter, FACTORY2_GET_PARENT)(adapter, &IID_DXGI_FACTORY, &parent));
        put_value("parent.same", parent == factory);
        put_value("parent.count", SLOT(COUNT, parent, RELEASE)(parent));
        put("\r\n  ");
        ask("unknown", adapter, &IID_UNKNOWN);
        put("  ");
        ask("adapter", adapter, &IID_DXGI_ADAPTER);
        put("  ");
        ask("adapter1", adapter, &IID_DXGI_ADAPTER1);
        put("  ");
        ask("adapter2", adapter, &IID_DXGI_ADAPTER2);
        put("  ");
        ask("nothing", adapter, &IID_NOTHING);
        again = NULL;
        if (SLOT(QUERY, adapter, QUERY_INTERFACE)(adapter, &IID_DXGI_ADAPTER1, &again) == 0) {
            describe(again, ADAPTER2_GET_DESC1, "  desc1");
            SLOT(COUNT, again, RELEASE)(again);
        }
        outputs(adapter);
        put_value("  last", SLOT(COUNT, adapter, RELEASE)(adapter));
        put("\r\n");
    }
    put_value("enum.null", SLOT(ENUM, factory, slot)(factory, 0, NULL));
    put("\r\n");
}

static void factory(const char *name, DWORD(WINAPI *create)(const IID *, void **), const IID *iid, DWORD slot) {
    void *made = (void *)0x11;
    DWORD answer;
    put(name);
    answer = create(iid, &made);
    put_value("hr", answer);
    put_value("null", made == NULL);
    if (answer != 0) {
        put("\r\n");
        return;
    }
    put_value("count", count(made));
    put("\r\n");
    ask("unknown", made, &IID_UNKNOWN);
    ask("factory", made, &IID_DXGI_FACTORY);
    ask("factory1", made, &IID_DXGI_FACTORY1);
    ask("factory2", made, &IID_DXGI_FACTORY2);
    ask("adapter", made, &IID_DXGI_ADAPTER);
    ask("nothing", made, &IID_NOTHING);
    adapters(made, slot);
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dxgifirst: start\r\n");
    {
        static DWORD status[16];
        status[0] = 64;
        GlobalMemoryStatusEx(status);
        put_value("total_low", status[2]);
        put_value("total_high", status[3]);
        put_value("primary", (DWORD)MonitorFromWindow(NULL, 1));
        put("\r\n");
    }
    factory("create1.factory", CreateDXGIFactory1, &IID_DXGI_FACTORY, FACTORY2_ENUM_ADAPTERS);
    factory("create.factory", CreateDXGIFactory, &IID_DXGI_FACTORY, FACTORY2_ENUM_ADAPTERS);
    factory("create1.factory1", CreateDXGIFactory1, &IID_DXGI_FACTORY1, FACTORY2_ENUM_ADAPTERS1);
    factory("create1.nothing", CreateDXGIFactory1, &IID_NOTHING, FACTORY2_ENUM_ADAPTERS);
    factory("create.adapter", CreateDXGIFactory, &IID_DXGI_ADAPTER, FACTORY2_ENUM_ADAPTERS);
    put("dxgifirst: end\r\n");
    ExitProcess(42);
}
