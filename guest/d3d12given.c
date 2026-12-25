/*
 * アダプターを渡す D3D12CreateDevice の測定。
 *
 * - 列挙した二つのアダプターと、水準・NULL の出力先・知らない IID の組。最後のエラー。
 * - 装置が同じものか、装置の LUID がどのアダプターのものか、アダプターの参照の数。
 * - ゲストの書いたアダプター: d3d12.dll がどの方法をどの順で呼ぶか、照会や説明の失敗と、機械に無い LUID の答え。
 * - アダプターでないオブジェクト (工場・出力・検査の層)。
 *
 * 番地と LUID は実行ごとに違うので、同じかだけを書く。
 */
#include "d3d12.h"
#include "dxgi.h"

IMPORT DWORD WINAPI CreateDXGIFactory1(const IID *iid, void **out);

typedef struct {
    unsigned short description[128];
    DWORD vendor, device, subsystem, revision;
    DWORD video, system, shared;
    DWORD luid[2];
    DWORD flags;
} ADAPTER;

static const GUID IID_DEVICE = {0x189819F1, 0x1DB6, 0x4B57, {0xBE, 0x54, 0x18, 0x21, 0x33, 0x9B, 0x85, 0xF7}};
static const GUID IID_NOBODY = {0x12345678, 1, 2, {3, 4, 5, 6, 7, 8, 9, 10}};
static const GUID IID_DEBUG = {0x344488B7, 0x6846, 0x474B, {0xB9, 0x89, 0xF0, 0x27, 0x44, 0x82, 0x45, 0xE0}};

static void *factory;
static void *adapters[2];
static DWORD luids[2][2];

/* ゲストの書いたアダプター。 */
enum { HONEST, REFUSES, SILENT, ELSEWHERE, DELEGATES, ALTERNATES, MODES };
typedef struct FAKE {
    void *const *table;
    /* 照会に答えるもの (DELEGATES と ALTERNATES だけ自分と別)。 */
    struct FAKE *answering;
    void *real;
    DWORD refs;
    DWORD mode;
    DWORD turn;
} FAKE;

static void called(const FAKE *self, const char *name) {
    put(self->answering == self ? "  call " : "  call front ");
    put(name);
}

static void field_iid(const GUID *iid) {
    const DWORD *words = (const DWORD *)iid;
    DWORD i;
    for (i = 0; i < 4; i++) {
        field(i == 0 ? " iid=" : " ", words[i]);
    }
}

static HRESULT WINAPI fake_query(FAKE *self, const GUID *iid, void **found) {
    DWORD known = iid->data1 == IID_UNKNOWN.data1 || iid->data1 == IID_DXGI_ADAPTER.data1 || iid->data1 == IID_DXGI_ADAPTER1.data1 || iid->data1 == IID_DXGI_ADAPTER2.data1;
    called(self, "QueryInterface");
    field_iid(iid);
    put("\r\n");
    if (!known || self->mode == REFUSES) {
        *found = NULL;
        return (HRESULT)0x80004002u;
    }
    /* ALTERNATES は、自分と別のものを代わる代わる答える。 */
    self->turn = self->mode == ALTERNATES && self->turn == 0;
    self = self->turn ? self : self->answering;
    self->refs++;
    *found = self;
    return 0;
}

static DWORD WINAPI fake_add_ref(FAKE *self) {
    called(self, "AddRef\r\n");
    return ++self->refs;
}

static DWORD WINAPI fake_release(FAKE *self) {
    called(self, "Release\r\n");
    return --self->refs;
}

static HRESULT WINAPI fake_set_data(FAKE *self, const GUID *name, DWORD size, const void *data) {
    called(self, "SetPrivateData\r\n");
    return (HRESULT)SLOT(CALL3, self->real, ADAPTER2_SET_PRIVATE_DATA)(self->real, (DWORD)name, size, (DWORD)data);
}

static HRESULT WINAPI fake_set_interface(FAKE *self, const GUID *name, void *data) {
    called(self, "SetPrivateDataInterface\r\n");
    return SLOT(CALL2, self->real, ADAPTER2_SET_PRIVATE_DATA_INTERFACE)(self->real, (DWORD)name, (DWORD)data);
}

static HRESULT WINAPI fake_get_data(FAKE *self, const GUID *name, DWORD *size, void *data) {
    called(self, "GetPrivateData");
    field_iid(name);
    put("\r\n");
    return (HRESULT)SLOT(CALL3, self->real, ADAPTER2_GET_PRIVATE_DATA)(self->real, (DWORD)name, (DWORD)size, (DWORD)data);
}

static HRESULT WINAPI fake_parent(FAKE *self, const GUID *iid, void **found) {
    called(self, "GetParent");
    field_iid(iid);
    put("\r\n");
    return SLOT(CALL2, self->real, ADAPTER2_GET_PARENT)(self->real, (DWORD)iid, (DWORD)found);
}

static HRESULT WINAPI fake_outputs(FAKE *self, DWORD index, void **found) {
    called(self, "EnumOutputs\r\n");
    return SLOT(CALL2, self->real, ADAPTER2_ENUM_OUTPUTS)(self->real, index, (DWORD)found);
}

static HRESULT described(FAKE *self, DWORD slot, ADAPTER *desc) {
    HRESULT hr;
    if (self->mode == SILENT) {
        return (HRESULT)0x80004005u;
    }
    hr = SLOT(CALL1, self->real, slot)(self->real, (DWORD)desc);
    if (self->mode == ELSEWHERE) {
        desc->luid[0] = 0x7654321u;
        desc->luid[1] = 0x1234567u;
    }
    return hr;
}

static HRESULT WINAPI fake_desc(FAKE *self, ADAPTER *desc) {
    called(self, "GetDesc\r\n");
    return described(self, ADAPTER2_GET_DESC, desc);
}

static HRESULT WINAPI fake_support(FAKE *self, const GUID *iid, void *version) {
    called(self, "CheckInterfaceSupport");
    field_iid(iid);
    put("\r\n");
    return SLOT(CALL2, self->real, ADAPTER2_CHECK_INTERFACE_SUPPORT)(self->real, (DWORD)iid, (DWORD)version);
}

static HRESULT WINAPI fake_desc1(FAKE *self, ADAPTER *desc) {
    called(self, "GetDesc1\r\n");
    return described(self, ADAPTER2_GET_DESC1, desc);
}

static HRESULT WINAPI fake_desc2(FAKE *self, void *desc) {
    called(self, "GetDesc2\r\n");
    return SLOT(CALL1, self->real, ADAPTER2_GET_DESC2)(self->real, (DWORD)desc);
}

static void *const FAKE_TABLE[] = {
    (void *)fake_query, (void *)fake_add_ref, (void *)fake_release, (void *)fake_set_data, (void *)fake_set_interface, (void *)fake_get_data,
    (void *)fake_parent, (void *)fake_outputs, (void *)fake_desc, (void *)fake_support, (void *)fake_desc1, (void *)fake_desc2,
};

/* 装置の LUID: 0 と 1 はそのアダプターのもの、2 は他。 */
static DWORD owner(void *device) {
    DWORD luid[2] = {0, 0}, i;
    SLOT(CALL1, device, 43)(device, (DWORD)luid);
    for (i = 0; i < 2; i++) {
        if (luid[0] == luids[i][0] && luid[1] == luids[i][1]) {
            return i;
        }
    }
    return 2;
}

static void *made(const char *name, DWORD index, void *adapter, DWORD level, const GUID *iid, BOOL wants) {
    void *device = UNSET;
    HRESULT hr;
    DWORD last;
    SetLastError(1234);
    hr = D3D12CreateDevice(adapter, level, iid, wants ? &device : NULL);
    last = GetLastError();
    put(name);
    put(".");
    put_hex(index);
    field("=", (DWORD)hr);
    field(" out=", shown(device));
    field(" last=", last);
    if (shown(device) == 1) {
        field(" owner=", owner(device));
        field(" refs=", count(device));
    }
    put("\r\n");
    return shown(device) == 1 ? device : NULL;
}

static void gone(const char *name, void *device) {
    DWORD left;
    if (device == NULL) {
        return;
    }
    SetLastError(1234);
    left = release(device);
    put(name);
    field(".left=", left);
    field(" last=", GetLastError());
    put("\r\n");
}

static void one(DWORD index) {
    static const DWORD levels[] = {0xB000, 0xB100, 0xC000, 0xC100, 0xC200, 0xA000, 0x1000, 0x100, 0, 0xFFFFFFFFu};
    void *adapter = adapters[index], *device, *again, *plain;
    DWORD i;
    line("adapter", index);
    /* 装置の無いとき */
    made("cold.bad", 0, adapter, 0xA000, &IID_DEVICE, 1);
    made("cold.bad.check", 0, adapter, 0xA000, &IID_DEVICE, 0);
    made("cold.high", 0, adapter, 0xC200, &IID_DEVICE, 1);
    made("cold.check", 0, adapter, 0xB000, &IID_DEVICE, 0);
    made("cold.nobody", 0, adapter, 0xB000, &IID_NOBODY, 1);
    made("cold.bad", 1, adapter, 0xA000, &IID_DEVICE, 1);
    line("refs.before", count(adapter));
    device = made("device", 0, adapter, 0xB000, &IID_DEVICE, 1);
    line("refs.held", count(adapter));
    again = made("device", 1, adapter, 0xB000, &IID_DEVICE, 1);
    line("same", again == device);
    plain = made("plain", 0, NULL, 0xB000, &IID_DEVICE, 1);
    line("plain.same", plain == device);
    for (i = 0; i < 10; i++) {
        void *other = made("level", i, adapter, levels[i], &IID_DEVICE, 1);
        if (other != NULL) {
            release(other);
        }
        made("level.check", i, adapter, levels[i], &IID_DEVICE, 0);
    }
    made("nobody", 0, adapter, 0xB000, &IID_NOBODY, 1);
    made("nobody.check", 0, adapter, 0xB000, &IID_NOBODY, 0);
    gone("again", again);
    gone("plain", plain);
    gone("device", device);
    line("refs.after", count(adapter));
}

/* 二つのアダプターの装置を同時に。 */
static void both(void) {
    void *first, *second, *plain, *twin;
    first = made("both", 0, adapters[0], 0xB000, &IID_DEVICE, 1);
    second = made("both", 1, adapters[1], 0xB000, &IID_DEVICE, 1);
    plain = made("both.plain", 0, NULL, 0xB000, &IID_DEVICE, 1);
    line("both.same", first == second);
    line("both.plain.first", plain == first);
    line("both.plain.second", plain == second);
    twin = made("both", 2, adapters[0], 0xB000, &IID_DEVICE, 1);
    line("both.twin.first", twin == first);
    made("both.bad", 0, adapters[1], 0xA000, &IID_DEVICE, 1);
    made("both.high", 0, adapters[0], 0xC200, &IID_DEVICE, 1);
    gone("both.twin", twin);
    gone("both.plain", plain);
    gone("both.first", first);
    twin = made("both", 3, adapters[1], 0xB000, &IID_DEVICE, 1);
    line("both.twin.second", twin == second);
    gone("both.twin", twin);
    gone("both.second", second);
    /* NULL のアダプターの装置が先 */
    plain = made("after.plain", 0, NULL, 0xB000, &IID_DEVICE, 1);
    first = made("after", 0, adapters[0], 0xB000, &IID_DEVICE, 1);
    second = made("after", 1, adapters[1], 0xB000, &IID_DEVICE, 1);
    line("after.first", plain == first);
    line("after.second", plain == second);
    gone("after.second", second);
    /* 他のアダプターの装置だけが生きている間に、作ってすぐ消えるもの */
    made("after.nobody", 0, adapters[1], 0xB000, &IID_NOBODY, 1);
    made("after.high", 0, adapters[1], 0xC200, &IID_DEVICE, 1);
    second = made("after", 2, adapters[1], 0xB000, &IID_DEVICE, 1);
    gone("after.first", first);
    gone("after.second", second);
    gone("after.plain", plain);
}

static void written(void) {
    static const char *const names[] = {"honest", "refuses", "silent", "elsewhere", "delegates", "alternates"};
    DWORD index, mode;
    for (index = 0; index < 2; index++) {
        for (mode = 0; mode < MODES; mode++) {
            FAKE fake = {FAKE_TABLE, NULL, NULL, 1, 0, 0}, behind = {FAKE_TABLE, NULL, NULL, 1, 0, 0};
            void *device;
            fake.real = behind.real = adapters[index];
            fake.mode = behind.mode = mode;
            behind.answering = &behind;
            fake.answering = mode >= DELEGATES ? &behind : &fake;
            put("fake.");
            put(names[mode]);
            field(" index=", index);
            put("\r\n");
            device = made("fake", 0, &fake, 0xB000, &IID_DEVICE, 1);
            line("fake.refs", fake.refs);
            made("fake.check", 0, &fake, 0xB000, &IID_DEVICE, 0);
            made("fake.bad", 0, &fake, 0xA000, &IID_DEVICE, 1);
            made("fake.high", 0, &fake, 0xC200, &IID_DEVICE, 1);
            made("fake.nobody", 0, &fake, 0xB000, &IID_NOBODY, 1);
            gone("fake", device);
            line("fake.refs", fake.refs);
            line("behind.refs", behind.refs);
        }
    }
}

static void wrong(void) {
    void *output = NULL, *debug = NULL, *device;
    device = made("factory", 0, factory, 0xB000, &IID_DEVICE, 1);
    gone("factory", device);
    made("factory.bad", 0, factory, 0xA000, &IID_DEVICE, 1);
    made("factory.check", 0, factory, 0xB000, &IID_DEVICE, 0);
    line("factory.refs", count(factory));
    line("output", SLOT(ENUM, adapters[0], ADAPTER2_ENUM_OUTPUTS)(adapters[0], 0, &output));
    device = made("output", 0, output, 0xB000, &IID_DEVICE, 1);
    gone("output", device);
    line("output.refs", count(output));
    release(output);
    line("debug", (DWORD)D3D12GetDebugInterface(&IID_DEBUG, &debug));
    device = made("debug", 0, debug, 0xB000, &IID_DEVICE, 1);
    gone("debug", device);
    line("debug.refs", count(debug));
    release(debug);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d12given: start\r\n");
    line("factory", CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory));
    for (i = 0; i < 2; i++) {
        ADAPTER desc;
        line("adapter", SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS1)(factory, i, &adapters[i]));
        line("adapter.desc", SLOT(GET, adapters[i], ADAPTER2_GET_DESC)(adapters[i], &desc));
        luids[i][0] = desc.luid[0];
        luids[i][1] = desc.luid[1];
    }
    one(0);
    one(1);
    both();
    written();
    wrong();
    for (i = 0; i < 2; i++) {
        line("adapter.left", release(adapters[i]));
    }
    line("factory.left", release(factory));
    put("d3d12given: end\r\n");
    ExitProcess(42);
}
