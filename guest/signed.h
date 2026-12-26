/* 署名の付いたファイルを作り、CryptQueryObject で開くところまで。crypt32 の署名を読むゲストが共通で使う。 */
#ifndef SAKE_GUEST_SIGNED_H
#define SAKE_GUEST_SIGNED_H

#include "out.h"
#include "signed_data.h"

typedef unsigned short WCHAR16;
typedef struct {
    DWORD size;
    unsigned char *data;
} BLOB;

IMPORT BOOL WINAPI CryptQueryObject(DWORD kind, const void *object, DWORD content, DWORD format, DWORD flags, DWORD *encoding,
                                    DWORD *content_type, DWORD *format_type, HANDLE *store, HANDLE *msg, const void **context);
IMPORT BOOL WINAPI CryptMsgClose(HANDLE msg);
IMPORT BOOL WINAPI CertCloseStore(HANDLE store, DWORD flags);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT void WINAPI SetLastError(DWORD error);

/* CERT_QUERY_OBJECT_FILE。 */
#define QUERY_FILE 1u
/* CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED。 */
#define QUERY_EMBEDDED 0x400u
/* CERT_QUERY_FORMAT_FLAG_BINARY。 */
#define QUERY_BINARY 2u

static inline void write_file(const char *name, const unsigned char *data, DWORD size) {
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2u, 0x80u, NULL);
    DWORD written = 0;
    WriteFile(file, data, size, &written, NULL);
    CloseHandle(file);
}

typedef struct {
    DWORD encoding;
    DWORD content;
    DWORD format;
    HANDLE store;
    HANDLE msg;
} QUERIED;

static inline BOOL query(const WCHAR16 *name, QUERIED *found) {
    return CryptQueryObject(QUERY_FILE, name, QUERY_EMBEDDED, QUERY_BINARY, 0, &found->encoding, &found->content, &found->format,
                            &found->store, &found->msg, NULL);
}

#endif
