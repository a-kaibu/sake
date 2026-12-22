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

/* 入口が受けるかを調べる IID。Debug..Debug6, Tools..Tools2, DRED の設定..設定2, SDKConfiguration, SDKConfiguration1, DeviceFactory,
 * DeviceConfiguration, 装置, 装置の検査, 知らせの列 (装置へも照会する) */
static const GUID OPENED[] = {
    {0x344488B7, 0x6846, 0x474B, {0xB9, 0x89, 0xF0, 0x27, 0x44, 0x82, 0x45, 0xE0}},
    {0xAFFAA4CA, 0x63FE, 0x4D8E, {0xB8, 0xAD, 0x15, 0x90, 0x00, 0xAF, 0x43, 0x04}},
    {0x93A665C4, 0xA3B2, 0x4E5D, {0xB6, 0x92, 0xA2, 0x6A, 0xE1, 0x4E, 0x33, 0x74}},
    {0x5CF4E58F, 0xF671, 0x4FF1, {0xA5, 0x42, 0x36, 0x86, 0xE3, 0xD1, 0x53, 0xD1}},
    {0x014B816E, 0x9EC5, 0x4A2F, {0xA8, 0x45, 0xFF, 0xBE, 0x44, 0x1C, 0xE1, 0x3A}},
    {0x548D6B12, 0x09FA, 0x40E0, {0x90, 0x69, 0x5D, 0xCD, 0x58, 0x9A, 0x52, 0xC9}},
    {0x82A816D6, 0x5D01, 0x4157, {0x97, 0xD0, 0x49, 0x75, 0x46, 0x3F, 0xD1, 0xED}},
    {0x7071E1F0, 0xE84B, 0x4B33, {0x97, 0x4F, 0x12, 0xFA, 0x49, 0xDE, 0x65, 0xC5}},
    {0x4B95BA9F, 0x7B71, 0x4BA7, {0x8A, 0xAD, 0x8A, 0x55, 0x50, 0xE9, 0x4E, 0x46}},
    {0x0B4E07EF, 0x0FD8, 0x47DC, {0x8D, 0xE7, 0x82, 0x4B, 0x95, 0x33, 0x36, 0x40}},
    {0x82BC481C, 0x6B9B, 0x4030, {0xAE, 0xDB, 0x7E, 0xE3, 0xD1, 0xDF, 0x1E, 0x63}},
    {0xDBD5AE51, 0x3317, 0x4F0A, {0xAD, 0xF9, 0x1D, 0x7C, 0xED, 0xCA, 0xAE, 0x0B}},
    {0x61552388, 0x01AB, 0x4008, {0xA4, 0x36, 0x83, 0xDB, 0x18, 0x95, 0x66, 0xEA}},
    {0xE9EB5314, 0x33AA, 0x42B2, {0xA7, 0x18, 0xD7, 0x7F, 0x58, 0xB1, 0xF1, 0xC7}},
    {0x8AAF9303, 0xAD25, 0x48B9, {0x9A, 0x57, 0xD9, 0xC3, 0x7E, 0x00, 0x9D, 0x9F}},
    {0x61F307D3, 0xD34E, 0x4E7C, {0x83, 0x74, 0x3B, 0xA4, 0xDE, 0x23, 0xCC, 0xCB}},
    {0x78DBF87B, 0xF766, 0x422B, {0xA6, 0x1C, 0xC8, 0xC4, 0x46, 0xBD, 0xB9, 0xAD}},
    {0x189819F1, 0x1DB6, 0x4B57, {0xBE, 0x54, 0x18, 0x21, 0x33, 0x9B, 0x85, 0xF7}},
    {0x3FEBD6DD, 0x4973, 0x4787, {0x81, 0x94, 0xE4, 0x5F, 0x9E, 0x28, 0x92, 0x3E}},
    {0x0742A90B, 0xC387, 0x483F, {0xB9, 0x46, 0x30, 0xA7, 0xE4, 0xE6, 0x14, 0x58}},
};
/* 新しい装置の IID (ID3D12Device11..14) と、装置が答えそうな他の IID: IDXGIObject, IDXGIDevice, IDXGIAdapter, ID3D12DeviceChild, ID3D12Pageable */
static const GUID NEWER[] = {
    {0x5405C344, 0xD457, 0x444E, {0xB4, 0xDD, 0x23, 0x66, 0xE4, 0x5A, 0xEE, 0x39}},
    {0x5AF5C532, 0x4C91, 0x4CD0, {0xB5, 0x41, 0x15, 0xA4, 0x05, 0x39, 0x5F, 0xC5}},
    {0x14EECFFC, 0x4DF8, 0x40F7, {0xA1, 0x18, 0x5C, 0x81, 0x6F, 0x45, 0x69, 0x5E}},
    {0x5F6E592D, 0xD895, 0x44C2, {0x8E, 0x4A, 0x88, 0xAD, 0x49, 0x26, 0xD3, 0x23}},
    {0xAEC22FB8, 0x76F3, 0x4639, {0x9B, 0xE0, 0x28, 0xEB, 0x43, 0xA6, 0x7A, 0x2E}},
    {0x54EC77FA, 0x1377, 0x44E6, {0x8C, 0x32, 0x88, 0xFD, 0x5F, 0x44, 0xC8, 0x4C}},
    {0x2411E7E1, 0x12AC, 0x4CCF, {0xBD, 0x14, 0x97, 0x98, 0xE8, 0x53, 0x4D, 0xC0}},
    {0x905DB94B, 0xA00C, 0x4140, {0x9D, 0xF5, 0x2B, 0x64, 0xCA, 0x9E, 0xA3, 0x57}},
    {0x63EE58FB, 0x1268, 0x4835, {0x86, 0xDA, 0xF0, 0x08, 0xCE, 0x62, 0xF0, 0xD6}},
};
/* 実験の機能: ShaderModels, TiledResourceTier4, MetaCommand, ComputeOnlyDevices */
static const GUID FEATURES[] = {
    {0x76F5573E, 0xF13A, 0x40F5, {0xB2, 0x97, 0x81, 0xCE, 0x9E, 0x18, 0x93, 0x3F}},
    {0xC9C4725F, 0xA81A, 0x4F56, {0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB}},
    {0xC734C97E, 0x8077, 0x48C8, {0x9F, 0xDC, 0xD9, 0xD1, 0xDD, 0x31, 0xDD, 0x77}},
    {0x50F7AB08, 0x4B6D, 0x4E14, {0x89, 0xA5, 0x5D, 0x16, 0xCD, 0x27, 0x25, 0x94}},
};

static void opened(void) {
    DWORD i, k;
    void *made;
    for (k = 0; k < 6; k++) {
        for (i = 0; i < sizeof(OPENED) / sizeof(OPENED[0]); i++) {
            HRESULT hr;
            made = UNSET;
            hr = k < 5 ? D3D12GetInterface(&CLASSES[k], &OPENED[i], &made) : D3D12GetDebugInterface(&OPENED[i], &made);
            put("opened.");
            put_hex((k << 8) | i);
            field("=", (DWORD)hr);
            field(" out=", shown(made));
            if (shown(made) == 1) {
                /* 二度目の入口が同じものを返すか、どの IID の照会に答えるか (答えが同じポインタの IID も) */
                void *twin = UNSET;
                DWORD bit, answers = 0, same = 0;
                hr = k < 5 ? D3D12GetInterface(&CLASSES[k], &OPENED[i], &twin) : D3D12GetDebugInterface(&OPENED[i], &twin);
                field(" twin=", twin == made);
                release(twin);
                for (bit = 0; bit < 21; bit++) {
                    void *found = UNSET;
                    hr = SLOT(CALL2, made, 0)(made, (DWORD)(bit < 20 ? &OPENED[bit] : &IUNKNOWN), (DWORD)&found);
                    if (hr == 0) {
                        answers |= 1u << bit;
                        same |= (DWORD)(found == made) << bit;
                        release(found);
                    } else if ((DWORD)hr != 0x80004002u || found != NULL) {
                        field(" odd=", (DWORD)hr);
                    }
                }
                field(" answers=", answers);
                field(" same=", same);
                field(" more=", (DWORD)SLOT(CALL0, made, 1)(made));
                field(" less=", release(made));
                field(" refs=", release(made));
            }
            put("\r\n");
        }
        put("opened.null.");
        put_hex(k);
        field("=", (DWORD)(k < 5 ? D3D12GetInterface(&CLASSES[k], &OPENED[0], NULL) : D3D12GetDebugInterface(&IUNKNOWN, NULL)));
        put("\r\n");
    }
    line("opened.null.nobody", (DWORD)D3D12GetInterface(&NOBODY, &NOBODY, NULL));
    made = UNSET;
    line("debug.unknown", (DWORD)D3D12GetDebugInterface(&IUNKNOWN, &made));
    for (i = 0; i < 4; i++) {
        put("experimental.");
        put_hex(i);
        field("=", (DWORD)D3D12EnableExperimentalFeatures(1, &FEATURES[i], NULL, NULL));
        field(" all=", (DWORD)D3D12EnableExperimentalFeatures(i + 1, FEATURES, NULL, NULL));
        put("\r\n");
    }
}

static void exports(void) {
    static const char *const names[] = {
        "D3D12CreateDevice", "D3D12GetDebugInterface", "D3D12CreateRootSignatureDeserializer", "D3D12CreateVersionedRootSignatureDeserializer",
        "D3D12EnableExperimentalFeatures", "D3D12GetInterface", "D3D12SerializeRootSignature", "D3D12SerializeVersionedRootSignature",
    };
    static const DWORD ordinals[] = {101, 102, 106, 107, 109, 110, 115, 116};
    HANDLE module = LoadLibraryA("d3d12.dll");
    DWORD i, k;
    for (i = 0; i < 8; i++) {
        void *named = GetProcAddress(module, names[i]);
        put(names[i]);
        field("=", shown(named));
        for (k = 0; k < 8; k++) {
            if (named != NULL && GetProcAddress(module, (LPCSTR)ordinals[k]) == named) {
                field(" ordinal=", ordinals[k]);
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
    field(" out=", shown(made));
    field(" last=", GetLastError());
    put("\r\n");
    return shown(made) == 1 ? made : NULL;
}

static void creations(void) {
    static const DWORD levels[] = {0xB000, 0xB100, 0xC000, 0xC100, 0xC200, 0xA100, 0xA000, 0x9300, 0x9100, 0x1000, 0x100, 0, 1, 0xB001, 0xC300, 0xFFFFFFFFu};
    static const unsigned char steps[] = {0, 0, 1, 0, 2, 0, 3, 1, 1, 2, 1, 3, 2, 2, 3, 3, 0};
    void *first, *second, *unknown = UNSET;
    DWORD i;
    HRESULT hr;
    /* 装置が無い時の失敗と、作らない確かめ */
    device("cold.level", 0, NULL, 0xA000, &DEVICE[0]);
    device("cold.level", 1, NULL, 0xC200, &DEVICE[0]);
    SetLastError(1234);
    line("cold.check", (DWORD)D3D12CreateDevice(NULL, 0xB000, &DEVICE[0], NULL));
    line("cold.check.last", GetLastError());
    SetLastError(1234);
    line("cold.check", (DWORD)D3D12CreateDevice(NULL, 0xA000, &DEVICE[0], NULL));
    line("cold.check.last", GetLastError());
    device("cold.iid", 0, NULL, 0xB000, &NOBODY);
    device("cold.iid", 1, NULL, 0xB000, &NOBODY);
    /* 装置が無いままの呼び出しの全ての二つ組 (0: 知らない水準, 1: 作らない確かめ, 2: 知らない IID, 3: 作って返す) と最後のエラー */
    for (i = 0; i < sizeof(steps) / sizeof(steps[0]); i++) {
        void *made = UNSET;
        SetLastError(1234);
        hr = D3D12CreateDevice(NULL, steps[i] == 0 ? 0xA000 : 0xB000, steps[i] == 2 ? &NOBODY : &DEVICE[0], steps[i] == 1 ? NULL : &made);
        put("cold.step.");
        put_hex(i);
        field("=", steps[i]);
        field(" hr=", (DWORD)hr);
        field(" last=", GetLastError());
        if (shown(made) == 1) {
            SetLastError(1234);
            field(" left=", release(made));
            field(" last=", GetLastError());
        }
        put("\r\n");
    }
    first = device("device", 0, NULL, 0xB000, &DEVICE[0]);
    second = device("device", 1, NULL, 0xB000, &DEVICE[0]);
    line("device.same", first == second);
    if (first != NULL) {
        line("device.refs", (DWORD)SLOT(CALL0, first, 1)(first));
        line("device.refs", release(first));
        line("device.removed", (DWORD)SLOT(CALL0, first, 37)(first));
        line("device.nodes", (DWORD)SLOT(CALL0, first, 7)(first));
        for (i = 0; i < 8; i++) {
            DWORD kind = i < 6 ? i : (i == 6 ? 0x80000000u : 0xFFFFFFFFu);
            put("device.increment.");
            put_hex(kind);
            field("=", (DWORD)SLOT(CALL1, first, 15)(first, kind));
            put("\r\n");
        }
        hr = SLOT(CALL2, first, 0)(first, (DWORD)&IUNKNOWN, (DWORD)&unknown);
        line("device.unknown", (DWORD)hr);
        line("device.unknown.same", unknown == first);
        if (shown(unknown) == 1) {
            /* IUnknown と装置の設定のポインタの関係と、そこからの照会 */
            void *config = UNSET, *again = UNSET, *back = UNSET;
            line("device.config", (DWORD)SLOT(CALL2, first, 0)(first, (DWORD)&OPENED[16], (DWORD)&config));
            line("device.config.unknown", config == unknown);
            line("device.config.again", (DWORD)SLOT(CALL2, first, 0)(first, (DWORD)&OPENED[16], (DWORD)&again));
            line("device.config.again.same", again == config);
            line("device.config.back", (DWORD)SLOT(CALL2, config, 0)(config, (DWORD)&DEVICE[0], (DWORD)&back));
            line("device.config.back.same", back == first);
            back = UNSET;
            line("device.config.nobody", (DWORD)SLOT(CALL2, config, 0)(config, (DWORD)&NOBODY, (DWORD)&back));
            line("device.config.nobody.out", shown(back));
            line("device.config.null", (DWORD)SLOT(CALL2, config, 0)(config, (DWORD)&DEVICE[0], 0));
            release(config);
            release(again);
            line("device.config.refs", release(first));
            release(unknown);
        }
        for (i = 0; i < 13; i++) {
            void *found = UNSET;
            const GUID *iid = i < 11 ? &DEVICE[i] : (i == 11 ? &OBJECT : &NOBODY);
            hr = SLOT(CALL2, first, 0)(first, (DWORD)iid, (DWORD)&found);
            put("device.query.");
            put_hex(i);
            field("=", (DWORD)hr);
            field(" out=", shown(found));
            field(" same=", found == first);
            put("\r\n");
            if (shown(found) == 1) {
                release(found);
            }
        }
        for (i = 0; i < sizeof(OPENED) / sizeof(OPENED[0]); i++) {
            void *found = UNSET;
            hr = SLOT(CALL2, first, 0)(first, (DWORD)&OPENED[i], (DWORD)&found);
            put("device.opened.");
            put_hex(i);
            field("=", (DWORD)hr);
            field(" out=", shown(found));
            field(" same=", found == first);
            put("\r\n");
            if (shown(found) == 1) {
                release(found);
            }
        }
        for (i = 0; i < sizeof(NEWER) / sizeof(NEWER[0]); i++) {
            void *found = UNSET;
            hr = SLOT(CALL2, first, 0)(first, (DWORD)&NEWER[i], (DWORD)&found);
            put("device.newer.");
            put_hex(i);
            field("=", (DWORD)hr);
            field(" out=", shown(found));
            field(" same=", found == first);
            put("\r\n");
            if (shown(found) == 1) {
                release(found);
            }
        }
        line("device.refs.end", (DWORD)SLOT(CALL0, first, 1)(first));
        line("device.refs.end", release(first));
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
        SetLastError(1234);
        line("device.release", release(second));
        /* 照会した IUnknown と、IID が NULL の入口で受けた分を返すと消え、次は新しく作る */
        line("device.last", release(second));
        line("device.last", release(second));
        line("device.last.error", GetLastError());
        second = device("again", 0, NULL, 0xB000, &DEVICE[0]);
        if (second != NULL) {
            void *owner = UNSET;
            line("again.unknown", (DWORD)SLOT(CALL2, second, 0)(second, (DWORD)&IUNKNOWN, (DWORD)&owner));
            line("again.unknown.refs", (DWORD)SLOT(CALL0, owner, 1)(owner));
            line("again.refs", (DWORD)SLOT(CALL0, second, 1)(second));
            line("again.unknown.release", release(owner));
            line("again.release", release(second));
            line("again.unknown.release", release(owner));
            line("again.query", (DWORD)SLOT(CALL2, second, 0)(second, (DWORD)&DEVICE[0], 0));
            line("again.end", release(second));
            line("again.gone", release(second));
            second = device("fresh", 0, NULL, 0xB000, &DEVICE[0]);
            line("fresh.refs", (DWORD)SLOT(CALL0, second, 1)(second));
        }
    }
}

static void others(void) {
    void *made = UNSET;
    DWORD i;
    HRESULT hr = D3D12GetDebugInterface(&DEBUG, &made);
    line("debug", (DWORD)hr);
    line("debug.out", shown(made));
    made = UNSET;
    line("debug.nobody", (DWORD)D3D12GetDebugInterface(&NOBODY, &made));
    line("debug.nobody.out", shown(made));
    line("debug.null", (DWORD)D3D12GetDebugInterface(&DEBUG, NULL));
    line("debug.null.nobody", (DWORD)D3D12GetDebugInterface(&NOBODY, NULL));
    for (i = 0; i < 6; i++) {
        made = UNSET;
        hr = D3D12GetInterface(i < 5 ? &CLASSES[i] : &NOBODY, &IUNKNOWN, &made);
        put("interface.");
        put_hex(i);
        field("=", (DWORD)hr);
        field(" out=", shown(made));
        made = UNSET;
        hr = D3D12GetInterface(i < 5 ? &CLASSES[i] : &NOBODY, &NOBODY, &made);
        field(" nobody=", (DWORD)hr);
        field(" out=", shown(made));
        put("\r\n");
    }
    {
        static const GUID twice[] = {
            {0xC9C4725F, 0xA81A, 0x4F56, {0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB}},
            {0xC9C4725F, 0xA81A, 0x4F56, {0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB}},
        };
        line("experimental.twice", (DWORD)D3D12EnableExperimentalFeatures(2, twice, NULL, NULL));
    }
    line("experimental.none", (DWORD)D3D12EnableExperimentalFeatures(0, NULL, NULL, NULL));
    line("experimental.models", (DWORD)D3D12EnableExperimentalFeatures(1, &EXPERIMENTAL, NULL, NULL));
    line("experimental.nobody", (DWORD)D3D12EnableExperimentalFeatures(1, &NOBODY, NULL, NULL));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    exports();
    others();
    opened();
    creations();
    ExitProcess(42);
}
