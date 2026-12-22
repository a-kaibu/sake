/*
 * Direct3D 12 の入口 (d3d12.dll の export と序数)、装置の作成、根の署名の読み戻しの測定。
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
static const GUID DESERIALIZER = {0x34AB647B, 0x3CC8, 0x46AC, {0x84, 0x1B, 0xC0, 0x96, 0x56, 0x45, 0xC0, 0x46}};
static const GUID VERSIONED_DESERIALIZER = {0x7F91CE67, 0x090C, 0x4BB7, {0xB7, 0x8E, 0xED, 0x8F, 0xF2, 0xE3, 0x1D, 0xA0}};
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

static unsigned char bytes[512];

static void deserialize(const char *name, const void *data, DWORD size) {
    DWORD i;
    for (i = 0; i < 6; i++) {
        void *made = UNSET;
        const GUID *iid = i % 3 == 0 ? (i < 3 ? &DESERIALIZER : &VERSIONED_DESERIALIZER) : (i % 3 == 1 ? &IUNKNOWN : &NOBODY);
        HRESULT hr = i < 3 ? D3D12CreateRootSignatureDeserializer(data, size, iid, &made) : D3D12CreateVersionedRootSignatureDeserializer(data, size, iid, &made);
        put(name);
        put(".");
        put_hex(i);
        field("=", (DWORD)hr);
        field(" out=", seen(made));
        put("\r\n");
        if (seen(made) == 1) {
            line(" refs", release(made));
        }
    }
}

static void root_words(const char *name, const ROOT *root, DWORD version) {
    const PARAMETER *p = root->parameter;
    DWORD i;
    put(name);
    field("=", root->parameters);
    field(" samplers=", root->samplers);
    field(" flags=", root->flags);
    put("\r\n");
    for (i = 0; i < root->parameters; i++) {
        DWORD words[4];
        words[0] = p[i].type;
        words[1] = p[i].body[0];
        words[2] = p[i].type == 0 ? seen((const void *)p[i].body[1]) : p[i].body[1];
        words[3] = p[i].visibility;
        put_words(words, 4);
        if (p[i].type == 1 || (p[i].type > 1 && version > 1)) {
            line("  third", p[i].body[2]);
        }
        if (p[i].type == 0 && p[i].body[1] != 0) {
            put_words((const DWORD *)p[i].body[1], p[i].body[0] * (version == 1 ? 5 : 6));
        }
    }
    if (root->samplers != 0) {
        put_words(root->sampler, root->samplers * (version == 3 ? 14 : 13));
    }
}

static void read_back(void) {
    static const RANGE11 in[3] = {{0, 3, 1, 2, 4, 0xFFFFFFFFu}, {1, 0xFFFFFFFFu, 7, 0, 1, 9}, {3, 2, 5, 6, 1, 0}};
    static const RANGE10 old[3] = {{0, 3, 1, 2, 0xFFFFFFFFu}, {1, 0xFFFFFFFFu, 7, 0, 9}, {3, 2, 5, 6, 0}};
    static SAMPLER12 samplers[1] = {{{0x15, 1, 2, 3, 0x3F800000, 4, 1, 2, 0, 0x7F7FFFFF, 60, 7, 5}, 1}};
    PARAMETER p[5] = {{1, {9, 8, 4}, 5}, {0, {2, 0, 0}, 0}, {3, {40, 1, 8}, 1}, {0, {1, 0, 0}, 5}, {0, {0, 0, 0}, 4}};
    DWORD version, asked, i;
    for (version = 1; version <= 3; version++) {
        VERSIONED desc;
        void *blob = NULL, *made = NULL;
        HRESULT hr;
        p[1].body[1] = version == 1 ? (DWORD)&old[0] : (DWORD)&in[0];
        p[3].body[1] = version == 1 ? (DWORD)&old[2] : (DWORD)&in[2];
        desc.version = version;
        desc.root.parameters = 5;
        desc.root.parameter = p;
        desc.root.samplers = 1;
        desc.root.sampler = samplers;
        desc.root.flags = 0x1D;
        samplers[0].old.border = version == 3 ? 3 : 2;
        hr = D3D12SerializeVersionedRootSignature(&desc, &blob, NULL);
        put("back.v");
        put_hex(version);
        field("=", (DWORD)hr);
        put("\r\n");
        if (hr != 0) {
            continue;
        }
        hr = D3D12CreateRootSignatureDeserializer(blob_bytes(blob), blob_size(blob), &DESERIALIZER, &made);
        line("back.old", (DWORD)hr);
        if (hr == 0) {
            const ROOT *root = (const ROOT *)SLOT(CALL0, made, 3)(made);
            root_words("back.old.desc", root, 1);
            line("back.old.same", (const ROOT *)SLOT(CALL0, made, 3)(made) == root);
            release(made);
        }
        made = NULL;
        hr = D3D12CreateVersionedRootSignatureDeserializer(blob_bytes(blob), blob_size(blob), &VERSIONED_DESERIALIZER, &made);
        line("back.new", (DWORD)hr);
        if (hr == 0) {
            const VERSIONED *own = (const VERSIONED *)SLOT(CALL0, made, 4)(made);
            line("back.new.version", own->version);
            root_words("back.new.desc", &own->root, own->version);
            for (asked = 0; asked < 5; asked++) {
                const VERSIONED *got = UNSET;
                hr = SLOT(CALL2, made, 3)(made, asked, (DWORD)&got);
                put("back.new.as.");
                put_hex(asked);
                field("=", (DWORD)hr);
                field(" out=", seen(got));
                field(" own=", got == own);
                put("\r\n");
                if (seen(got) == 1) {
                    line(" version", got->version);
                    root_words(" desc", &got->root, got->version);
                }
            }
            release(made);
        }
        release(blob);
    }
    /* 壊した入れ物 */
    {
        VERSIONED desc = {2, {1, p, 0, NULL, 1}};
        void *blob = NULL;
        DWORD size;
        D3D12SerializeVersionedRootSignature(&desc, &blob, NULL);
        size = blob_size(blob);
        for (i = 0; i < size; i++) {
            bytes[i] = ((const unsigned char *)blob_bytes(blob))[i];
        }
        release(blob);
        deserialize("good", bytes, size);
        deserialize("short", bytes, size - 1);
        deserialize("long", bytes, size + 4);
        deserialize("none", bytes, 0);
        bytes[4] ^= 1;
        deserialize("sum.wrong", bytes, size);
        for (asked = 0; asked < 4; asked++) {
            for (i = 4; i < 20; i++) {
                bytes[i] = (unsigned char)asked;
            }
            put("sum.");
            put_hex(asked);
            put("\r\n");
            deserialize(" filled", bytes, size);
        }
        for (i = 4; i < 20; i++) {
            bytes[i] = 0;
        }
        for (i = 0; i < size; i++) {
            void *made = NULL;
            unsigned char kept = bytes[i];
            HRESULT hr;
            if (i >= 4 && i < 20) {
                continue;
            }
            bytes[i] = kept ^ 0x10;
            hr = D3D12CreateVersionedRootSignatureDeserializer(bytes, size, &VERSIONED_DESERIALIZER, &made);
            put("flip.");
            put_hex(i);
            field("=", (DWORD)hr);
            put("\r\n");
            if (hr == 0) {
                release(made);
            }
            bytes[i] = kept;
        }
        line("null.old", (DWORD)D3D12CreateRootSignatureDeserializer(bytes, size, &DESERIALIZER, NULL));
        line("null.new", (DWORD)D3D12CreateVersionedRootSignatureDeserializer(bytes, size, &VERSIONED_DESERIALIZER, NULL));
        deserialize("null.data", NULL, 0);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    exports();
    read_back();
    others();
    creations();
    ExitProcess(42);
}
