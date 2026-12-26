/*
 * 署名の付いたファイルを開いた HCRYPTMSG から CryptMsgGetParam で読める値。署名者の数と、署名者の情報 (CMSG_SIGNER_INFO) の欄と、
 * 中身の種類を出す。番地は出さない。
 */
#include "signed.h"

IMPORT BOOL WINAPI CryptMsgGetParam(HANDLE msg, DWORD kind, DWORD index, void *data, DWORD *size);

typedef struct {
    char *oid;
    BLOB parameters;
} ALGORITHM;
typedef struct {
    char *oid;
    DWORD count;
    BLOB *values;
} ATTRIBUTE;
typedef struct {
    DWORD count;
    ATTRIBUTE *items;
} ATTRIBUTES;
typedef struct {
    DWORD version;
    BLOB issuer;
    BLOB serial;
    ALGORITHM hash;
    ALGORITHM encryption;
    BLOB signature;
    ATTRIBUTES signed_attributes;
    ATTRIBUTES unsigned_attributes;
} SIGNER;

static unsigned char buffer[4096];

static void bytes(const char *name, const BLOB *blob) {
    static const char DIGITS[] = "0123456789abcdef";
    put(name);
    put("=");
    for (DWORD i = 0; i < blob->size; i++) {
        char pair[3] = {DIGITS[blob->data[i] >> 4], DIGITS[blob->data[i] & 15], 0};
        put(pair);
    }
    put("\r\n");
}

static void text(const char *name, const char *value) {
    put(name);
    put("=");
    put(value);
    put("\r\n");
}

static void attributes(const char *name, const ATTRIBUTES *list) {
    line(name, list->count);
    for (DWORD i = 0; i < list->count; i++) {
        text(" oid", list->items[i].oid);
        for (DWORD v = 0; v < list->items[i].count; v++) {
            bytes(" value", &list->items[i].values[v]);
        }
    }
}

/* 大きさを尋ね、読み、短い領域での答えを出す。読めたときだけ TRUE。 */
static BOOL param(HANDLE msg, const char *name, DWORD kind, DWORD index) {
    DWORD size = 0;
    put(name);
    put("\r\n");
    SetLastError(0x55u);
    BOOL ok = CryptMsgGetParam(msg, kind, index, NULL, &size);
    line(" query", (DWORD)ok);
    if (!ok) {
        line(" error", GetLastError());
        return 0;
    }
    line(" size", size);
    DWORD small = size - 1;
    SetLastError(0x55u);
    ok = CryptMsgGetParam(msg, kind, index, buffer, &small);
    line(" short", (DWORD)ok);
    line(" short_error", GetLastError());
    line(" short_size", small);
    size = sizeof buffer;
    ok = CryptMsgGetParam(msg, kind, index, buffer, &size);
    line(" read", (DWORD)ok);
    line(" read_size", size);
    return ok;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    write_file("signed.exe", SIGNED, sizeof SIGNED);
    QUERIED found;
    if (query(L"signed.exe", &found)) {
        if (param(found.msg, "type", 1u, 0)) {
            line(" value", *(DWORD *)buffer);
        }
        if (param(found.msg, "content", 2u, 0)) {
            BLOB content = {0, buffer};
            content.size = *buffer == 0x30 ? (DWORD)buffer[1] + 2u : 0u;
            bytes(" head", &content);
        }
        if (param(found.msg, "inner_type", 4u, 0)) {
            text(" value", (const char *)buffer);
        }
        if (param(found.msg, "signer_count", 5u, 0)) {
            line(" value", *(DWORD *)buffer);
        }
        if (param(found.msg, "signer", 6u, 0)) {
            const SIGNER *signer = (const SIGNER *)buffer;
            line(" version", signer->version);
            bytes(" issuer", &signer->issuer);
            bytes(" serial", &signer->serial);
            text(" hash", signer->hash.oid);
            bytes(" hash_parameters", &signer->hash.parameters);
            text(" encryption", signer->encryption.oid);
            bytes(" encryption_parameters", &signer->encryption.parameters);
            line(" signature_size", signer->signature.size);
            bytes(" signature_head", &(BLOB){8, signer->signature.data});
            attributes(" signed", &signer->signed_attributes);
            attributes(" unsigned", &signer->unsigned_attributes);
        }
        param(found.msg, "signer_1", 6u, 1);
        if (param(found.msg, "cert_count", 11u, 0)) {
            line(" value", *(DWORD *)buffer);
        }
        param(found.msg, "unknown", 0x1234u, 0);
        CryptMsgClose(found.msg);
        CertCloseStore(found.store, 0);
    }
    DeleteFileA("signed.exe");
    ExitProcess(42);
}
