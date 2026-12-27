/*
 * 触れない番地を渡した advapi32 の SID・ACL・セキュリティ記述子の関数と、kernel32 のアトムの関数の縦断シナリオ。
 *
 * 例外になるか (その番地と、読みか書きか)、エラーを返すかを、関数の番地の引数ごとに書く。
 */
#include "sehseen.h"

#define MARK 1234u
#define BAD 0x1000u

typedef DWORD(WINAPI *One)(DWORD);
typedef DWORD(WINAPI *Two)(DWORD, DWORD);
typedef DWORD(WINAPI *Three)(DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Four)(DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Five)(DWORD, DWORD, DWORD, DWORD, DWORD);

IMPORT DWORD WINAPI InitializeSid(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI IsValidSid(DWORD);
IMPORT DWORD WINAPI GetLengthSid(DWORD);
IMPORT DWORD WINAPI CopySid(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI EqualSid(DWORD, DWORD);
IMPORT DWORD WINAPI GetSidIdentifierAuthority(DWORD);
IMPORT DWORD WINAPI GetSidSubAuthority(DWORD, DWORD);
IMPORT DWORD WINAPI GetSidSubAuthorityCount(DWORD);
IMPORT DWORD WINAPI ConvertSidToStringSidA(DWORD, DWORD);
IMPORT DWORD WINAPI ConvertStringSidToSidA(DWORD, DWORD);
IMPORT DWORD WINAPI ConvertStringSidToSidW(DWORD, DWORD);
IMPORT DWORD WINAPI IsWellKnownSid(DWORD, DWORD);
IMPORT DWORD WINAPI CreateWellKnownSid(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI InitializeAcl(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI IsValidAcl(DWORD);
IMPORT DWORD WINAPI AddAccessAllowedAce(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI AddAccessDeniedAce(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI AddAccessAllowedAceEx(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI AddAccessDeniedAceEx(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI AddAce(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetAce(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetAclInformation(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI InitializeSecurityDescriptor(DWORD, DWORD);
IMPORT DWORD WINAPI IsValidSecurityDescriptor(DWORD);
IMPORT DWORD WINAPI GetSecurityDescriptorLength(DWORD);
IMPORT DWORD WINAPI GetSecurityDescriptorControl(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetSecurityDescriptorOwner(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI SetSecurityDescriptorOwner(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetSecurityDescriptorGroup(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI SetSecurityDescriptorGroup(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetSecurityDescriptorDacl(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI SetSecurityDescriptorDacl(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI SetSecurityDescriptorSacl(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredMarshalCredentialA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredMarshalCredentialW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredUnmarshalCredentialA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredUnmarshalCredentialW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredIsMarshaledCredentialA(DWORD);
IMPORT DWORD WINAPI CredIsMarshaledCredentialW(DWORD);
IMPORT DWORD WINAPI CredGetSessionTypes(DWORD, DWORD);
IMPORT DWORD WINAPI CredFree(DWORD);
IMPORT DWORD WINAPI CredWriteA(DWORD, DWORD);
IMPORT DWORD WINAPI CredWriteW(DWORD, DWORD);
IMPORT DWORD WINAPI CredReadA(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredReadW(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredDeleteA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredDeleteW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredEnumerateA(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredEnumerateW(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredReadDomainCredentialsA(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CredReadDomainCredentialsW(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI AddAtomA(DWORD);
IMPORT DWORD WINAPI VerLanguageNameA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI VerLanguageNameW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI FindAtomA(DWORD);
IMPORT DWORD WINAPI GetAtomNameA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI AddAtomW(DWORD);
IMPORT DWORD WINAPI FindAtomW(DWORD);
IMPORT DWORD WINAPI GetAtomNameW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GlobalAddAtomA(DWORD);
IMPORT DWORD WINAPI GlobalFindAtomA(DWORD);
IMPORT DWORD WINAPI GlobalGetAtomNameA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GlobalAddAtomW(DWORD);
IMPORT DWORD WINAPI GlobalFindAtomW(DWORD);
IMPORT DWORD WINAPI GlobalGetAtomNameW(DWORD, DWORD, DWORD);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR);
IMPORT BOOL WINAPI VirtualProtect(LPVOID, DWORD, DWORD, DWORD *);
IMPORT DWORD WINAPI GetFileAttributesExA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetFileAttributesExW(DWORD, DWORD, DWORD);
IMPORT HANDLE WINAPI FindFirstChangeNotificationW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI MakeSureDirectoryPathExists(DWORD);
IMPORT DWORD WINAPI SearchTreeForFile(DWORD, DWORD, DWORD);

/* 一つの呼び出し。引数の USERS から SIZE までは下の表の番地に読み替える。 */
typedef struct {
    const char *name;
    const void *function;
    DWORD count;
    DWORD arguments[5];
} Case;

#define PLACE 0xF0000000u
#define USERS (PLACE + 0)
#define AUTHORITY (PLACE + 1)
#define ACL (PLACE + 2)
#define DESCRIPTOR (PLACE + 3)
#define ROOM (PLACE + 4)
#define LIST (PLACE + 5)
#define SIZE (PLACE + 6)
/* 整数のアトムと区別のつく、利用者のプログラムの触れない番地。 */
#define KERNEL (PLACE + 7)
/* 呼ぶたびに見張り (PAGE_GUARD) を付け直すページ。 */
#define GUARDED (PLACE + 8)
/* 無いディレクトリの名前。 */
#define NOWHERE (PLACE + 9)
/* 利用者の名前を直した資格情報の名前 (ANSI と UTF-16)。 */
#define MARSHALED (PLACE + 10)
#define MARSHALEDW (PLACE + 11)
/* 資格情報の構造体 (正しいものと、中の番地の一つが触れないもの) と、その名前と、TARGET_INFORMATION。 */
#define CRED (PLACE + 12)
#define CRED_TARGET (PLACE + 13)
#define CRED_BLOB (PLACE + 14)
#define CRED_ATTRIBUTES (PLACE + 15)
#define CRED_COMMENT (PLACE + 16)
#define CRED_NAME (PLACE + 17)
#define CRED_NAMEA (PLACE + 18)
#define INFO_TARGET (PLACE + 19)

static DWORD users[4] = {0x0201u, 0x05000000u, 32, 545};
static DWORD authority[2];
static DWORD acl[32];
static DWORD descriptor[5];
static DWORD room[32];
static DWORD list[6] = {0x00180000u, 1, 0x0201u, 0x05000000u, 32, 545};
static DWORD size;
static DWORD credential[13];
static DWORD credential_target[13];
static DWORD credential_blob[13];
static DWORD credential_attributes[13];
static DWORD credential_comment[13];
static DWORD info_target[10] = {BAD};
static DWORD *PLACES[] = {users, authority, acl, descriptor, room, list, &size, (DWORD *)0xFFFF0000u, NULL, (DWORD *)"tfnowhere", (DWORD *)"@@CCAAAAA0BA", (DWORD *)L"@@CCAAAAA0BA", credential, credential_target, credential_blob, credential_attributes, credential_comment,
    (DWORD *)L"sake-test:rawptr", (DWORD *)"sake-test:rawptr", info_target};

static const Case CASES[] = {
    {"InitializeSid.sid", InitializeSid, 3, {BAD, AUTHORITY, 1}},
    {"InitializeSid.authority", InitializeSid, 3, {ROOM, BAD, 1}},
    {"IsValidSid.sid", IsValidSid, 1, {BAD}},
    {"GetLengthSid.sid", GetLengthSid, 1, {BAD}},
    {"CopySid.to", CopySid, 3, {64, BAD, USERS}},
    {"CopySid.from", CopySid, 3, {64, ROOM, BAD}},
    {"EqualSid.one", EqualSid, 2, {BAD, USERS}},
    {"EqualSid.two", EqualSid, 2, {USERS, BAD}},
    {"GetSidIdentifierAuthority.sid", GetSidIdentifierAuthority, 1, {BAD}},
    {"GetSidSubAuthority.sid", GetSidSubAuthority, 2, {BAD, 0}},
    {"GetSidSubAuthorityCount.sid", GetSidSubAuthorityCount, 1, {BAD}},
    {"ConvertSidToStringSidA.sid", ConvertSidToStringSidA, 2, {BAD, ROOM}},
    {"ConvertStringSidToSidA.text", ConvertStringSidToSidA, 2, {BAD, ROOM}},
    {"ConvertStringSidToSidW.text", ConvertStringSidToSidW, 2, {BAD, ROOM}},
    {"IsWellKnownSid.sid", IsWellKnownSid, 2, {BAD, 26}},
    {"CreateWellKnownSid.domain", CreateWellKnownSid, 4, {38, BAD, ROOM, SIZE}},
    {"CreateWellKnownSid.sid", CreateWellKnownSid, 4, {26, 0, BAD, SIZE}},
    {"CreateWellKnownSid.size", CreateWellKnownSid, 4, {26, 0, ROOM, BAD}},
    {"InitializeAcl.acl", InitializeAcl, 3, {BAD, 64, 2}},
    {"IsValidAcl.acl", IsValidAcl, 1, {BAD}},
    {"AddAccessAllowedAce.acl", AddAccessAllowedAce, 4, {BAD, 2, 1, USERS}},
    {"AddAccessAllowedAce.sid", AddAccessAllowedAce, 4, {ACL, 2, 1, BAD}},
    {"AddAccessAllowedAce.acl.bad_revision", AddAccessAllowedAce, 4, {BAD, 5, 1, USERS}},
    {"AddAccessAllowedAce.acl.bad_sid", AddAccessAllowedAce, 4, {BAD, 2, 1, 0}},
    {"AddAccessDeniedAce.acl", AddAccessDeniedAce, 4, {BAD, 2, 1, USERS}},
    {"AddAccessDeniedAce.sid", AddAccessDeniedAce, 4, {ACL, 2, 1, BAD}},
    {"AddAccessDeniedAce.acl.bad_revision", AddAccessDeniedAce, 4, {BAD, 5, 1, USERS}},
    {"AddAccessDeniedAce.acl.bad_sid", AddAccessDeniedAce, 4, {BAD, 2, 1, 0}},
    {"AddAccessAllowedAceEx.acl", AddAccessAllowedAceEx, 5, {BAD, 2, 0, 1, USERS}},
    {"AddAccessAllowedAceEx.acl.bad_flags", AddAccessAllowedAceEx, 5, {BAD, 2, 0x100, 1, USERS}},
    {"AddAccessAllowedAceEx.sid", AddAccessAllowedAceEx, 5, {ACL, 2, 0, 1, BAD}},
    {"AddAccessDeniedAceEx.acl", AddAccessDeniedAceEx, 5, {BAD, 2, 0, 1, USERS}},
    {"AddAccessDeniedAceEx.acl.bad_flags", AddAccessDeniedAceEx, 5, {BAD, 2, 0x100, 1, USERS}},
    {"AddAccessDeniedAceEx.sid", AddAccessDeniedAceEx, 5, {ACL, 2, 0, 1, BAD}},
    {"AddAce.acl", AddAce, 5, {BAD, 2, 0, LIST, 24}},
    {"AddAce.list", AddAce, 5, {ACL, 2, 0, BAD, 24}},
    {"AddAce.empty_list", AddAce, 5, {ACL, 2, 0, BAD, 0}},
    {"AddAce.long_list", AddAce, 5, {ACL, 2, 0, BAD, 0x20000}},
    {"AddAce.acl_and_list", AddAce, 5, {BAD, 2, 0, 0x2000, 24}},
    {"GetAce.acl", GetAce, 3, {BAD, 0, ROOM}},
    {"GetAce.out", GetAce, 3, {ACL, 0, BAD}},
    {"GetAce.out.past", GetAce, 3, {ACL, 9, BAD}},
    {"GetAclInformation.acl", GetAclInformation, 4, {BAD, ROOM, 12, 2}},
    {"GetAclInformation.out1", GetAclInformation, 4, {ACL, BAD, 12, 1}},
    {"GetAclInformation.out2", GetAclInformation, 4, {ACL, BAD, 12, 2}},
    {"GetFileAttributesExA.name", GetFileAttributesExA, 3, {BAD, 0, ROOM}},
    {"GetFileAttributesExW.name", GetFileAttributesExW, 3, {BAD, 0, ROOM}},
    {"FindFirstChangeNotificationW.name", FindFirstChangeNotificationW, 3, {BAD, 0, 1}},
    {"MakeSureDirectoryPathExists.path", MakeSureDirectoryPathExists, 1, {BAD}},
    {"SearchTreeForFile.root", SearchTreeForFile, 3, {BAD, NOWHERE, ROOM}},
    {"SearchTreeForFile.name", SearchTreeForFile, 3, {NOWHERE, BAD, ROOM}},
    {"SearchTreeForFile.found", SearchTreeForFile, 3, {NOWHERE, NOWHERE, BAD}},
    {"GetAclInformation.out.small", GetAclInformation, 4, {ACL, BAD, 0, 2}},
    {"GetAclInformation.acl.bad_kind", GetAclInformation, 4, {BAD, ROOM, 12, 3}},
    {"InitializeSecurityDescriptor.descriptor", InitializeSecurityDescriptor, 2, {BAD, 1}},
    {"InitializeSecurityDescriptor.descriptor.revision2", InitializeSecurityDescriptor, 2, {BAD, 2}},
    {"IsValidSecurityDescriptor.descriptor", IsValidSecurityDescriptor, 1, {BAD}},
    {"GetSecurityDescriptorLength.descriptor", GetSecurityDescriptorLength, 1, {BAD}},
    {"GetSecurityDescriptorControl.descriptor", GetSecurityDescriptorControl, 3, {BAD, ROOM, SIZE}},
    {"GetSecurityDescriptorControl.control", GetSecurityDescriptorControl, 3, {DESCRIPTOR, BAD, SIZE}},
    {"GetSecurityDescriptorControl.revision", GetSecurityDescriptorControl, 3, {DESCRIPTOR, ROOM, BAD}},
    {"GetSecurityDescriptorControl.both", GetSecurityDescriptorControl, 3, {DESCRIPTOR, 0x2000, BAD}},
    {"GetSecurityDescriptorOwner.descriptor", GetSecurityDescriptorOwner, 3, {BAD, ROOM, SIZE}},
    {"GetSecurityDescriptorOwner.sid", GetSecurityDescriptorOwner, 3, {DESCRIPTOR, BAD, SIZE}},
    {"GetSecurityDescriptorOwner.defaulted", GetSecurityDescriptorOwner, 3, {DESCRIPTOR, ROOM, BAD}},
    {"GetSecurityDescriptorOwner.both", GetSecurityDescriptorOwner, 3, {DESCRIPTOR, 0x2000, BAD}},
    {"SetSecurityDescriptorOwner.descriptor", SetSecurityDescriptorOwner, 3, {BAD, USERS, 0}},
    {"SetSecurityDescriptorOwner.sid", SetSecurityDescriptorOwner, 3, {DESCRIPTOR, BAD, 0}},
    {"GetSecurityDescriptorGroup.descriptor", GetSecurityDescriptorGroup, 3, {BAD, ROOM, SIZE}},
    {"GetSecurityDescriptorGroup.sid", GetSecurityDescriptorGroup, 3, {DESCRIPTOR, BAD, SIZE}},
    {"GetSecurityDescriptorGroup.defaulted", GetSecurityDescriptorGroup, 3, {DESCRIPTOR, ROOM, BAD}},
    {"GetSecurityDescriptorGroup.both", GetSecurityDescriptorGroup, 3, {DESCRIPTOR, 0x2000, BAD}},
    {"SetSecurityDescriptorGroup.descriptor", SetSecurityDescriptorGroup, 3, {BAD, USERS, 0}},
    {"SetSecurityDescriptorGroup.sid", SetSecurityDescriptorGroup, 3, {DESCRIPTOR, BAD, 0}},
    {"GetSecurityDescriptorDacl.descriptor", GetSecurityDescriptorDacl, 4, {BAD, ROOM, ROOM, SIZE}},
    {"GetSecurityDescriptorDacl.present", GetSecurityDescriptorDacl, 4, {DESCRIPTOR, BAD, ROOM, SIZE}},
    {"GetSecurityDescriptorDacl.acl", GetSecurityDescriptorDacl, 4, {DESCRIPTOR, ROOM, BAD, SIZE}},
    {"GetSecurityDescriptorDacl.defaulted", GetSecurityDescriptorDacl, 4, {DESCRIPTOR, ROOM, ROOM, BAD}},
    {"GetSecurityDescriptorDacl.all", GetSecurityDescriptorDacl, 4, {DESCRIPTOR, 0x2000, 0x3000, BAD}},
    {"SetSecurityDescriptorDacl.descriptor", SetSecurityDescriptorDacl, 4, {BAD, 1, ACL, 0}},
    {"SetSecurityDescriptorDacl.acl", SetSecurityDescriptorDacl, 4, {DESCRIPTOR, 1, BAD, 0}},
    {"SetSecurityDescriptorSacl.descriptor", SetSecurityDescriptorSacl, 4, {BAD, 1, ACL, 0}},
    {"SetSecurityDescriptorSacl.acl", SetSecurityDescriptorSacl, 4, {DESCRIPTOR, 1, BAD, 0}},
    {"VerLanguageNameA.buffer", VerLanguageNameA, 3, {0x0411, BAD, 10}},
    {"VerLanguageNameW.buffer", VerLanguageNameW, 3, {0x0411, BAD, 10}},
    {"AddAtomA.name", AddAtomA, 1, {KERNEL}},
    {"FindAtomA.name", FindAtomA, 1, {KERNEL}},
    {"GetAtomNameA.buffer", GetAtomNameA, 3, {7, BAD, 10}},
    {"GetAtomNameA.missing", GetAtomNameA, 3, {0xC123, BAD, 10}},
    {"AddAtomW.name", AddAtomW, 1, {KERNEL}},
    {"FindAtomW.name", FindAtomW, 1, {KERNEL}},
    {"GetAtomNameW.buffer", GetAtomNameW, 3, {7, BAD, 10}},
    {"GetAtomNameW.missing", GetAtomNameW, 3, {0xC123, BAD, 10}},
    {"GlobalAddAtomA.name", GlobalAddAtomA, 1, {KERNEL}},
    {"GlobalFindAtomA.name", GlobalFindAtomA, 1, {KERNEL}},
    {"GlobalGetAtomNameA.buffer", GlobalGetAtomNameA, 3, {7, BAD, 10}},
    {"GlobalGetAtomNameA.missing", GlobalGetAtomNameA, 3, {0xC123, BAD, 10}},
    {"GlobalAddAtomW.name", GlobalAddAtomW, 1, {KERNEL}},
    {"GlobalFindAtomW.name", GlobalFindAtomW, 1, {KERNEL}},
    {"GlobalGetAtomNameW.buffer", GlobalGetAtomNameW, 3, {7, BAD, 10}},
    {"GlobalGetAtomNameW.missing", GlobalGetAtomNameW, 3, {0xC123, BAD, 10}},
    {"AddAtomA.guard", AddAtomA, 1, {GUARDED}},
    {"FindAtomW.guard", FindAtomW, 1, {GUARDED}},
    {"GlobalAddAtomW.guard", GlobalAddAtomW, 1, {GUARDED}},
    {"GlobalFindAtomA.guard", GlobalFindAtomA, 1, {GUARDED}},
    {"GetAtomNameA.guard", GetAtomNameA, 3, {7, GUARDED, 10}},
    {"GetAtomNameW.guard", GetAtomNameW, 3, {7, GUARDED, 10}},
    {"GlobalGetAtomNameW.guard", GlobalGetAtomNameW, 3, {7, GUARDED, 10}},
    {"CredMarshalCredentialW.cert", CredMarshalCredentialW, 3, {1, BAD, ROOM}},
    {"CredMarshalCredentialW.userinfo", CredMarshalCredentialW, 3, {2, BAD, ROOM}},
    {"CredMarshalCredentialW.blobinfo", CredMarshalCredentialW, 3, {3, BAD, ROOM}},
    {"CredMarshalCredentialW.name", CredMarshalCredentialW, 3, {2, USERS, ROOM}},
    {"CredMarshalCredentialW.data", CredMarshalCredentialW, 3, {3, LIST, ROOM}},
    {"CredMarshalCredentialW.out", CredMarshalCredentialW, 3, {1, USERS, BAD}},
    {"CredMarshalCredentialW.noout", CredMarshalCredentialW, 3, {1, USERS, 0}},
    {"CredMarshalCredentialA.cert", CredMarshalCredentialA, 3, {1, BAD, ROOM}},
    {"CredMarshalCredentialA.out", CredMarshalCredentialA, 3, {1, USERS, BAD}},
    {"CredUnmarshalCredentialW.text", CredUnmarshalCredentialW, 3, {BAD, ROOM, ROOM}},
    {"CredUnmarshalCredentialW.kind", CredUnmarshalCredentialW, 3, {MARSHALEDW, BAD, ROOM}},
    {"CredUnmarshalCredentialW.out", CredUnmarshalCredentialW, 3, {MARSHALEDW, ROOM, BAD}},
    {"CredUnmarshalCredentialA.text", CredUnmarshalCredentialA, 3, {BAD, ROOM, ROOM}},
    {"CredUnmarshalCredentialA.kind", CredUnmarshalCredentialA, 3, {MARSHALED, BAD, ROOM}},
    {"CredUnmarshalCredentialA.out", CredUnmarshalCredentialA, 3, {MARSHALED, ROOM, BAD}},
    {"CredIsMarshaledCredentialW.text", CredIsMarshaledCredentialW, 1, {BAD}},
    {"CredIsMarshaledCredentialA.text", CredIsMarshaledCredentialA, 1, {BAD}},
    {"CredGetSessionTypes.persists", CredGetSessionTypes, 2, {7, BAD}},
    {"CredFree.buffer", CredFree, 1, {BAD}},
    {"CredWriteW.credential", CredWriteW, 2, {BAD, 0}},
    {"CredWriteW.null", CredWriteW, 2, {0, 0}},
    {"CredWriteW.target", CredWriteW, 2, {CRED_TARGET, 0}},
    {"CredWriteW.blob", CredWriteW, 2, {CRED_BLOB, 0}},
    {"CredWriteW.attributes", CredWriteW, 2, {CRED_ATTRIBUTES, 0}},
    {"CredWriteW.comment", CredWriteW, 2, {CRED_COMMENT, 0}},
    {"CredWriteA.credential", CredWriteA, 2, {BAD, 0}},
    {"CredWriteA.target", CredWriteA, 2, {CRED_TARGET, 0}},
    {"CredWriteW.ok", CredWriteW, 2, {CRED, 0}},
    {"CredReadW.target", CredReadW, 4, {BAD, 1, 0, ROOM}},
    {"CredReadW.out", CredReadW, 4, {CRED_NAME, 1, 0, BAD}},
    {"CredReadW.noout", CredReadW, 4, {CRED_NAME, 1, 0, 0}},
    {"CredReadA.target", CredReadA, 4, {BAD, 1, 0, ROOM}},
    {"CredReadA.out", CredReadA, 4, {CRED_NAMEA, 1, 0, BAD}},
    {"CredEnumerateW.filter", CredEnumerateW, 4, {BAD, 0, ROOM, ROOM}},
    {"CredEnumerateW.count", CredEnumerateW, 4, {CRED_NAME, 0, BAD, ROOM}},
    {"CredEnumerateW.out", CredEnumerateW, 4, {CRED_NAME, 0, ROOM, BAD}},
    {"CredEnumerateW.nocount", CredEnumerateW, 4, {CRED_NAME, 0, 0, ROOM}},
    {"CredEnumerateW.noout", CredEnumerateW, 4, {CRED_NAME, 0, ROOM, 0}},
    {"CredEnumerateA.filter", CredEnumerateA, 4, {BAD, 0, ROOM, ROOM}},
    {"CredReadDomainCredentialsW.info", CredReadDomainCredentialsW, 4, {BAD, 0, ROOM, ROOM}},
    {"CredReadDomainCredentialsW.noinfo", CredReadDomainCredentialsW, 4, {0, 0, ROOM, ROOM}},
    {"CredReadDomainCredentialsW.name", CredReadDomainCredentialsW, 4, {INFO_TARGET, 0, ROOM, ROOM}},
    {"CredReadDomainCredentialsW.count", CredReadDomainCredentialsW, 4, {INFO_TARGET, 2, BAD, ROOM}},
    {"CredReadDomainCredentialsW.out", CredReadDomainCredentialsW, 4, {INFO_TARGET, 2, ROOM, BAD}},
    {"CredReadDomainCredentialsA.info", CredReadDomainCredentialsA, 4, {BAD, 0, ROOM, ROOM}},
    {"CredDeleteW.target", CredDeleteW, 3, {BAD, 1, 0}},
    {"CredDeleteA.target", CredDeleteA, 3, {BAD, 1, 0}},
    {"CredDeleteW.ok", CredDeleteW, 3, {CRED_NAME, 1, 0}},
};

static const Case *now;
static DWORD arguments[5];
static DWORD answered;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    (void)ctx;
    seen = *record;
    calls++;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void call(void) {
    const DWORD *a = arguments;
    SetLastError(MARK);
    switch (now->count) {
    case 1:
        answered = ((One)now->function)(a[0]);
        break;
    case 2:
        answered = ((Two)now->function)(a[0], a[1]);
        break;
    case 3:
        answered = ((Three)now->function)(a[0], a[1], a[2]);
        break;
    case 4:
        answered = ((Four)now->function)(a[0], a[1], a[2], a[3]);
        break;
    default:
        answered = ((Five)now->function)(a[0], a[1], a[2], a[3], a[4]);
        break;
    }
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rawptr: start\r\n");
    LoadLibraryA("user32.dll");
    PLACES[GUARDED - PLACE] = VirtualAlloc(NULL, 4096, 0x3000u, 4);
    for (j = 0; j < 5; j++) {
        DWORD *fields = PLACES[CRED - PLACE + j];
        fields[1] = 1;
        fields[2] = (DWORD)L"sake-test:rawptr";
        fields[8] = 1;
    }
    credential_target[2] = BAD;
    credential_blob[6] = 4;
    credential_blob[7] = BAD;
    credential_attributes[9] = 1;
    credential_attributes[10] = BAD;
    credential_comment[3] = BAD;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        Registration frame;
        DWORD error;
        DWORD old;
        now = CASES + i;
        size = 68;
        InitializeAcl((DWORD)acl, 128, 2);
        AddAccessAllowedAce((DWORD)acl, 2, 1, (DWORD)users);
        InitializeSecurityDescriptor((DWORD)descriptor, 1);
        SetSecurityDescriptorDacl((DWORD)descriptor, 1, (DWORD)acl, 0);
        for (j = 0; j < now->count; j++) {
            DWORD value = now->arguments[j];
            arguments[j] = value >= PLACE ? (DWORD)PLACES[value - PLACE] : value;
        }
        VirtualProtect(PLACES[GUARDED - PLACE], 4096, 0x104, &old);
        put(now->name);
        if (attempt(&frame, on_fault, call) == 0) {
            error = GetLastError();
            put_value(" result", answered);
            put_value(" error", error);
        } else {
            put_value(" raised", seen.code);
            put_value(" write", seen.info[0]);
            if (seen.info[1] - (DWORD)PLACES[GUARDED - PLACE] < 4096) {
                put(" at=guarded");
            } else {
                put_value(" at", seen.info[1]);
            }
        }
        put_value(" size", size);
        put_value(" control", descriptor[0]);
        put_value(" count", acl[1]);
        put("\r\n");
    }
    put("rawptr: end\r\n");
    ExitProcess(42);
}
