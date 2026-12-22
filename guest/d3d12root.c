/*
 * Direct3D 12 の根の署名の直列化 (d3d12.dll) の格子の測定。D3D12SerializeVersionedRootSignature と D3D12SerializeRootSignature に、
 * 旗・見える段・種類・範囲・サンプラーの欄・登録の重なりを一つずつ変えて渡し、返す値と、出来た塊の大きさとハッシュ、失敗の知らせの文を書く。
 */
#include "d3d12.h"

#define MANY 0xFFFFFFFFu
#define NAN_BITS 0x7FC00000u
#define LOD_MOST 0x7F7FFFFFu

static PARAMETER parameters[8];
static DWORD parameter_count;
static RANGE11 ranges[8];
static RANGE10 old_ranges[8];
static DWORD range_count;
static SAMPLER12 samplers[4];
static SAMPLER old_samplers[4];
static DWORD sampler_count;
static DWORD flags;

static void reset(void) {
    parameter_count = 0;
    range_count = 0;
    sampler_count = 0;
    flags = 0;
}

static void add(DWORD type, DWORD a, DWORD b, DWORD c, DWORD visibility) {
    PARAMETER *p = &parameters[parameter_count++];
    p->type = type;
    p->body[0] = a;
    p->body[1] = b;
    p->body[2] = c;
    p->visibility = visibility;
}

/* 範囲を足す。表は table で作る。 */
static void range(DWORD type, DWORD count, DWORD base, DWORD space, DWORD range_flags, DWORD offset) {
    RANGE11 *r = &ranges[range_count++];
    r->type = type;
    r->count = count;
    r->base = base;
    r->space = space;
    r->flags = range_flags;
    r->offset = offset;
}

/* 範囲の `first` 番目からの `count` 個の表。範囲の番地は渡すときに版に合わせて入れる。 */
static void table(DWORD first, DWORD count, DWORD visibility) {
    add(0, count, first, 0, visibility);
}

static SAMPLER12 *sampler(DWORD filter, DWORD reg, DWORD space, DWORD visibility) {
    SAMPLER12 *s = &samplers[sampler_count++];
    s->old.filter = filter;
    s->old.u = s->old.v = s->old.w = 1;
    s->old.bias = 0;
    s->old.anisotropy = 16;
    s->old.comparison = 1;
    s->old.border = 0;
    s->old.min_lod = 0;
    s->old.max_lod = LOD_MOST;
    s->old.reg = reg;
    s->old.space = space;
    s->old.visibility = visibility;
    s->flags = 0;
    return s;
}

static HRESULT serialize(DWORD version, void **blob, void **error) {
    PARAMETER given[8];
    VERSIONED desc;
    DWORD i;
    for (i = 0; i < parameter_count; i++) {
        given[i] = parameters[i];
        if (given[i].type == 0) {
            given[i].body[1] = version == 0 || version == 1 ? (DWORD)&old_ranges[parameters[i].body[1]] : (DWORD)&ranges[parameters[i].body[1]];
        }
    }
    for (i = 0; i < range_count; i++) {
        old_ranges[i].type = ranges[i].type;
        old_ranges[i].count = ranges[i].count;
        old_ranges[i].base = ranges[i].base;
        old_ranges[i].space = ranges[i].space;
        old_ranges[i].offset = ranges[i].offset;
    }
    for (i = 0; i < sampler_count; i++) {
        old_samplers[i] = samplers[i].old;
    }
    desc.version = version;
    desc.root.parameters = parameter_count;
    desc.root.parameter = given;
    desc.root.samplers = sampler_count;
    desc.root.sampler = version == 3 ? (const void *)samplers : (const void *)old_samplers;
    desc.root.flags = flags;
    /* 版 0 は古い入口 */
    return version == 0 ? D3D12SerializeRootSignature(&desc.root, 1, blob, error) : D3D12SerializeVersionedRootSignature(&desc, blob, error);
}

static void report(HRESULT hr, void *blob, void *error) {
    put_hex((DWORD)hr);
    if (shown(blob) == 1) {
        field(" size=", blob_size(blob));
        field(" fnv=", fnv(blob_bytes(blob), blob_size(blob)));
        release(blob);
    } else {
        field(" blob=", shown(blob));
    }
    if (shown(error) == 1) {
        put(" ");
        put_text(blob_bytes(error), blob_size(error));
        release(error);
    } else {
        field(" error=", shown(error));
    }
    put("\r\n");
}

static void one(const char *name, DWORD index, DWORD version) {
    void *blob = UNSET, *error = UNSET;
    HRESULT hr = serialize(version, &blob, &error);
    put(name);
    put(".");
    put_hex(index);
    put(".v");
    put_hex(version);
    put("=");
    report(hr, blob, error);
}

static void every(const char *name, DWORD index) {
    DWORD version;
    for (version = 0; version <= 3; version++) {
        one(name, index, version);
    }
}

static void both(const char *name, DWORD index) {
    one(name, index, 1);
    one(name, index, 3);
}

/* 受けるなら 1 のビットの列。 */
static DWORD taken(DWORD version) {
    void *blob = NULL, *error = NULL;
    HRESULT hr = serialize(version, &blob, &error);
    if (blob != NULL) {
        release(blob);
    }
    if (error != NULL) {
        release(error);
    }
    return hr == 0;
}

static void dump(const char *name, DWORD version) {
    void *blob = NULL;
    HRESULT hr = serialize(version, &blob, NULL);
    put(name);
    put(".v");
    put_hex(version);
    put("=");
    put_hex((DWORD)hr);
    put("\r\n");
    if (blob != NULL) {
        put_words(blob_bytes(blob), blob_size(blob) / 4);
        release(blob);
    }
}

static void root_flags(void) {
    static const DWORD more[] = {0, 0xFFF, 0x81, 0x80000080u, 0x7F};
    DWORD i;
    for (i = 0; i < 32; i++) {
        reset();
        flags = 1u << i;
        both("flags.bit", i);
    }
    for (i = 0; i < 5; i++) {
        reset();
        flags = more[i];
        every("flags.more", i);
    }
}

static void kinds(void) {
    DWORD type, visibility;
    for (type = 0; type < 6; type++) {
        reset();
        add(type, 0, 0, type == 1 ? 1 : 0, 0);
        every("type", type);
    }
    for (visibility = 0; visibility < 10; visibility++) {
        reset();
        add(1, 0, 0, 1, visibility);
        both("visibility.constant", visibility);
        reset();
        sampler(0, 0, 0, visibility);
        both("visibility.sampler", visibility);
    }
    reset();
    flags = 0x80;
    add(1, 0, 0, 1, 0);
    every("local.all", 0);
    reset();
    flags = 0x80;
    add(1, 0, 0, 1, 5);
    every("local.pixel", 0);
    reset();
    flags = 0x80;
    sampler(0, 0, 0, 5);
    every("local.sampler", 0);
}

static void constants(void) {
    static const DWORD counts[] = {0, 1, 64, 65, MANY};
    static const DWORD places[][2] = {{0, 0}, {MANY, 0}, {0, 0xFFFFFFEFu}, {0, 0xFFFFFFF0u}, {MANY, MANY}};
    DWORD i;
    for (i = 0; i < 5; i++) {
        reset();
        add(1, 0, 0, counts[i], 0);
        every("constants", i);
        reset();
        add(1, places[i][0], places[i][1], 1, 0);
        every("place", i);
    }
}

static void descriptors(void) {
    static const DWORD high[] = {0x10, 0x100, 0x10000, 0x80000000u};
    DWORD type, i;
    for (type = 2; type < 5; type++) {
        for (i = 0; i < 20; i++) {
            reset();
            add(type, 1, 2, i < 16 ? i : high[i - 16], 3);
            one("descriptor", (type << 8) | i, 2);
        }
        both("descriptor.old", type);
    }
}

static void tables(void) {
    static const DWORD counts[] = {0, 1, MANY, 0xFFFFFFFEu};
    static const DWORD bases[] = {0, 1, 2, 3, MANY};
    static const DWORD offsets[] = {MANY, 0, 1, 2, 3, 0xFFFFFFFEu};
    static const DWORD high[] = {0x10000, 0x10001, 0x10002, 0x10004, 0x10008, 0x10010, 0x10, 0x20000, 0x80000000u};
    DWORD type, i, k;
    reset();
    table(0, 0, 0);
    every("table.empty", 0);
    for (type = 0; type < 6; type++) {
        reset();
        range(type, 1, 0, 0, 0, MANY);
        table(0, 1, 0);
        every("range.type", type);
        for (i = 0; type < 4 && i < 25; i++) {
            reset();
            range(type, 1, 0, 0, i < 16 ? i : high[i - 16], MANY);
            table(0, 1, 0);
            one("range.flags", (type << 8) | i, 2);
        }
    }
    for (i = 0; i < 4; i++) {
        for (k = 0; k < 5; k++) {
            reset();
            range(0, counts[i], bases[k], 0, 0, MANY);
            table(0, 1, 0);
            both("range.count", (i << 8) | k);
        }
        for (k = 0; k < 6; k++) {
            reset();
            range(0, counts[i], 0, 0, 0, offsets[k]);
            table(0, 1, 0);
            both("range.offset", (i << 8) | k);
        }
    }
    for (i = 0; i < 4; i++) {
        for (k = 0; k < 6; k++) {
            reset();
            range(0, counts[i == 0 ? 1 : i], 0, 0, 0, i == 0 ? 0xFFFFFFFEu : MANY);
            range(1, 2, 0, 0, 0, offsets[k]);
            table(0, 2, 0);
            both("range.second", (i << 8) | k);
        }
    }
    for (type = 0; type < 4; type++) {
        for (k = 0; k < 4; k++) {
            reset();
            range(type, 1, 0, 0, 0, MANY);
            range(k, 1, 1, 0, 0, MANY);
            table(0, 2, 0);
            one("range.mixed", (type << 8) | k, 2);
        }
    }
    /* 二つ目の表と、三つ目の範囲の誤りの番号 */
    reset();
    range(0, 1, 0, 0, 0, MANY);
    range(1, 1, 0, 0, 0, MANY);
    range(2, 1, 0, 0, 0, MANY);
    range(2, 0, 1, 0, 0, MANY);
    table(0, 2, 5);
    table(2, 2, 1);
    every("table.second", 0);
}

/* 欄 `at` 番目を `value` にしたサンプラー。 */
static void sampler_field(const char *name, DWORD at, DWORD index, DWORD filter, DWORD value) {
    reset();
    sampler(filter, 0, 0, 0);
    ((DWORD *)samplers)[at] = value;
    both(name, index);
}

static void static_samplers(void) {
    static const DWORD biases[] = {0xC1800000u, 0xC1800001u, 0x417FD70Au, 0x417FD70Bu, 0x41800000u, NAN_BITS, 0xFFC00000u, 0x7F800000u, 0x80000000u, 0xC2280000u, 0x7F7FFFFFu, 0x00000001u, 0xC1801000u, 0x418C1000u, 0xFF800000u, 0x7F800001u, 0xFFC00001u, 0xC1803000u};
    static const DWORD lods[] = {NAN_BITS, 0x7F800000u, 0xFF800000u, 0xBF800000u, 0xFFFFFFFFu};
    DWORD i, k, bits;
    for (k = 0; k < 4; k++) {
        for (i = 0, bits = 0; i < 0x220; i++) {
            reset();
            sampler(i, 0, 0, 0);
            bits |= taken(k) << (i % 32);
            if (i % 32 == 31) {
                put("filters.v");
                put_hex(k);
                put(".");
                put_hex(i - 31);
                field("=", bits);
                put("\r\n");
                bits = 0;
            }
        }
    }
    sampler_field("sampler.filter", 0, 0, 0, 0x54);
    sampler_field("sampler.filter", 0, 1, 0, MANY);
    for (i = 1; i < 4; i++) {
        for (k = 0; k < 7; k++) {
            sampler_field("sampler.address", i, (i << 8) | k, 0, k);
        }
    }
    for (i = 0; i < 18; i++) {
        sampler_field("sampler.bias", 4, i, 0, biases[i]);
    }
    for (i = 0; i < 3; i++) {
        sampler_field("sampler.anisotropy", 5, i, 0, i == 0 ? 0 : 15 + i);
        sampler_field("sampler.anisotropy", 5, 16 + i, 0x55, i == 0 ? 0 : 15 + i);
    }
    for (i = 0; i < 10; i++) {
        sampler_field("sampler.comparison", 6, i, 0, i);
        sampler_field("sampler.comparison", 6, 16 + i, 0x80, i);
    }
    for (i = 0; i < 7; i++) {
        sampler_field("sampler.border", 7, i, 0, i);
    }
    for (i = 0; i < 5; i++) {
        sampler_field("sampler.min", 8, i, 0, lods[i]);
        sampler_field("sampler.max", 9, i, 0, lods[i]);
    }
    for (i = 0; i < 8; i++) {
        for (k = 0; k < 6; k++) {
            reset();
            sampler(0, 0, 0, 0);
            samplers[0].flags = i;
            samplers[0].old.border = k;
            samplers[0].old.u = samplers[0].old.v = 3;
            samplers[0].old.max_lod = 0;
            one("sampler.flags", (i << 8) | k, 3);
        }
    }
    for (bits = 0, i = 0; i < 0x220; i++) {
        reset();
        sampler(i, 0, 0, 0);
        samplers[0].flags = 2;
        samplers[0].old.u = samplers[0].old.v = 3;
        samplers[0].old.max_lod = 0;
        if (taken(3)) {
            line("unnormalized.filter", i);
        }
    }
    for (i = 0; i < 6; i++) {
        for (k = 0; k < 6; k++) {
            reset();
            sampler(0, 0, 0, 0);
            samplers[0].flags = 2;
            samplers[0].old.u = i;
            samplers[0].old.v = k;
            samplers[0].old.max_lod = 0;
            one("unnormalized.address", (i << 8) | k, 3);
        }
    }
    for (i = 0; i < 4; i++) {
        reset();
        sampler(i == 3 ? 1 : 0, 0, 0, 0);
        samplers[0].flags = 2;
        samplers[0].old.u = samplers[0].old.v = 3;
        samplers[0].old.max_lod = i == 0 ? 0x3F800000u : 0;
        samplers[0].old.min_lod = i == 1 ? 0xBF800000u : 0;
        samplers[0].old.bias = i == 2 ? 0x3F800000u : 0;
        one("unnormalized.lod", i, 3);
    }
}

/* 登録の種類 `kind` (0..3 は範囲、4 は定数、5..7 は記述子、8 はサンプラー) を一つ足す。 */
static void bind(DWORD kind, DWORD reg, DWORD count, DWORD space, DWORD visibility) {
    if (kind < 4) {
        range(kind, count, reg, space, 0, MANY);
        table(range_count - 1, 1, visibility);
    } else if (kind == 4) {
        add(1, reg, space, 1, visibility);
    } else if (kind < 8) {
        add(kind - 3, reg, space, 0, visibility);
    } else {
        sampler(0, reg, space, visibility);
    }
}

static void overlaps(void) {
    static const DWORD spans[][2] = {{0, 1}, {1, 2}, {2, 1}, {3, MANY}, {MANY, 1}, {0, MANY}};
    DWORD a, b, bits;
    for (a = 0; a < 9; a++) {
        for (b = 0; b < 9; b++) {
            reset();
            bind(a, 3, 1, 2, 0);
            bind(b, 3, 1, 2, 5);
            one("overlap.kinds", (a << 8) | b, 2);
        }
    }
    for (a = 0; a < 8; a++) {
        for (b = 0, bits = 0; b < 8; b++) {
            reset();
            bind(4, 0, 1, 0, a);
            bind(5, 0, 1, 0, b);
            bits |= taken(2) << b;
        }
        put("overlap.visibility.");
        put_hex(a);
        field("=", bits);
        put("\r\n");
        reset();
        bind(4, 0, 1, 0, a);
        bind(5, 0, 1, 0, a);
        one("overlap.stage", a, 2);
    }
    for (a = 0; a < 6; a++) {
        for (b = 0; b < 6; b++) {
            reset();
            bind(0, spans[a][0], spans[a][1], 0, 0);
            bind(0, spans[b][0], spans[b][1], 0, 0);
            one("overlap.spans", (a << 8) | b, 2);
        }
    }
    reset();
    bind(0, 0, 1, 0, 0);
    bind(0, 0, 1, 1, 0);
    one("overlap.space", 0, 2);
    reset();
    range(0, 4, 0, 0, 0, MANY);
    range(1, 4, 0, 0, 0, MANY);
    range(0, 4, 3, 0, 0, MANY);
    table(0, 3, 1);
    one("overlap.inside", 0, 2);
    /* 三つのうち二つとぶつかるとき、どちらを知らせるか */
    reset();
    bind(0, 8, 2, 0, 5);
    bind(0, 0, 2, 0, 1);
    bind(0, 4, 2, 0, 0);
    bind(0, 0, 16, 0, 0);
    one("overlap.first", 0, 2);
    reset();
    bind(0, 0, 2, 0, 0);
    bind(0, 8, 2, 0, 5);
    bind(0, 0, 16, 0, 5);
    one("overlap.first", 1, 2);
    reset();
    bind(0, 8, 2, 0, 5);
    bind(0, 0, 2, 0, 0);
    bind(0, 0, 16, 0, 5);
    one("overlap.first", 2, 2);
    /* 全ての段の範囲が、段の決まった範囲の二つ (足す順と段の順を変えて) とぶつかるとき */
    for (a = 1; a < 8; a++) {
        for (b = 1; b < 8; b++) {
            reset();
            bind(0, 0, 2, 0, a);
            bind(0, 8, 2, 0, b);
            bind(0, 0, 16, 0, 0);
            one("overlap.which", (a << 8) | b, 2);
        }
    }
    /* 同じ段の三つとぶつかるとき: 足す順の全て */
    for (a = 0; a < 6; a++) {
        static const DWORD turns[6][3] = {{0, 4, 8}, {0, 8, 4}, {4, 0, 8}, {4, 8, 0}, {8, 0, 4}, {8, 4, 0}};
        for (b = 0; b < 2; b++) {
            DWORD k;
            reset();
            for (k = 0; k < 3; k++) {
                bind(0, turns[a][k], 2, 0, b == 0 ? 0 : 5);
            }
            bind(0, 0, 16, 0, 5);
            one("overlap.turn", (a << 8) | b, 2);
        }
    }
    reset();
    sampler(0, 0, 0, 0);
    sampler(0, 0, 0, 2);
    one("overlap.samplers", 0, 2);
    reset();
    add(1, 0, 0, 0, 0);
    add(9, 0, 0, 0, 9);
    one("warned.type", 0, 3);
    reset();
    add(1, 0, 0, 0, 0);
    sampler(0x54, 0, 0, 0);
    one("warned.sampler", 0, 3);
    reset();
    flags = 0x1000;
    add(1, 0, 0, 0, 0);
    one("warned.flags", 0, 3);
}

/* 符号の付け方で違って見える大きな値を知らせる文。 */
static void large(void) {
    static const DWORD values[] = {0x7FFFFFFF, 0x80000000u, MANY};
    DWORD i;
    for (i = 0; i < 3; i++) {
        sampler_field("large.anisotropy", 5, i, 0, values[i]);
        reset();
        add(values[i], 0, 0, 0, 0);
        one("large.type", i, 3);
        reset();
        add(1, 0, 0, 1, values[i]);
        both("large.visibility", i);
        reset();
        range(values[i], 1, 0, 0, 0, MANY);
        table(0, 1, 0);
        both("large.range", i);
        reset();
        range(0, values[i], 0x90000000u, 0, 0, MANY);
        table(0, 1, 0);
        both("large.registers", i);
    }
}

/* 検査の順: 二つの誤りのどちらを知らせるか。 */
static void orders(void) {
    reset();
    flags = 0x1000;
    add(9, 0, 0, 0, 9);
    one("order", 0, 2);
    reset();
    add(9, 0, 0, 0, 9);
    one("order", 1, 2);
    reset();
    sampler(0x54, 0, 0, 9);
    add(1, 0, 0, 1, 9);
    one("order", 2, 2);
    reset();
    add(1, 0, 0, 1, 0);
    add(1, 0, 0, 1, 0);
    add(1, 0, 0, 1, 9);
    one("order", 3, 2);
    reset();
    add(2, 0, 0, 6, 0);
    add(2, 0, 0, 1, 0);
    one("order", 4, 2);
    reset();
    range(0, 1, 0, 0, 6, MANY);
    range(9, 0, 0, 0, 0, MANY);
    table(0, 2, 0);
    one("order", 5, 2);
    reset();
    range(3, 0, 0, 0, 0, MANY);
    range(0, 0, 0, 0, 0, MANY);
    table(0, 2, 0);
    one("order", 6, 2);
    reset();
    range(0, 1, 0, 0, 0x10007, MANY);
    table(0, 1, 0);
    one("order", 7, 2);
    reset();
    sampler(0, 0, 0, 0);
    samplers[0].old.u = 0;
    samplers[0].old.bias = NAN_BITS;
    samplers[0].old.anisotropy = 17;
    one("order", 8, 2);
    reset();
    sampler(0x80, 0, 0, 0);
    samplers[0].old.comparison = 0;
    samplers[0].old.min_lod = samplers[0].old.max_lod = NAN_BITS;
    samplers[0].old.anisotropy = 17;
    one("order", 9, 2);
    reset();
    add(1, 0, 0, 0, 0);
    add(1, 0, 0, 0, 0);
    one("order", 10, 2);
    reset();
    add(1, 0, 0, 0, 0);
    add(1, 1, 0, 0, 0);
    one("order", 11, 2);
}

/* 表の検査・範囲の旗・登録の順と、正規化しない座標の検査の順。 */
static void more_orders(void) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        /* 0: 重なりの後に悪い旗、1: 悪い旗の後に重なり、2: 次の表の旗、3: 次の表の種類 */
        reset();
        range(0, 2, 0, 0, i == 1 ? 6 : 0, MANY);
        range(0, 2, 1, 0, 0, MANY);
        range(i == 3 ? 9 : 0, 1, 9, 0, i == 0 || i == 2 ? 6 : 0, MANY);
        table(0, i < 2 ? 3 : 2, 0);
        if (i >= 2) {
            table(2, 1, 0);
        }
        one("order.table", i, 2);
    }
    for (i = 0; i < 6; i++) {
        /* 0: 混ぜて 0 個、1: 混ぜて種類が悪い、2: 0 個でずれが付けられない、3: 付けられなくて登録も溢れる、
         * 4: 登録もずれも溢れる、5: 種類が悪くて 0 個 */
        reset();
        range(0, i == 2 || i == 3 ? MANY : 1, 0, 0, 0, MANY);
        range(i == 0 ? 3 : (i == 1 || i == 5 ? 9 : 1), i == 0 || i == 2 || i == 5 ? 0 : (i == 1 ? 1 : 2), i >= 3 ? MANY : 0, 0, 0, i == 4 ? MANY - 1 : MANY);
        if (i == 1) {
            ranges[0].type = 3;
        }
        table(0, 2, 0);
        one("order.range", i, 2);
    }
    for (i = 0; i < 64; i++) {
        /* 誤りのビット: 1 フィルター、2 LOD、4 U、8 V、16 枠の色、32 登録の重なり */
        reset();
        if (i & 32) {
            sampler(0, 0, 0, 0);
        }
        sampler(i & 1 ? 1 : 0, 0, 0, 0);
        samplers[sampler_count - 1].flags = 3;
        samplers[sampler_count - 1].old.u = i & 4 ? 1 : 3;
        samplers[sampler_count - 1].old.v = i & 8 ? 1 : 3;
        samplers[sampler_count - 1].old.max_lod = i & 2 ? LOD_MOST : 0;
        samplers[sampler_count - 1].old.border = i & 16 ? 1 : 3;
        one("order.unnormalized", i, 3);
    }
    /* 局所の署名: 段と種類・記述子の旗の順 */
    for (i = 0; i < 4; i++) {
        reset();
        flags = 0x80;
        add(i == 0 ? 9 : (i == 1 ? 2 : 0), 0, 0, i == 1 ? 6 : 0, i == 3 ? 8 : 5);
        one("order.local", i, 3);
    }
    /* 負の 0 と、とても小さい LOD */
    for (i = 0; i < 6; i++) {
        reset();
        sampler(0, 0, 0, 0);
        samplers[0].flags = 2;
        samplers[0].old.u = samplers[0].old.v = 3;
        samplers[0].old.max_lod = 0;
        ((DWORD *)samplers)[i % 3 == 0 ? 4 : 7 + i % 3] = i < 3 ? 0x80000000u : 1;
        one("unnormalized.zero", i, 3);
    }
}

static void versions(void) {
    static const DWORD tried[] = {0, 1, 2, 3, 4, MANY};
    ROOT root = {0, NULL, 0, NULL, 1};
    VERSIONED desc;
    void *blob, *error;
    HRESULT hr;
    DWORD i;
    desc.root = root;
    for (i = 0; i < 6; i++) {
        blob = error = UNSET;
        desc.version = tried[i];
        hr = D3D12SerializeVersionedRootSignature(&desc, &blob, &error);
        put("version.");
        put_hex(i);
        put("=");
        report(hr, blob, error);
        blob = error = UNSET;
        hr = D3D12SerializeRootSignature(&root, tried[i], &blob, &error);
        put("version.old.");
        put_hex(i);
        put("=");
        report(hr, blob, error);
    }
    desc.version = 2;
    for (i = 0; i < 8; i++) {
        blob = error = UNSET;
        desc.root.flags = i & 4 ? 0x1000 : 1;
        SetLastError(1234);
        hr = D3D12SerializeVersionedRootSignature((i & 3) == 3 ? NULL : &desc, i & 1 ? NULL : &blob, i & 2 ? NULL : &error);
        put("null.");
        put_hex(i);
        field(".last=", GetLastError());
        put(" ");
        report(hr, blob, error);
    }
    blob = error = UNSET;
    hr = D3D12SerializeVersionedRootSignature(NULL, &blob, &error);
    put("null.desc=");
    report(hr, blob, error);
    blob = error = UNSET;
    hr = D3D12SerializeRootSignature(NULL, 1, &blob, &error);
    put("null.old=");
    report(hr, blob, error);
    blob = error = UNSET;
    hr = D3D12SerializeRootSignature(&root, 1, NULL, &error);
    put("null.old.blob=");
    report(hr, blob, error);
    for (i = 0; i < 4; i++) {
        blob = error = UNSET;
        hr = D3D12SerializeRootSignature(i == 0 ? NULL : &root, 2, i == 1 ? NULL : &blob, i == 2 ? NULL : &error);
        put("null.old.version.");
        put_hex(i);
        put("=");
        report(hr, blob, error);
    }
    desc.root = root;
    desc.root.parameters = 0;
    desc.root.parameter = (const void *)16;
    blob = error = UNSET;
    hr = D3D12SerializeVersionedRootSignature(&desc, &blob, &error);
    put("null.unused=");
    report(hr, blob, error);
}

static void whole(void) {
    DWORD version;
    reset();
    flags = 0x1D;
    range(0, 3, 1, 2, 4, MANY);
    range(1, MANY, 7, 0, 1, 9);
    range(3, 2, 5, 6, 1, 0);
    add(1, 9, 8, 4, 5);
    table(0, 2, 0);
    add(3, 40, 1, 8, 1);
    table(2, 1, 5);
    table(0, 0, 4);
    sampler(0x15, 60, 7, 5);
    sampler(0xD5, 61, 7, 0);
    samplers[1].flags = 1;
    samplers[1].old.border = 3;
    for (version = 0; version <= 3; version++) {
        dump("whole", version);
        one("whole", 0, version);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    versions();
    whole();
    root_flags();
    kinds();
    constants();
    descriptors();
    tables();
    static_samplers();
    overlaps();
    orders();
    more_orders();
    large();
    ExitProcess(42);
}
