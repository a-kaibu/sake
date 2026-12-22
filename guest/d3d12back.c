/*
 * Direct3D 12 の根の署名の読み戻し (d3d12.dll の D3D12CreateRootSignatureDeserializer と D3D12CreateVersionedRootSignatureDeserializer)
 * の測定。直列化した塊を版ごとに読み、版を変えて取り、壊した入れ物と壊した RTS0 の答えを書く。
 */
#include "d3d12.h"
#include "sehseen.h"

static const GUID IUNKNOWN = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID NOBODY = {0x12345678, 1, 2, {3, 4, 5, 6, 7, 8, 9, 10}};
static const GUID DESERIALIZER = {0x34AB647B, 0x3CC8, 0x46AC, {0x84, 0x1B, 0xC0, 0x96, 0x56, 0x45, 0xC0, 0x46}};
static const GUID VERSIONED_DESERIALIZER = {0x7F91CE67, 0x090C, 0x4BB7, {0xB7, 0x8E, 0xED, 0x8F, 0xF2, 0xE3, 0x1D, 0xA0}};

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
        field(" out=", shown(made));
        put("\r\n");
        if (shown(made) == 1) {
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
        words[2] = p[i].type == 0 ? shown((const void *)p[i].body[1]) : p[i].body[1];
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
                field(" out=", shown(got));
                field(" own=", got == own);
                put("\r\n");
                if (shown(got) == 1) {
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
        line("null.old", (DWORD)D3D12CreateRootSignatureDeserializer(bytes, size, &DESERIALIZER, NULL));
        line("null.new", (DWORD)D3D12CreateVersionedRootSignatureDeserializer(bytes, size, &VERSIONED_DESERIALIZER, NULL));
        deserialize("null.data", NULL, 0);
    }
}

/* 壊した入れ物を手で組む: 前書き 8 語、部分の番地、部分の頭 2 語と中身。ハッシュは 0 で確かめを飛ばす。 */
static DWORD whole[128];
static DWORD whole_size;
static DWORD *part;

static void build(const DWORD *words, DWORD count) {
    DWORD i;
    for (i = 0; i < 128; i++) {
        whole[i] = 0;
    }
    part = &whole[11];
    whole[0] = 0x43425844;
    whole[5] = 1;
    whole[7] = 1;
    whole[8] = 36;
    whole[9] = 0x30535452;
    whole[10] = count * 4;
    for (i = 0; i < count; i++) {
        part[i] = words[i];
    }
    whole_size = 44 + count * 4;
    whole[6] = whole_size;
}

/* 1.1 の、定数・表 (範囲 1 つ)・記述子・サンプラー 1 つの RTS0 */
static const DWORD PLAIN[] = {
    2, 3, 24, 1, 116, 1,
    1, 0, 60, 0, 0, 72, 2, 5, 104,
    7, 1, 2,
    1, 80, 0, 4, 9, 3, 0, 0xFFFFFFFFu,
    5, 6, 8,
    0x15, 1, 1, 1, 0, 16, 1, 0, 0, 0x7F7FFFFF, 3, 0, 0,
};
#define PLAIN_WORDS (sizeof(PLAIN) / 4)

static void plain(void) {
    build(PLAIN, PLAIN_WORDS);
}

static int __cdecl caught(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    if (record->flags & 6) {
        return CONTINUE_SEARCH;
    }
    field(" raised=", record->code);
    put("\r\n");
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void both_ways(void) {
    void *made = NULL;
    HRESULT hr = D3D12CreateRootSignatureDeserializer(whole, whole_size, &DESERIALIZER, &made);
    field(" old=", (DWORD)hr);
    if (hr == 0) {
        release(made);
    }
    made = NULL;
    hr = D3D12CreateVersionedRootSignatureDeserializer(whole, whole_size, &VERSIONED_DESERIALIZER, &made);
    field(" new=", (DWORD)hr);
    put("\r\n");
    if (hr == 0) {
        const VERSIONED *own = (const VERSIONED *)SLOT(CALL0, made, 4)(made);
        line(" version", own->version);
        root_words(" desc", &own->root, own->version);
        release(made);
    }
}

/* パラメーターの並びが部分の外にあるか。Windows は確かめずに NULL を読んで落ちるので、書かない。 */
static int parameters_outside(void) {
    return whole[10] >= 24 && part[1] != 0 && (part[1] > 1000 || part[2] + part[1] * 12 > whole[10]);
}

static void row(const char *name, DWORD index) {
    Registration frame;
    if (parameters_outside()) {
        return;
    }
    put(name);
    put(".");
    put_hex(index);
    attempt(&frame, caught, both_ways);
}

static void containers(void) {
    static const DWORD versions[] = {0, 2, 0x10000, 0x10001, 0x101};
    static const DWORD offsets[] = {0, 32, 35, 37, 40, 0x100, 0xFFFFFFFFu};
    static const DWORD sizes[] = {0, 20, 24, PLAIN_WORDS * 4 - 4, PLAIN_WORDS * 4 - 1, PLAIN_WORDS * 4 + 1, PLAIN_WORDS * 4 + 4, PLAIN_WORDS * 4 + 16, 0x7FFFFFFF, 0xFFFFFFFFu};
    DWORD i, k;
    plain();
    row("container", 0);
    for (i = 0; i < 5; i++) {
        plain();
        whole[5] = versions[i];
        row("container.version", i);
    }
    for (i = 0; i < 7; i++) {
        plain();
        whole[8] = offsets[i];
        row("container.offset", i);
    }
    for (i = 0; i < 10; i++) {
        plain();
        whole[10] = sizes[i];
        row("container.part", i);
    }
    for (i = 0; i < 4; i++) {
        plain();
        whole[7] = i == 0 ? 0 : (i == 1 ? 2 : (i == 2 ? 0x1000 : 0xFFFFFFFFu));
        row("container.parts", i);
    }
    for (i = 0; i < 12; i++) {
        plain();
        whole_size = whole[6] = i * 4;
        row("container.short", i);
    }
    for (i = 0; i < 3; i++) {
        plain();
        whole_size = whole_size + 4 * i;
        whole[6] = whole_size + (i == 0 ? 4 : 0);
        row("container.size", i);
    }
    /* 4 の倍数でない大きさ: 入れ物の終わりの後の 1〜3 バイトと、部分の大きさ */
    for (i = 0; i < 16; i++) {
        plain();
        whole_size += i & 3;
        whole[6] = whole_size;
        whole[10] += i >> 2;
        row("container.odd", i);
    }
    plain();
    whole[9] = 0x31535452;
    row("container.tag", 0);
    /* 二つの部分: 0 は別の札が先、1 は同じ札が二つ (先は旗 1、後は旗 2)、2 は二つの間に 4 バイトの隙間 */
    for (i = 0; i < 3; i++) {
        DWORD count;
        DWORD first = i == 1 ? 24 : 4;
        plain();
        count = 40 + 8 + first + 8 + PLAIN_WORDS * 4 + (i == 2 ? 4 : 0);
        for (k = 8; k < 128; k++) {
            whole[k] = 0;
        }
        whole[7] = 2;
        whole[8] = 40;
        whole[9] = 40 + 8 + first + (i == 2 ? 4 : 0);
        whole[10] = i == 1 ? 0x30535452 : 0x58585858;
        whole[11] = first;
        if (i == 1) {
            whole[12] = 1;
            whole[14] = 24;
            whole[16] = 24;
            whole[17] = 2;
        }
        part = &whole[whole[9] / 4];
        part[0] = 0x30535452;
        part[1] = PLAIN_WORDS * 4;
        for (k = 0; k < PLAIN_WORDS; k++) {
            part[2 + k] = PLAIN[k];
        }
        whole_size = whole[6] = count;
        row("container.two", i);
    }
}

static void parts(void) {
    static const DWORD values[] = {0, 1, 2, 3, 4, 5, 6, 8, 9, 0x10, 0x18, 0x1C, 0x1000, 0x10000, 0x80000000u, 0xFFFFFFFFu, 0x20000000u, 0x15555556u};
    DWORD i, k;
    for (i = 0; i <= PLAIN_WORDS; i++) {
        build(PLAIN, i);
        row("part.words", i);
    }
    for (i = 0; i < PLAIN_WORDS; i++) {
        for (k = 0; k < sizeof(values) / 4; k++) {
            if (i > 40 || (i > 29 && k > 2 && k < 14)) {
                continue;
            }
            plain();
            part[i] = values[k];
            row("part.word", (i << 8) | k);
        }
    }
    /* 端の番地: 中身がちょうど終わりまでと、1 バイト越える */
    for (i = 0; i < 6; i++) {
        plain();
        part[i < 2 ? 2 : (i < 4 ? 4 : 11)] = PLAIN_WORDS * 4 - (i < 2 ? 36 : (i < 4 ? 52 : 8)) + (i & 1);
        row("part.end", i);
    }
    for (i = 1; i < 4; i++) {
        plain();
        part[0] = i;
        row("part.version", i);
        plain();
        part[0] = i;
        part[1] = part[3] = 0;
        row("part.empty", i);
        part[2] = part[4] = 0xFFFFFFFFu;
        row("part.nowhere", i);
        part[2] = part[4] = 0x1000;
        row("part.far", i);
    }
}

/* 版 1.0 の範囲と記述子を 1.1 の形で取ると付く旗と、1.0 で溢れる旗の値。 */
static void upgrades(void) {
    DWORD i, k;
    for (i = 0; i < 6; i++) {
        void *made = NULL;
        HRESULT hr;
        plain();
        part[0] = 1;
        part[18] = i == 5 ? 0 : 1;
        part[19] = i == 5 ? 0x1000 : 80;
        part[20] = i;
        part[12] = 2 + i % 3;
        hr = D3D12CreateVersionedRootSignatureDeserializer(whole, whole_size, &VERSIONED_DESERIALIZER, &made);
        put("upgrade.");
        put_hex(i);
        field("=", (DWORD)hr);
        put("\r\n");
        if (hr != 0) {
            continue;
        }
        for (k = 1; k < 4; k++) {
            const VERSIONED *got = NULL, *more = NULL;
            line(" as", (DWORD)SLOT(CALL2, made, 3)(made, k, (DWORD)&got));
            root_words(" desc", &got->root, k);
            SLOT(CALL2, made, 3)(made, k, (DWORD)&more);
            line(" same", got == more);
        }
        release(made);
    }
}

static void queries(void) {
    void *made = NULL, *found;
    DWORD i, k;
    plain();
    for (k = 0; k < 2; k++) {
        HRESULT hr = k == 0 ? D3D12CreateRootSignatureDeserializer(whole, whole_size, &DESERIALIZER, &made) : D3D12CreateVersionedRootSignatureDeserializer(whole, whole_size, &VERSIONED_DESERIALIZER, &made);
        if (hr != 0) {
            continue;
        }
        line("query.add", (DWORD)SLOT(CALL0, made, 1)(made));
        line("query.release", release(made));
        for (i = 0; i < 4; i++) {
            const GUID *iid = i == 0 ? &IUNKNOWN : (i == 1 ? &DESERIALIZER : (i == 2 ? &VERSIONED_DESERIALIZER : &NOBODY));
            found = UNSET;
            put("query.");
            put_hex((k << 8) | i);
            field("=", (DWORD)SLOT(CALL2, made, 0)(made, (DWORD)iid, (DWORD)&found));
            field(" out=", shown(found));
            field(" same=", found == made);
            put("\r\n");
            if (shown(found) == 1) {
                line(" refs", release(found));
            }
        }
        line("query.end", release(made));
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    read_back();
    queries();
    upgrades();
    containers();
    parts();
    ExitProcess(42);
}
