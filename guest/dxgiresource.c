/*
 * IDXGIResource1 の使い道 (GetUsage) と追い出しの順 (SetEvictionPriority・GetEvictionPriority) と、IDXGIDevice3 の順と遅れ。
 *
 * - 使い道は、作り方の組 (使い方・結び先・CPU の触り方・共有) ごと、バッファと 1D・2D・3D のテクスチャごと。
 * - 追い出しの順は、IDXGIResource と ID3D11Resource のどちらから入れても、両方から読む。
 */
#include "d3d11.h"

static const IID IID_RESOURCE = {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}};
static const IID IID_DEVICE = {0x77db970f, 0x6276, 0x48ba, {0xba, 0x28, 0x07, 0x01, 0x43, 0xb4, 0x39, 0x2c}};

typedef DWORD(WINAPI *TWO)(void *object, DWORD value);

typedef struct {
    DWORD usage, bind, cpu, misc;
} WAY;

static const WAY WAYS[] = {
    {USAGE_DEFAULT, BIND_SRV, 0, 0}, {USAGE_DEFAULT, BIND_RTV, 0, 0}, {USAGE_DEFAULT, BIND_UAV, 0, 0}, {USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0},
    {USAGE_DEFAULT, BIND_SRV | BIND_RTV | BIND_UAV, 0, 0}, {USAGE_DEFAULT, 0, 0, 0}, {USAGE_DEFAULT, BIND_SRV, 0, MISC_SHARED},
    {USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, MISC_SHARED}, {USAGE_DYNAMIC, BIND_SRV, CPU_WRITE, 0}, {USAGE_STAGING, 0, CPU_READ, 0},
    {USAGE_STAGING, 0, CPU_WRITE, 0}, {USAGE_STAGING, 0, CPU_READ | CPU_WRITE, 0}, {USAGE_IMMUTABLE, BIND_SRV, 0, 0},
    {USAGE_DEFAULT, BIND_VB, 0, 0}, {USAGE_DEFAULT, BIND_IB, 0, 0}, {USAGE_DEFAULT, BIND_CB, 0, 0}, {USAGE_DEFAULT, BIND_SO, 0, 0},
    {USAGE_DEFAULT, BIND_VB | BIND_SRV, 0, 0}, {USAGE_DYNAMIC, BIND_VB, CPU_WRITE, 0}, {USAGE_IMMUTABLE, BIND_CB, 0, 0},
};
static unsigned char bytes[4096];

static void *made(const char *name, DWORD kind, const WAY *way, DWORD format) {
    static const INITIAL data[4] = {{bytes, 64, 256}, {bytes, 64, 256}, {bytes, 64, 256}, {bytes, 64, 256}};
    const DWORD buffer[] = {64, way->usage, way->bind, way->cpu, way->misc, 0};
    const DWORD line1[] = {4, 1, 1, format, way->usage, way->bind, way->cpu, way->misc};
    const DWORD plane[] = {4, 4, 1, 1, format, 1, 0, way->usage, way->bind, way->cpu, way->misc};
    const DWORD volume[] = {4, 4, 4, 1, format, way->usage, way->bind, way->cpu, way->misc};
    const DWORD *descs[] = {buffer, line1, plane, volume};
    void *out = NULL;
    DWORD answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER + kind)(device, descs[kind], way->usage == USAGE_IMMUTABLE ? data : NULL, &out);
    put(name);
    put_value("kind", kind);
    put_value("usage", way->usage);
    put_value("bind", way->bind);
    put_value("cpu", way->cpu);
    put_value("misc", way->misc);
    put_value("format", format);
    if (answer != 0) {
        put_value("hr", answer);
        done();
        return NULL;
    }
    return out;
}

static void usage(DWORD kind, const WAY *way, DWORD format) {
    void *resource = made("usage", kind, way, format), *dxgi = NULL;
    DWORD got = 0xCCCCCCCC;
    if (resource == NULL) {
        return;
    }
    SLOT(QUERY, resource, QUERY_INTERFACE)(resource, &IID_RESOURCE, &dxgi);
    SetLastError(1234u);
    put_value("get", SLOT(GET, dxgi, DXGI_RESOURCE1_GET_USAGE)(dxgi, &got));
    put_value("value", got);
    put_value("error", GetLastError());
    done();
    SLOT(COUNT, dxgi, RELEASE)(dxgi);
    SLOT(COUNT, resource, RELEASE)(resource);
}

static void both(const char *name, void *resource, void *dxgi, DWORD answer) {
    DWORD got = 0xCCCCCCCC;
    put(name);
    put_value("hr", answer);
    put_value("get", SLOT(GET, dxgi, DXGI_RESOURCE1_GET_EVICTION_PRIORITY)(dxgi, &got));
    put_value("value", got);
    put_value("other", SLOT(COUNT, resource, RESOURCE_GET_PRIORITY)(resource));
    put_value("error", GetLastError());
    done();
}

static void priorities(DWORD kind) {
    static const DWORD VALUES[] = {0, 1, 0x27FFFFFF, 0x28000000, 0x28000001, 0x50000000, 0x60000000, 0x78000000, 0x78000001, 0xA0000000, 0xC8000000, 0xC8000001, 0xFFFFFFFF};
    static const WAY way = {USAGE_DEFAULT, BIND_SRV, 0, 0};
    void *resource = made("priority", kind, &way, 28), *dxgi = NULL;
    DWORD i;
    done();
    SLOT(QUERY, resource, QUERY_INTERFACE)(resource, &IID_RESOURCE, &dxgi);
    SetLastError(1234u);
    both("priority.first", resource, dxgi, 0);
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        SLOT(TWO, resource, RESOURCE_SET_PRIORITY)(resource, 0x50000000);
        SetLastError(1234u);
        both("priority.dxgi", resource, dxgi, SLOT(TWO, dxgi, DXGI_RESOURCE1_SET_EVICTION_PRIORITY)(dxgi, VALUES[i]));
    }
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        SLOT(TWO, dxgi, DXGI_RESOURCE1_SET_EVICTION_PRIORITY)(dxgi, 0x50000000);
        SetLastError(1234u);
        SLOT(TWO, resource, RESOURCE_SET_PRIORITY)(resource, VALUES[i]);
        both("priority.d3d11", resource, dxgi, 0);
    }
    SLOT(COUNT, dxgi, RELEASE)(dxgi);
    SLOT(COUNT, resource, RELEASE)(resource);
}

static void number(const char *name, void *dxgi, DWORD set, DWORD get, DWORD value) {
    DWORD answer, got = 0xCCCCCCCC;
    SetLastError(1234u);
    answer = SLOT(TWO, dxgi, set)(dxgi, value);
    put(name);
    put_value("set", value);
    put_value("hr", answer);
    put_value("get", SLOT(GET, dxgi, get)(dxgi, &got));
    put_value("value", got);
    put_value("error", GetLastError());
    done();
}

void entry(void) {
    static const DWORD PRIORITIES[] = {0, 1, 7, 8, 0xFFFFFFFF, 0xFFFFFFF9, 0xFFFFFFF8, 0xFFFFFFF7, 9, 100, 3};
    static const DWORD LATENCIES[] = {1, 2, 3, 15, 16, 17, 0, 0xFFFFFFFF, 5, 0};
    void *dxgi = NULL;
    DWORD i, k, got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    for (k = 0; k < 4; k++) {
        for (i = 0; i < sizeof WAYS / sizeof WAYS[0]; i++) {
            const WAY *way = &WAYS[i];
            if (k == 0 ? way->bind & (BIND_SRV | BIND_UAV | BIND_RTV) && way->misc != 0 : way->bind & (BIND_VB | BIND_IB | BIND_CB | BIND_SO)) {
                continue;
            }
            usage(k, way, 28);
        }
    }
    {
        static const WAY depth = {USAGE_DEFAULT, BIND_DSV, 0, 0}, both_ways = {USAGE_DEFAULT, BIND_DSV | BIND_SRV, 0, 0};
        usage(2, &depth, 45);
        usage(2, &both_ways, 44);
    }
    for (k = 0; k < 4; k++) {
        priorities(k);
    }
    SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_DEVICE, &dxgi);
    got = 0xCCCCCCCC;
    put("thread.first");
    put_value("hr", SLOT(GET, dxgi, DXGI_DEVICE3_GET_GPU_THREAD_PRIORITY)(dxgi, &got));
    put_value("value", got);
    done();
    for (i = 0; i < sizeof PRIORITIES / sizeof PRIORITIES[0]; i++) {
        number("thread", dxgi, DXGI_DEVICE3_SET_GPU_THREAD_PRIORITY, DXGI_DEVICE3_GET_GPU_THREAD_PRIORITY, PRIORITIES[i]);
    }
    got = 0xCCCCCCCC;
    put("latency.first");
    put_value("hr", SLOT(GET, dxgi, DXGI_DEVICE3_GET_MAXIMUM_FRAME_LATENCY)(dxgi, &got));
    put_value("value", got);
    done();
    for (i = 0; i < sizeof LATENCIES / sizeof LATENCIES[0]; i++) {
        number("latency", dxgi, DXGI_DEVICE3_SET_MAXIMUM_FRAME_LATENCY, DXGI_DEVICE3_GET_MAXIMUM_FRAME_LATENCY, LATENCIES[i]);
    }
    SetLastError(1234u);
    put("null.latency");
    put_value("hr", SLOT(GET, dxgi, DXGI_DEVICE3_GET_MAXIMUM_FRAME_LATENCY)(dxgi, NULL));
    put_value("error", GetLastError());
    done();
    SetLastError(1234u);
    put("null.thread");
    put_value("hr", SLOT(GET, dxgi, DXGI_DEVICE3_GET_GPU_THREAD_PRIORITY)(dxgi, NULL));
    put_value("error", GetLastError());
    done();
    SetLastError(1234u);
    SLOT(COUNT, dxgi, DXGI_DEVICE3_TRIM)(dxgi);
    put("trim");
    put_value("error", GetLastError());
    done();

    ExitProcess(42);
}
