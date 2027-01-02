// What NSData, NSError, NSIndexSet, NSLock and NSConditionLock answer to the messages an application sends them
// on one thread. Declares what it uses; needs no SDK header.
typedef unsigned long NSUInteger;
typedef long NSInteger;
typedef signed char BOOL;
typedef struct {
    NSUInteger location;
    NSUInteger length;
} NSRange;

__attribute__((objc_root_class))
@interface NSObject {
    void *isa;
}
+ (instancetype)alloc;
- (instancetype)init;
- (void)release;
- (BOOL)isEqual:(id)other;
- (NSUInteger)hash;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
- (id)dataUsingEncoding:(NSUInteger)encoding;
- (instancetype)initWithData:(id)data encoding:(NSUInteger)encoding;
- (instancetype)initWithBytes:(const void *)bytes length:(NSUInteger)length encoding:(NSUInteger)encoding;
@end
@interface NSData : NSObject
+ (instancetype)data;
+ (instancetype)dataWithBytes:(const void *)bytes length:(NSUInteger)length;
+ (instancetype)dataWithContentsOfFile:(NSString *)path options:(NSUInteger)options error:(id *)error;
+ (instancetype)dataWithContentsOfFile:(NSString *)path;
- (instancetype)initWithData:(NSData *)data;
- (NSUInteger)length;
- (const void *)bytes;
- (void)getBytes:(void *)buffer range:(NSRange)range;
- (BOOL)isEqualToData:(NSData *)other;
- (BOOL)writeToFile:(NSString *)path atomically:(BOOL)atomically;
@end
@interface NSDictionary : NSObject
+ (instancetype)dictionaryWithObject:(id)object forKey:(id)key;
- (id)objectForKey:(id)key;
- (NSUInteger)count;
@end
@interface NSError : NSObject
+ (instancetype)errorWithDomain:(NSString *)domain code:(NSInteger)code userInfo:(NSDictionary *)info;
- (NSString *)domain;
- (NSInteger)code;
- (NSDictionary *)userInfo;
- (NSString *)localizedDescription;
@end
@interface NSIndexSet : NSObject
+ (instancetype)indexSet;
+ (instancetype)indexSetWithIndex:(NSUInteger)index;
+ (instancetype)indexSetWithIndexesInRange:(NSRange)range;
- (NSUInteger)count;
- (NSUInteger)firstIndex;
- (NSUInteger)lastIndex;
- (BOOL)containsIndex:(NSUInteger)index;
- (NSUInteger)indexGreaterThanIndex:(NSUInteger)index;
- (NSUInteger)indexLessThanIndex:(NSUInteger)index;
@end
@interface NSLock : NSObject
- (void)lock;
- (void)unlock;
- (BOOL)tryLock;
@end
@interface NSConditionLock : NSObject
- (instancetype)initWithCondition:(NSInteger)condition;
- (NSInteger)condition;
- (void)lock;
- (void)unlock;
- (BOOL)tryLock;
- (void)lockWhenCondition:(NSInteger)condition;
- (BOOL)tryLockWhenCondition:(NSInteger)condition;
- (void)unlockWithCondition:(NSInteger)condition;
@end

extern NSString *const NSLocalizedDescriptionKey;
int printf(const char *, ...);
int unlink(const char *);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

static void show(const char *name, NSData *data) {
    const unsigned char *bytes = [data bytes];
    printf("%s %d %lu", name, data != 0, [data length]);
    for (NSUInteger at = 0; at < [data length] && at < 24; at++) {
        printf(" %02x", bytes[at]);
    }
    printf("\n");
}

static void failed(const char *name, NSError *error) {
    printf("%s %s %ld %s\n", name, [[error domain] UTF8String], [error code], [[error localizedDescription] UTF8String]);
}

int main(void) {
    void *pool = objc_autoreleasePoolPush();
    NSData *empty = [NSData data];
    NSData *three = [NSData dataWithBytes:"abc" length:3];
    show("empty", empty);
    show("three", three);
    NSData *copy = [[NSData alloc] initWithData:three];
    printf("equal %d %d %d %d\n", [copy isEqualToData:three], [copy isEqual:three], [copy hash] == [three hash], [three isEqualToData:empty]);
    char buffer[4] = "xyz";
    NSRange middle = {1, 2};
    [three getBytes:buffer range:middle];
    printf("range %s\n", buffer);
    NSString *word = @"h\u00e9\u3042";
    show("utf8", [word dataUsingEncoding:4]);
    show("ascii", [word dataUsingEncoding:1]);
    show("latin1", [word dataUsingEncoding:5]);
    show("latin1 ok", [@"h\u00e9" dataUsingEncoding:5]);
    show("utf16", [word dataUsingEncoding:10]);
    show("utf16le", [word dataUsingEncoding:0x94000100]);
    show("utf16be", [word dataUsingEncoding:0x90000100]);
    show("none", [@"" dataUsingEncoding:4]);
    NSString *back = [[NSString alloc] initWithBytes:"h\xc3\xa9" length:3 encoding:4];
    printf("decoded %s %d\n", [back UTF8String], [[NSString alloc] initWithBytes:"\xff" length:1 encoding:4] == 0);
    NSString *from = [[NSString alloc] initWithData:three encoding:4];
    printf("from data %s\n", [from UTF8String]);

    unlink("/tmp/appkit-data.bin");
    id error = 0;
    NSData *missing = [NSData dataWithContentsOfFile:@"/tmp/appkit-data.bin" options:0 error:&error];
    printf("missing %d %d\n", missing == 0, [NSData dataWithContentsOfFile:@"/tmp/appkit-data.bin"] == 0);
    failed("missing", error);
    printf("written %d\n", [three writeToFile:@"/tmp/appkit-data.bin" atomically:1]);
    show("read", [NSData dataWithContentsOfFile:@"/tmp/appkit-data.bin" options:0 error:0]);
    show("mapped", [NSData dataWithContentsOfFile:@"/tmp/appkit-data.bin" options:1 error:&error]);
    unlink("/tmp/appkit-data.bin");

    NSError *plain = [NSError errorWithDomain:@"Demo" code:5 userInfo:0];
    failed("plain", plain);
    printf("plain info %d %lu\n", [plain userInfo] != 0, [[plain userInfo] count]);
    NSError *told = [NSError errorWithDomain:@"Demo" code:-2 userInfo:[NSDictionary dictionaryWithObject:@"It broke." forKey:NSLocalizedDescriptionKey]];
    failed("told", told);
    printf("told info %s\n", [[[told userInfo] objectForKey:NSLocalizedDescriptionKey] UTF8String]);
    printf("error equal %d %d\n", [plain isEqual:[NSError errorWithDomain:@"Demo" code:5 userInfo:0]], [plain isEqual:told]);

    NSIndexSet *none = [NSIndexSet indexSet];
    NSIndexSet *one = [NSIndexSet indexSetWithIndex:7];
    NSRange run = {3, 4};
    NSIndexSet *four = [NSIndexSet indexSetWithIndexesInRange:run];
    printf("none %lu %lu %lu %d\n", [none count], [none firstIndex], [none lastIndex], [none containsIndex:0]);
    printf("one %lu %lu %lu %d %d\n", [one count], [one firstIndex], [one lastIndex], [one containsIndex:7], [one containsIndex:6]);
    printf("four %lu %lu %lu %lu %lu %lu %lu\n", [four count], [four firstIndex], [four lastIndex], [four indexGreaterThanIndex:3], [four indexGreaterThanIndex:6], [four indexLessThanIndex:4], [four indexLessThanIndex:3]);
    printf("set equal %d %d %d\n", [one isEqual:[NSIndexSet indexSetWithIndex:7]], [one isEqual:four], [[NSIndexSet indexSetWithIndexesInRange:(NSRange){7, 0}] isEqual:none]);

    NSLock *lock = [[NSLock alloc] init];
    [lock lock];
    printf("held %d\n", [lock tryLock]);
    [lock unlock];
    printf("free %d\n", [lock tryLock]);
    [lock unlock];
    NSConditionLock *gate = [[NSConditionLock alloc] initWithCondition:2];
    printf("condition %ld %d %d\n", [gate condition], [gate tryLockWhenCondition:1], [gate tryLockWhenCondition:2]);
    printf("held %d %d\n", [gate tryLock], [gate tryLockWhenCondition:2]);
    [gate unlockWithCondition:3];
    printf("after %ld\n", [gate condition]);
    [gate lockWhenCondition:3];
    [gate unlock];
    [gate lock];
    printf("kept %ld\n", [gate condition]);
    [gate unlock];
    [[[NSConditionLock alloc] init] release];
    printf("default %ld\n", [[[NSConditionLock alloc] init] condition]);
    [gate release];
    [lock release];
    objc_autoreleasePoolPop(pool);
    return 0;
}
