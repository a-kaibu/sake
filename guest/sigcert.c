/*
 * 署名の付いたファイルの証明書の入れ物から、署名者の証明書を発行者と通し番号で探し、名前と指紋を読む。証明書を順に列挙した
 * ときの名前も出す。番地は出さない。
 */
#include "signed.h"
#include "sigcert_names.h"

typedef struct {
    DWORD encoding;
    unsigned char *encoded;
    DWORD encoded_size;
    void *info;
    HANDLE store;
} CONTEXT;
/* CERT_INFO の初めの欄。 */
typedef struct {
    DWORD version;
    BLOB serial;
    char *algorithm;
    BLOB parameters;
    BLOB issuer;
    DWORD not_before[2];
    DWORD not_after[2];
    BLOB subject;
} INFO;

/* CMSG_SIGNER_INFO の初めの欄。 */
typedef struct {
    DWORD version;
    BLOB issuer;
    BLOB serial;
} SIGNED_BY;

IMPORT BOOL WINAPI CryptMsgGetParam(HANDLE msg, DWORD kind, DWORD index, void *data, DWORD *size);
IMPORT const CONTEXT *WINAPI CertFindCertificateInStore(HANDLE store, DWORD encoding, DWORD flags, DWORD kind, const void *wanted,
                                                        const CONTEXT *previous);
IMPORT const CONTEXT *WINAPI CertEnumCertificatesInStore(HANDLE store, const CONTEXT *previous);
IMPORT BOOL WINAPI CertFreeCertificateContext(const CONTEXT *context);
IMPORT DWORD WINAPI CertGetNameStringW(const CONTEXT *context, DWORD type, DWORD flags, const void *type_parameter, WCHAR16 *name,
                                       DWORD length);
IMPORT BOOL WINAPI CertGetCertificateContextProperty(const CONTEXT *context, DWORD property, void *data, DWORD *size);
IMPORT DWORD WINAPI CertNameToStrW(DWORD encoding, const BLOB *name, DWORD type, WCHAR16 *text, DWORD length);

static unsigned char buffer[4096];
static WCHAR16 wide[512];
static char narrow[512];

static void put_wide(const char *name, DWORD length) {
    DWORD i = 0;
    for (; i + 1 < length && i + 1 < sizeof narrow; i++) {
        narrow[i] = wide[i] == 13 ? '\\' : wide[i] == 10 ? 'n' : (char)wide[i];
    }
    narrow[i] = 0;
    put(name);
    put("=");
    put(narrow);
    put("\r\n");
}

static void hex(const char *name, const unsigned char *data, DWORD size) {
    static const char DIGITS[] = "0123456789abcdef";
    put(name);
    put("=");
    for (DWORD i = 0; i < size; i++) {
        char pair[3] = {DIGITS[data[i] >> 4], DIGITS[data[i] & 15], 0};
        put(pair);
    }
    put("\r\n");
}

static void named(const CONTEXT *context, const char *what, DWORD type, DWORD flags, const void *parameter) {
    line(what, CertGetNameStringW(context, type, flags, parameter, NULL, 0));
    DWORD length = CertGetNameStringW(context, type, flags, parameter, wide, 512);
    line(" length", length);
    put_wide(" text", length);
    DWORD small = CertGetNameStringW(context, type, flags, parameter, wide, 4);
    line(" small", small);
    put_wide(" small_text", small);
}

static void name_text(const BLOB *name, const char *what, DWORD type) {
    line(what, CertNameToStrW(1u, name, type, NULL, 0));
    DWORD length = CertNameToStrW(1u, name, type, wide, 512);
    line(" length", length);
    put_wide(" text", length);
    DWORD small = CertNameToStrW(1u, name, type, wide, 6);
    line(" small", small);
    put_wide(" small_text", small);
}

static void property(const CONTEXT *context, const char *name, DWORD id) {
    DWORD size = 0;
    put(name);
    put("\r\n");
    SetLastError(0x55u);
    BOOL ok = CertGetCertificateContextProperty(context, id, NULL, &size);
    line(" query", (DWORD)ok);
    if (!ok) {
        line(" error", GetLastError());
        return;
    }
    line(" size", size);
    DWORD small = 1;
    SetLastError(0x55u);
    ok = CertGetCertificateContextProperty(context, id, buffer, &small);
    line(" short", (DWORD)ok);
    line(" short_error", GetLastError());
    line(" short_size", small);
    size = sizeof buffer;
    ok = CertGetCertificateContextProperty(context, id, buffer, &size);
    hex(" value", buffer, ok ? size : 0);
}

static void describe(const CONTEXT *context) {
    const INFO *info = (const INFO *)context->info;
    line(" encoding", context->encoding);
    line(" encoded_size", context->encoded_size);
    line(" version", info->version);
    hex(" serial", info->serial.data, info->serial.size);
    put(" algorithm=");
    put(info->algorithm);
    put("\r\n");
    line(" not_before_low", info->not_before[0]);
    line(" not_before_high", info->not_before[1]);
    name_text(&info->subject, " x500", 3u);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    write_file("signed.exe", SIGNED, sizeof SIGNED);
    QUERIED found;
    if (query(L"signed.exe", &found)) {
        static unsigned char signer[4096];
        DWORD signer_size = sizeof signer;
        CryptMsgGetParam(found.msg, 6u, 0, signer, &signer_size);
        /* CMSG_SIGNER_INFO は dwVersion, Issuer, SerialNumber で始まる。 */
        INFO wanted = {0};
        wanted.issuer = ((const SIGNED_BY *)signer)->issuer;
        wanted.serial = ((const SIGNED_BY *)signer)->serial;
        SetLastError(0x55u);
        const CONTEXT *context = CertFindCertificateInStore(found.store, found.encoding, 0, 0xb0000u, &wanted, NULL);
        line("found", context != NULL);
        if (context != NULL) {
            describe(context);
            named(context, "simple", 4u, 0, NULL);
            named(context, "simple_issuer", 4u, 1u, NULL);
            named(context, "friendly", 5u, 0, NULL);
            named(context, "email", 1u, 0, NULL);
            named(context, "attribute_cn", 3u, 0, "2.5.4.3");
            named(context, "attribute_ou", 3u, 0, "2.5.4.11");
            named(context, "attribute_absent", 3u, 0, "2.5.4.12");
            DWORD x500 = 3u;
            named(context, "rdn", 2u, 0, &x500);
            const INFO *info = (const INFO *)context->info;
            name_text(&info->subject, "simple_name", 1u);
            name_text(&info->subject, "oid_name", 2u);
            for (DWORD room = 1; room <= 20; room++) {
                DWORD small = CertNameToStrW(1u, &info->subject, 2u, wide, room);
                line("oid_room", small);
                put_wide(" text", small);
                small = CertNameToStrW(1u, &info->subject, 3u | 0x02000000u, wide, room);
                line("reverse_room", small);
                put_wide(" text", small);
            }
            name_text(&info->subject, "semicolon", 0x40000003u);
            name_text(&info->subject, "crlf", 0x08000003u);
            name_text(&info->subject, "reverse", 0x02000003u);
            name_text(&info->issuer, "issuer_x500", 3u);
            property(context, "sha1", 3u);
            property(context, "md5", 4u);
            property(context, "sha256", 107u);
            property(context, "key_id", 20u);
            property(context, "absent", 11u);
            const CONTEXT *next = CertFindCertificateInStore(found.store, found.encoding, 0, 0xb0000u, &wanted, context);
            line("again", next != NULL);
            line("again_error", GetLastError());
        }
        wanted.serial.size = 1;
        SetLastError(0x55u);
        context = CertFindCertificateInStore(found.store, found.encoding, 0, 0xb0000u, &wanted, NULL);
        line("other_serial", context != NULL);
        line("other_serial_error", GetLastError());
        DWORD count = 0;
        context = NULL;
        while ((context = CertEnumCertificatesInStore(found.store, context)) != NULL) {
            count++;
            line("certificate", count);
            named(context, " simple", 4u, 0, NULL);
        }
        line("enum_error", GetLastError());
        line("count", count);
        line("free", (DWORD)CertFreeCertificateContext(CertEnumCertificatesInStore(found.store, NULL)));
        line("free_null", (DWORD)CertFreeCertificateContext(NULL));
        CryptMsgClose(found.msg);
        CertCloseStore(found.store, 0);
    }
    DeleteFileA("signed.exe");
    write_file("chained.exe", CHAINED, sizeof CHAINED);
    if (query(L"chained.exe", &found)) {
        const CONTEXT *context = NULL;
        DWORD count = 0;
        while ((context = CertEnumCertificatesInStore(found.store, context)) != NULL) {
            count++;
            line("chain", count);
            named(context, " simple", 4u, 0, NULL);
        }
        line("chain_count", count);
        CryptMsgClose(found.msg);
        CertCloseStore(found.store, 0);
    }
    DeleteFileA("chained.exe");
    BLOB quoted = {sizeof QUOTED, QUOTED};
    name_text(&quoted, "quoted_x500", 3u);
    name_text(&quoted, "quoted_simple", 1u);
    BLOB keys = {sizeof KEYS, KEYS};
    name_text(&keys, "keys_x500", 3u);
    /* 途中で入り切らなくなる見出し: 名前の見出し (STREET) と番号の見出し (OID.2.5.4.15)。 */
    DWORD cut_name = CertNameToStrW(1u, &keys, 3u, wide, 9u);
    line("cut_name", cut_name);
    put_wide(" text", cut_name);
    DWORD cut_number = CertNameToStrW(1u, &keys, 3u, wide, 71u);
    line("cut_number", cut_number);
    put_wide(" text", cut_number);
    ExitProcess(42);
}
