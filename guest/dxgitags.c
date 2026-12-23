/*
 * DXGI の物に付ける、物の番地のデータ (IDXGIObject::SetPrivateDataInterface)。
 *
 * 渡した物の AddRef と Release をいつ呼ぶかと、Direct3D 11 の顔から見えるかを、工場・アダプタ・出力・鎖・装置・資源・面で測る。
 */
#include "user.h"
#include "d3d11.h"
#include "tagged.h"

typedef struct {
    DWORD width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags;
} CHAIN;

typedef DWORD(WINAPI *CREATE_CHAIN)(void *factory, void *device, HWND hwnd, const CHAIN *desc, const void *full, void *output, void **out);
typedef DWORD(WINAPI *GET_BY)(void *object, const IID *iid, void **out);

static const IID IID_FACE_DEVICE = {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}};
static const IID IID_FACE_RESOURCE = {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}};
static const IID IID_FACE_SURFACE = {0xcafcb56c, 0x6ac3, 0x4889, {0xbf, 0x47, 0x9e, 0x23, 0xbb, 0xd2, 0x60, 0xec}};

/* 付けたデータを取る。取った番地が物なら手放す。 */
static void get(const char *name, void *object, DWORD slot) {
    DWORD size = 4, answer;
    void *data = (void *)0x11;
    put(name);
    answer = SLOT(PRIVATE_GET, object, slot)(object, &NAME, &size, &data);
    put_value("hr", answer);
    put_value("size", size);
    put(data == &first ? " a" : data == &second ? " b" : data == (void *)0x11 ? " ." : " ?");
    if (data == &first || data == &second) {
        SLOT(COUNT, data, RELEASE)(data);
    }
    done();
}

static void keep(const char *name, void *object, void *kept) {
    put(name);
    put_value("hr", SLOT(PRIVATE_KEEP, object, FACTORY2_SET_PRIVATE_DATA_INTERFACE)(object, &NAME, kept));
    done();
}

/* 付けて、取って、置き換えて、外して、もう一度付けて手放す。 */
static void kept(const char *name, void *object) {
    put(name);
    done();
    if (object == NULL) {
        return;
    }
    keep(" null", object, NULL);
    get(" null", object, FACTORY2_GET_PRIVATE_DATA);
    keep(" first", object, &first);
    get(" first", object, FACTORY2_GET_PRIVATE_DATA);
    keep(" second", object, &second);
    put(" bytes");
    put_value("hr", SLOT(PRIVATE_SET, object, FACTORY2_SET_PRIVATE_DATA)(object, &NAME, 4, "wxyz"));
    done();
    keep(" again", object, &first);
    put(" remove");
    put_value("hr", SLOT(PRIVATE_SET, object, FACTORY2_SET_PRIVATE_DATA)(object, &NAME, 0, NULL));
    done();
    keep(" last", object, &second);
}

static void drop(const char *name, void *object) {
    put(name);
    put_value("release", object == NULL ? 0 : SLOT(COUNT, object, RELEASE)(object));
    done();
}

/* Direct3D 11 の物 `object` の DXGI の顔に付けて、元の顔から取る。 */
static void shared(const char *name, void *object, const IID *iid, DWORD slot) {
    void *face = NULL;
    SLOT(QUERY, object, QUERY_INTERFACE)(object, iid, &face);
    kept(name, face);
    get(" other", object, slot);
    drop(" face", face);
}

void entry(void) {
    static const DWORD PLANE[11] = {4, 4, 1, 1, 28, 1, 0, 0, BIND_SRV, 0, 0};
    static const CHAIN GOOD = {190, 70, 28, 0, 1, 0, 0x30, 1, 0, 0, 0, 0};
    static WNDCLASSA wc;
    void *dxgi = NULL, *factory = NULL, *adapter = NULL, *output = NULL, *plane = NULL, *view = NULL, *chain = NULL;
    HWND hwnd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_FACE_DEVICE, &dxgi);
    SLOT(GET, dxgi, DXGI_DEVICE3_GET_ADAPTER)(dxgi, &adapter);
    SLOT(GET_BY, adapter, FACTORY2_GET_PARENT)(adapter, &IID_DXGI_FACTORY2, &factory);
    drop("dxgi", dxgi);
    kept("factory", factory);
    kept("adapter", adapter);
    drop("adapter", adapter);
    SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS)(factory, 0, &adapter);
    SLOT(ENUM, adapter, ADAPTER2_ENUM_OUTPUTS)(adapter, 0, &output);
    kept("output", output);
    drop("output", output);
    drop("adapter", adapter);
    shared("device", device, &IID_FACE_DEVICE, DEVICE3_GET_PRIVATE_DATA);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, PLANE, NULL, &plane);
    shared("resource", plane, &IID_FACE_RESOURCE, CHILD_GET_PRIVATE);
    shared("surface", plane, &IID_FACE_SURFACE, CHILD_GET_PRIVATE);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, plane, NULL, &view);
    shared("view", view, &IID_FACE_SURFACE, CHILD_GET_PRIVATE);
    drop("view", view);
    drop("plane", plane);
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "tags";
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, "tags", "tags", WS_POPUP, 0, 0, 190, 70, NULL, NULL, wc.instance, NULL);
    line("chain", SLOT(CREATE_CHAIN, factory, FACTORY2_CREATE_SWAP_CHAIN_FOR_HWND)(factory, device, hwnd, &GOOD, NULL, NULL, &chain));
    kept("chain", chain);
    drop("chain", chain);
    drop("context", context);
    drop("device", device);
    drop("factory", factory);
    put("end");
    put_value("first", first.references);
    put_value("second", second.references);
    done();
    ExitProcess(42);
}
