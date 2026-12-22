/*
 * Direct3D 12 の入口 (d3d12.dll の export と序数)、装置の作成の測定。
 *
 * 装置の答えは、GPU の無い Windows の WARP のもの。番地は書かず、同じかだけを書く。
 */
#include "d3d12.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

static const GUID IUNKNOWN = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID NOBODY = {0x12345678, 1, 2, {3, 4, 5, 6, 7, 8, 9, 10}};
static const GUID OBJECT = {0xC4FEC28F, 0x7966, 0x4E95, {0x9F, 0x94, 0xF4, 0x31, 0xCB, 0x56, 0xC3, 0xB8}};
static const GUID DEVICE[] = {
    {0x189819F1, 0x1DB6, 0x4B57, {0xBE, 0x54, 0x18, 0x21, 0x33, 0x9B, 0x85, 0xF7}},
    {0x77ACCE80, 0x638E, 0x4E65, {0x88, 0x95, 0xC1, 0xF2, 0x33, 0x86, 0x86, 0x3E}},
    {0x30BAA41E, 0xB15B, 0x475C, {0xA0, 0xBB, 0x1A, 0xF5, 0xC5, 0xB6, 0x43, 0x28}},
    {0x81DADC15, 0x2BAD, 0x4392, {0x93, 0xC5, 0x10, 0x13, 0x45, 0xC4, 0xAA, 0x98}},
    {0xE865DF17, 0xA9EE, 0x46F9, {0xA4, 0x63, 0x30, 0x98, 0x31, 0x5A, 0xA2, 0xE5}},
    {0x8B4F173B, 0x2FEA, 0x4B80, {0x8F, 0x58, 0x43, 0x07, 0x19, 0x1A, 0xB9, 0x5D}},
    {0xC70B221B, 0x40E4, 0x4A17, {0x89, 0xAF, 0x02, 0x5A, 0x07, 0x27, 0xA6, 0xDC}},
    {0x5C014B53, 0x68A1, 0x4B9B, {0x8B, 0xD1, 0xDD, 0x60, 0x46, 0xB9, 0x35, 0x8B}},
    {0x9218E6BB, 0xF944, 0x4F7E, {0xA7, 0x5C, 0xB1, 0xB2, 0xC7, 0xB7, 0x01, 0xF3}},
    {0x4C80E962, 0xF032, 0x4F60, {0xBC, 0x9E, 0xEB, 0xC2, 0xCF, 0xA1, 0xD8, 0x3C}},
    {0x517F8718, 0xAA66, 0x49F9, {0xB0, 0x2B, 0xA7, 0xAB, 0x89, 0xC0, 0x60, 0x31}},
};
static const GUID DEBUG = {0x344488B7, 0x6846, 0x474B, {0xB9, 0x89, 0xF0, 0x27, 0x44, 0x82, 0x45, 0xE0}};
static const GUID EXPERIMENTAL = {0x76F5573E, 0xF13A, 0x40F5, {0xB2, 0x97, 0x81, 0xCE, 0x9E, 0x18, 0x93, 0x3F}};
/* D3D12GetInterface のクラス: Debug, Tools, DeviceRemovedExtendedData, SDKConfiguration, DeviceFactory */
static const GUID CLASSES[] = {
    {0xF2352AEB, 0xDD84, 0x49FE, {0xB9, 0x7B, 0xA9, 0xDC, 0xFD, 0xCC, 0x1B, 0x4F}},
    {0xE38216B1, 0x3C8C, 0x4833, {0xAA, 0x09, 0x0A, 0x06, 0xB6, 0x5D, 0x96, 0xC8}},
    {0x4A75BBC4, 0x9FF4, 0x4AD8, {0x9F, 0x18, 0xAB, 0xAE, 0x84, 0xDC, 0x5F, 0xF2}},
    {0x7CDA6ACA, 0xA03E, 0x49C8, {0x94, 0x58, 0x03, 0x34, 0xD2, 0x0E, 0x07, 0xCE}},
    {0x114863BF, 0xC386, 0x4AEE, {0xB3, 0x9D, 0x8F, 0x0B, 0xBB, 0x06, 0x29, 0x55}},
};

static void exports(void) {
    static const char *const names[] = {
        "D3D12CreateDevice", "D3D12GetDebugInterface", "D3D12CreateRootSignatureDeserializer", "D3D12CreateVersionedRootSignatureDeserializer",
        "D3D12EnableExperimentalFeatures", "D3D12GetInterface", "D3D12SerializeRootSignature", "D3D12SerializeVersionedRootSignature",
    };
    HANDLE module = LoadLibraryA("d3d12.dll");
    DWORD i, k;
    for (i = 0; i < 8; i++) {
        void *named = GetProcAddress(module, names[i]);
        put(names[i]);
        field("=", seen(named));
        for (k = 95; k < 130; k++) {
            if (named != NULL && GetProcAddress(module, (LPCSTR)k) == named) {
                field(" ordinal=", k);
            }
        }
        put("\r\n");
    }
}

static void *device(const char *name, DWORD index, void *adapter, DWORD level, const GUID *iid) {
    void *made = UNSET;
    HRESULT hr;
    SetLastError(1234);
    hr = D3D12CreateDevice(adapter, level, iid, &made);
    put(name);
    put(".");
    put_hex(index);
    field("=", (DWORD)hr);
    field(" out=", seen(made));
    field(" last=", GetLastError());
    put("\r\n");
    return seen(made) == 1 ? made : NULL;
}

static void creations(void) {
    static const DWORD levels[] = {0xB000, 0xB100, 0xC000, 0xC100, 0xC200, 0xA100, 0xA000, 0x9300, 0x9100, 0x1000, 0x100, 0, 1, 0xB001, 0xC300, 0xFFFFFFFFu};
    void *first, *second, *unknown = UNSET;
    DWORD i;
    HRESULT hr;
    first = device("device", 0, NULL, 0xB000, &DEVICE[0]);
    second = device("device", 1, NULL, 0xB000, &DEVICE[0]);
    line("device.same", first == second);
    if (first != NULL) {
        line("device.refs", (DWORD)SLOT(CALL0, first, 1)(first));
        line("device.refs", release(first));
        line("device.removed", (DWORD)SLOT(CALL0, first, 37)(first));
        line("device.nodes", (DWORD)SLOT(CALL0, first, 7)(first));
        for (i = 0; i < 6; i++) {
            put("device.increment.");
            put_hex(i);
            field("=", (DWORD)SLOT(CALL1, first, 15)(first, i));
            put("\r\n");
        }
        hr = SLOT(CALL2, first, 0)(first, (DWORD)&IUNKNOWN, (DWORD)&unknown);
        line("device.unknown", (DWORD)hr);
        line("device.unknown.same", unknown == first);
        if (seen(unknown) == 1) {
            release(unknown);
        }
        for (i = 0; i < 13; i++) {
            void *found = UNSET;
            const GUID *iid = i < 11 ? &DEVICE[i] : (i == 11 ? &OBJECT : &NOBODY);
            hr = SLOT(CALL2, first, 0)(first, (DWORD)iid, (DWORD)&found);
            put("device.query.");
            put_hex(i);
            field("=", (DWORD)hr);
            field(" out=", seen(found));
            field(" same=", found == first);
            put("\r\n");
            if (seen(found) == 1) {
                release(found);
            }
        }
    }
    for (i = 0; i < 16; i++) {
        void *made = device("level", i, NULL, levels[i], &DEVICE[0]);
        if (made != NULL) {
            release(made);
        }
        SetLastError(1234);
        put("level.check.");
        put_hex(i);
        field("=", (DWORD)D3D12CreateDevice(NULL, levels[i], &DEVICE[0], NULL));
        field(" last=", GetLastError());
        put("\r\n");
    }
    device("iid.nobody", 0, NULL, 0xB000, &NOBODY);
    device("iid.unknown", 0, NULL, 0xB000, &IUNKNOWN);
    device("iid.object", 0, NULL, 0xB000, &OBJECT);
    line("iid.nobody.check", (DWORD)D3D12CreateDevice(NULL, 0xB000, &NOBODY, NULL));
    if (second != NULL) {
        line("device.release", release(second));
    }
}

static void others(void) {
    void *made = UNSET;
    DWORD i;
    HRESULT hr = D3D12GetDebugInterface(&DEBUG, &made);
    line("debug", (DWORD)hr);
    line("debug.out", seen(made));
    made = UNSET;
    line("debug.nobody", (DWORD)D3D12GetDebugInterface(&NOBODY, &made));
    line("debug.nobody.out", seen(made));
    line("debug.null", (DWORD)D3D12GetDebugInterface(&DEBUG, NULL));
    line("debug.null.nobody", (DWORD)D3D12GetDebugInterface(&NOBODY, NULL));
    for (i = 0; i < 6; i++) {
        made = UNSET;
        hr = D3D12GetInterface(i < 5 ? &CLASSES[i] : &NOBODY, &IUNKNOWN, &made);
        put("interface.");
        put_hex(i);
        field("=", (DWORD)hr);
        field(" out=", seen(made));
        made = UNSET;
        hr = D3D12GetInterface(i < 5 ? &CLASSES[i] : &NOBODY, &NOBODY, &made);
        field(" nobody=", (DWORD)hr);
        field(" out=", seen(made));
        put("\r\n");
    }
    line("experimental.none", (DWORD)D3D12EnableExperimentalFeatures(0, NULL, NULL, NULL));
    line("experimental.models", (DWORD)D3D12EnableExperimentalFeatures(1, &EXPERIMENTAL, NULL, NULL));
    line("experimental.nobody", (DWORD)D3D12EnableExperimentalFeatures(1, &NOBODY, NULL, NULL));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    exports();
    others();
    creations();
    ExitProcess(42);
}
