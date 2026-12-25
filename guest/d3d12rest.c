/*
 * Direct3D 12 の入口の、残りの使い方の測定: 設定の値を渡す実験の機能、装置がある間の実験の機能の切り替え、NULL の出力先への照会。
 *
 * 例外を起こすかもしれない呼び出しは guard.h の中で行い、例外の番号を書く。
 */
#include "d3d12.h"
#include "dxgi.h"
#include "guard.h"

IMPORT DWORD WINAPI CreateDXGIFactory1(const IID *iid, void **out);

static const GUID IID_NOBODY = {0x12345678, 1, 2, {3, 4, 5, 6, 7, 8, 9, 10}};
static const GUID IID_DEVICE = {0x189819F1, 0x1DB6, 0x4B57, {0xBE, 0x54, 0x18, 0x21, 0x33, 0x9B, 0x85, 0xF7}};
/* 実験の機能: TiledResourceTier4 (WARP で入れられる), ShaderModels と、TiledResourceTier4 を二つ並べたもの */
static const GUID FEATURES[4] = {
    {0xC9C4725F, 0xA81A, 0x4F56, {0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB}},
    {0x76F5573E, 0xF13A, 0x40F5, {0xB2, 0x97, 0x81, 0xCE, 0x9E, 0x18, 0x93, 0x3F}},
    {0xC9C4725F, 0xA81A, 0x4F56, {0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB}},
    {0xC9C4725F, 0xA81A, 0x4F56, {0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB}},
};
/* 入口が返すオブジェクトのクラスと IID: Debug, Tools, DRED の設定, SDKConfiguration, DeviceFactory */
static const GUID CLASSES[5][2] = {
    {{0xF2352AEB, 0xDD84, 0x49FE, {0xB9, 0x7B, 0xA9, 0xDC, 0xFD, 0xCC, 0x1B, 0x4F}}, {0x344488B7, 0x6846, 0x474B, {0xB9, 0x89, 0xF0, 0x27, 0x44, 0x82, 0x45, 0xE0}}},
    {{0xE38216B1, 0x3C8C, 0x4833, {0xAA, 0x09, 0x0A, 0x06, 0xB6, 0x5D, 0x96, 0xC8}}, {0x7071E1F0, 0xE84B, 0x4B33, {0x97, 0x4F, 0x12, 0xFA, 0x49, 0xDE, 0x65, 0xC5}}},
    {{0x4A75BBC4, 0x9FF4, 0x4AD8, {0x9F, 0x18, 0xAB, 0xAE, 0x84, 0xDC, 0x5F, 0xF2}}, {0x82BC481C, 0x6B9B, 0x4030, {0xAE, 0xDB, 0x7E, 0xE3, 0xD1, 0xDF, 0x1E, 0x63}}},
    {{0x7CDA6ACA, 0xA03E, 0x49C8, {0x94, 0x58, 0x03, 0x34, 0xD2, 0x0E, 0x07, 0xCE}}, {0xE9EB5314, 0x33AA, 0x42B2, {0xA7, 0x18, 0xD7, 0x7F, 0x58, 0xB1, 0xF1, 0xC7}}},
    {{0x114863BF, 0xC386, 0x4AEE, {0xB3, 0x9D, 0x8F, 0x0B, 0xBB, 0x06, 0x29, 0x55}}, {0x61F307D3, 0xD34E, 0x4E7C, {0x83, 0x74, 0x3B, 0xA4, 0xDE, 0x23, 0xCC, 0xCB}}},
};

/* 根の署名の読み手の IID: 古い形、版を選べる形 */
static const GUID READERS[2] = {
    {0x34AB647B, 0x3CC8, 0x46AC, {0x84, 0x1B, 0xC0, 0x96, 0x56, 0x45, 0xC0, 0x46}},
    {0x7F91CE67, 0x090C, 0x4BB7, {0xB7, 0x8E, 0xED, 0x8F, 0xF2, 0xE3, 0x1D, 0xA0}},
};

/* guard.h の中で行う呼び出し。 */
static DWORD many, feature;
static void *configs, *object;
static DWORD *sizes;
static const GUID *wanted;
static HRESULT told;

static void enables(void) {
    told = D3D12EnableExperimentalFeatures(many, &FEATURES[feature], configs, sizes);
}

static void asks(void) {
    told = SLOT(CALL2, object, 0)(object, (DWORD)wanted, 0);
}

static void guarded(const char *name, DWORD index, void (*body)(void)) {
    DWORD fault;
    told = (HRESULT)0xCCCCCCCCu;
    SetLastError(1234);
    fault = escapes(body);
    put(name);
    put(".");
    put_hex(index);
    if (fault) {
        field(" raised=", raised);
    } else {
        field("=", (DWORD)told);
        field(" last=", GetLastError());
    }
    put("\r\n");
}

/* 設定の値と大きさの、NULL・0・4 の組。 */
static void configured(const char *name) {
    static DWORD value[4] = {1, 0, 0, 0};
    static DWORD lengths[3][2] = {{0, 0}, {4, 0}, {4, 4}};
    DWORD i, first;
    for (many = 1; many < 3; many++) {
        for (first = 0; first < 2; first++) {
            if (many + first > 2) {
                continue;
            }
            for (i = 0; i < 11; i++) {
                feature = first;
                configs = i % 2 == 0 ? NULL : value;
                sizes = i / 2 == 0 ? NULL : lengths[(i / 2 - 1) % 3];
                /* 8 は読めない設定、9 は読めない大きさ、10 は両方。 */
                configs = i == 8 || i == 10 ? (void *)4 : configs;
                sizes = i >= 9 ? (DWORD *)4 : sizes;
                guarded(name, (many << 8) | (first << 4) | i, enables);
            }
        }
    }
    many = 0;
    configs = value;
    sizes = lengths[1];
    guarded(name, 0, enables);
}

/* プロセスで一度目と二度目の D3D12CreateDevice にアダプターでないオブジェクトを渡す。 */
static void refused(void) {
    void *debug = NULL, *made;
    DWORD i;
    line("debug", (DWORD)D3D12GetInterface(&CLASSES[0][0], &CLASSES[0][1], &debug));
    for (i = 0; i < 2; i++) {
        HRESULT hr;
        DWORD last;
        made = UNSET;
        SetLastError(1234);
        hr = D3D12CreateDevice(debug, 0xB000, &IID_DEVICE, &made);
        last = GetLastError();
        put("refused.");
        put_hex(i);
        field("=", (DWORD)hr);
        field(" out=", shown(made));
        field(" last=", last);
        put("\r\n");
    }
    release(debug);
}

static void null_outs(void) {
    ROOT root = {0, NULL, 0, NULL, 0};
    void *blob = NULL, *readers[2] = {NULL, NULL};
    DWORD i;
    for (i = 0; i < 5; i++) {
        object = NULL;
        line("made", (DWORD)D3D12GetInterface(&CLASSES[i][0], &CLASSES[i][1], &object));
        wanted = &CLASSES[i][1];
        guarded("null.own", i, asks);
        wanted = (const GUID *)&IID_UNKNOWN;
        guarded("null.unknown", i, asks);
        wanted = &IID_NOBODY;
        guarded("null.nobody", i, asks);
        line("refs", release(object));
    }
    line("blob", (DWORD)D3D12SerializeRootSignature(&root, 1, &blob, NULL));
    line("reader", (DWORD)D3D12CreateRootSignatureDeserializer(blob_bytes(blob), blob_size(blob), &READERS[0], &readers[0]));
    line("reader", (DWORD)D3D12CreateVersionedRootSignatureDeserializer(blob_bytes(blob), blob_size(blob), &READERS[1], &readers[1]));
    for (i = 0; i < 2; i++) {
        object = readers[i];
        wanted = &READERS[i];
        guarded("null.reader.own", i, asks);
        wanted = (const GUID *)&IID_UNKNOWN;
        guarded("null.reader.unknown", i, asks);
        line("refs", release(object));
    }
    release(blob);
}

static void *device(const char *name) {
    void *made = UNSET;
    HRESULT hr;
    DWORD last;
    SetLastError(1234);
    hr = D3D12CreateDevice(NULL, 0xB000, &IID_DEVICE, &made);
    last = GetLastError();
    put(name);
    field("=", (DWORD)hr);
    field(" out=", shown(made));
    field(" last=", last);
    put("\r\n");
    return shown(made) == 1 ? made : NULL;
}

static void removed(const char *name, void *held) {
    put(name);
    field(".removed=", (DWORD)SLOT(CALL0, held, 37)(held));
    field(" nodes=", (DWORD)SLOT(CALL0, held, 7)(held));
    field(" increment=", (DWORD)SLOT(CALL1, held, 15)(held, 0));
    put("\r\n");
}

/* 装置がある間の切り替え。 */
static void switched(void) {
    static const DWORD steps[] = {0x000, 0x110, 0x100, 0x100, 0x200, 0x000};
    void *held = device("held"), *again;
    DWORD i;
    configs = NULL;
    sizes = NULL;
    for (i = 0; i < 6 && held != NULL; i++) {
        many = steps[i] >> 8;
        feature = (steps[i] >> 4) & 1;
        guarded("switch", i, enables);
        removed("switch", held);
        again = device("switch.again");
        line("switch.same", again == held);
        if (again != NULL) {
            removed("switch.again", again);
            line("switch.left", release(again));
        }
    }
    if (held != NULL) {
        line("held.left", release(held));
    }
    held = device("later");
    if (held != NULL) {
        removed("later", held);
        line("later.left", release(held));
    }
    many = 1;
    feature = 0;
    guarded("later", 0, enables);
}

static void *given(const char *name, DWORD index, void *adapter, DWORD level, const GUID *iid, BOOL wants) {
    void *made = UNSET;
    HRESULT hr;
    DWORD last;
    SetLastError(1234);
    hr = D3D12CreateDevice(adapter, level, iid, wants ? &made : NULL);
    last = GetLastError();
    put(name);
    put(".");
    put_hex(index);
    field("=", (DWORD)hr);
    field(" out=", shown(made));
    field(" last=", last);
    put("\r\n");
    return shown(made) == 1 ? made : NULL;
}

/* 機能を入れた後に作った装置がある間に、同じ機能・入れられない機能・同じ機能を二つ、の順で頼む。 */
static void repeated(void) {
    static const DWORD steps[] = {0x100, 0x110, 0x100, 0x220, 0x100};
    void *held = device("repeat");
    DWORD i;
    for (i = 0; i < 5 && held != NULL; i++) {
        many = steps[i] >> 8;
        feature = (steps[i] >> 4) & 3;
        guarded("repeat", i, enables);
        removed("repeat", held);
    }
    if (held != NULL) {
        line("repeat.left", release(held));
    }
}

/* 二つのアダプターの装置がある間に切り替えた後の作成。 */
static void across(void) {
    void *factory = NULL, *adapters[2] = {NULL, NULL}, *held[2], *again;
    DWORD i;
    line("factory", CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory));
    for (i = 0; i < 2; i++) {
        line("adapter", SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS1)(factory, i, &adapters[i]));
        held[i] = given("held", i, adapters[i], 0xB000, &IID_DEVICE, 1);
    }
    many = 0;
    guarded("across", 0, enables);
    for (i = 0; i < 2; i++) {
        removed("across", held[i]);
        given("reset", i, adapters[i], 0xB000, &IID_DEVICE, 1);
        given("reset.check", i, adapters[i], 0xB000, &IID_DEVICE, 0);
        given("reset.nobody", i, adapters[i], 0xB000, &IID_NOBODY, 1);
        given("reset.high", i, adapters[i], 0xC200, &IID_DEVICE, 1);
        given("reset.high.check", i, adapters[i], 0xC200, &IID_DEVICE, 0);
        given("reset.bad", i, adapters[i], 0xA000, &IID_DEVICE, 1);
    }
    /* 外れた装置への照会 */
    line("reset.query", (DWORD)SLOT(CALL2, held[0], 0)(held[0], (DWORD)&IID_UNKNOWN, (DWORD)&again));
    line("reset.query.left", release(again));
    line("across.left", release(held[0]));
    /* 片方の外れた装置だけが生きている */
    held[0] = given("fresh", 0, adapters[0], 0xB000, &IID_DEVICE, 1);
    if (held[0] != NULL) {
        removed("fresh", held[0]);
    }
    removed("stale", held[1]);
    SetLastError(1234);
    line("stale.left", release(held[1]));
    line("stale.last", GetLastError());
    again = given("fresh", 1, adapters[1], 0xB000, &IID_DEVICE, 1);
    if (again != NULL) {
        removed("fresh", again);
        line("fresh.left", release(again));
    }
    if (held[0] != NULL) {
        line("fresh.left", release(held[0]));
    }
    line("adapter.left", release(adapters[0]));
    line("adapter.left", release(adapters[1]));
    line("factory.left", release(factory));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d12rest: start\r\n");
    refused();
    null_outs();
    configured("config");
    switched();
    repeated();
    across();
    put("d3d12rest: end\r\n");
    ExitProcess(42);
}
