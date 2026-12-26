#include "out.h"

/* GetLogicalProcessorInformationEx の項目の形。数と大きさは機械で違うので、項目の種類ごとに最初の項目の欄と、並びの順だけを書く。 */

IMPORT BOOL WINAPI GetLogicalProcessorInformationEx(DWORD relationship, void *buffer, DWORD *length);

static unsigned char records[16384];

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static DWORD word(const unsigned char *at) {
    return at[0] | (DWORD)at[1] << 8;
}

static DWORD dword(const unsigned char *at) {
    return word(at) | word(at + 2) << 16;
}

static DWORD zero(const unsigned char *at, DWORD from, DWORD to) {
    DWORD i, all = 1;
    for (i = from; i < to; i++) {
        all &= at[i] == 0;
    }
    return all;
}

/* 一つの項目の欄。GROUP_AFFINITY はマスク (ポインタの大きさ)・グループ・予約 6 バイト。 */
#define MASK ((DWORD)sizeof(void *))

static void shape(const unsigned char *at) {
    DWORD relation = dword(at), size = dword(at + 4);
    line("    relation", relation);
    line("    size", size);
    switch (relation) {
    case 0:
    case 3:
    case 5:
    case 7:
        line("    flags", at[8]);
        line("    efficiency", at[9]);
        line("    reserved", zero(at, 10, 30));
        line("    groups", word(at + 30));
        line("    mask", dword(at + 32) != 0);
        line("    group", word(at + 32 + MASK));
        line("    group.reserved", zero(at, 34 + MASK, 40 + MASK));
        break;
    case 1:
    case 6:
        line("    node", dword(at + 8));
        line("    reserved", zero(at, 12, 30));
        line("    groups", word(at + 30));
        line("    mask", dword(at + 32) != 0);
        line("    group", word(at + 32 + MASK));
        line("    group.reserved", zero(at, 34 + MASK, 40 + MASK));
        break;
    case 2:
        line("    level", at[8]);
        line("    ways", at[9] != 0);
        line("    line", word(at + 10));
        line("    cache.size", dword(at + 12) != 0);
        line("    type", dword(at + 16));
        line("    reserved", zero(at, 20, 38));
        line("    groups", word(at + 38));
        line("    mask", dword(at + 40) != 0);
        line("    group", word(at + 40 + MASK));
        line("    group.reserved", zero(at, 42 + MASK, 48 + MASK));
        break;
    case 4:
        line("    maximum", word(at + 8));
        line("    active", word(at + 10));
        line("    reserved", zero(at, 12, 32));
        line("    processors.maximum", at[32] != 0);
        line("    processors.active", at[33] != 0);
        line("    info.reserved", zero(at, 34, 72));
        line("    active.mask", dword(at + 72) != 0);
        break;
    default:
        break;
    }
}

static void walk(DWORD length) {
    DWORD at = 0, seen = 0, previous = 0xFFFFFFFFu;
    while (at < length) {
        DWORD relation = dword(records + at), size = dword(records + at + 4);
        if (size < 8) {
            line("  broken", size);
            return;
        }
        if (relation != previous) {
            line("  run", relation);
            previous = relation;
        }
        if (relation < 32 && !(seen >> relation & 1)) {
            seen |= 1u << relation;
            shape(records + at);
        }
        at += size;
    }
    line("  ends", at == length);
}

static void ask(DWORD relationship) {
    DWORD need = 0, length, i;
    BOOL value;
    line("ask", relationship);
    SetLastError(1234u);
    value = GetLogicalProcessorInformationEx(relationship, NULL, &need);
    result("  query", (DWORD)value);
    line("  any", need != 0);
    if (need == 0 || need > sizeof records) {
        return;
    }
    length = need - 1;
    records[0] = 0xCC;
    SetLastError(1234u);
    value = GetLogicalProcessorInformationEx(relationship, records, &length);
    result("  short", (DWORD)value);
    line("  need", length == need);
    line("  untouched", records[0]);
    length = sizeof records;
    for (i = 0; i < sizeof records; i++) {
        records[i] = 0xCC;
    }
    SetLastError(1234u);
    value = GetLogicalProcessorInformationEx(relationship, records, &length);
    result("  whole", (DWORD)value);
    line("  length", length == need);
    line("  after", records[need]);
    walk(length);
}

/* 測るためだけ: 全ての項目の種類・水準・長さと、予約のバイトと、短い入れ物に書かれた長さ。 */
static void probe(DWORD relationship) {
    DWORD need = 0, length, at, i, changed = 0;
    GetLogicalProcessorInformationEx(relationship, NULL, &need);
    if (need == 0 || need > sizeof records) {
        return;
    }
    line("probe", relationship);
    line("  need", need);
    length = need - 1;
    for (i = 0; i < sizeof records; i++) {
        records[i] = 0xCC;
    }
    GetLogicalProcessorInformationEx(relationship, records, &length);
    for (i = 0; i < sizeof records; i++) {
        if (records[i] != 0xCC) {
            changed = i + 1;
        }
    }
    line("  changed", changed);
    length = sizeof records;
    for (i = 0; i < sizeof records; i++) {
        records[i] = 0xCC;
    }
    GetLogicalProcessorInformationEx(relationship, records, &length);
    for (at = 0; at < length; at += dword(records + at + 4)) {
        DWORD relation = dword(records + at), size = dword(records + at + 4);
        put("  record ");
        put_hex(relation);
        put(" ");
        put_hex(size);
        put(" ");
        for (i = 8; i < size; i += 4) {
            put_hex(dword(records + at + i));
            put(",");
        }
        put("\r\n");
        if (size < 8) {
            return;
        }
    }
}

void entry(void) {
    static const DWORD kinds[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0x100, 0xFFFF};
    DWORD i, length;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lpix: start\r\n");
    for (i = 0; i < 12; i++) {
        ask(kinds[i]);
    }
    SetLastError(1234u);
    result("null.length", (DWORD)GetLogicalProcessorInformationEx(0, records, NULL));
    length = sizeof records;
    SetLastError(1234u);
    result("null.buffer", (DWORD)GetLogicalProcessorInformationEx(0, NULL, &length));
    line("  need", length != sizeof records);
    probe(0xFFFF);
    probe(0);
    probe(2);
    put("lpix: end\r\n");
    ExitProcess(42);
}
