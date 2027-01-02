// The CoreFoundation, UniformTypeIdentifiers and Security constants an application reads, the malloc zone
// functions of Foundation, and the CoreFoundation clock and dictionary functions. Declares what it uses; needs no
// SDK header.
typedef unsigned long NSUInteger;
typedef signed char BOOL;
typedef const void *CFTypeRef;
typedef const struct __CFString *CFStringRef;
typedef const struct __CFDictionary *CFDictionaryRef;
typedef struct _NSZone NSZone;

__attribute__((objc_root_class))
@interface NSObject {
    void *isa;
}
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSDictionary : NSObject
+ (instancetype)dictionaryWithObject:(id)object forKey:(id)key;
@end

extern const CFTypeRef kCFAllocatorDefault;
extern const double kCFCoreFoundationVersionNumber;
extern const CFStringRef kUTTagClassFilenameExtension;
extern const CFStringRef kUTTypeConformsToKey;
extern const CFStringRef kUTTypeDescriptionKey;
extern const CFStringRef kSecCodeInfoEntitlementsDict;
NSZone *NSDefaultMallocZone(void);
NSZone *NSCreateZone(NSUInteger start, NSUInteger granularity, BOOL canFree);
void NSRecycleZone(NSZone *zone);
double CFAbsoluteTimeGetCurrent(void);
const void *CFDictionaryGetValue(CFDictionaryRef dictionary, const void *key);
long time(long *);
int printf(const char *, ...);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

static void text(const char *name, CFStringRef value) {
    printf("%s %s\n", name, [(NSString *)value UTF8String]);
}

int main(void) {
    void *pool = objc_autoreleasePoolPush();
    printf("allocator %d\n", kCFAllocatorDefault == 0);
    printf("version %.2f\n", kCFCoreFoundationVersionNumber);
    text("tag", kUTTagClassFilenameExtension);
    text("conforms", kUTTypeConformsToKey);
    text("description", kUTTypeDescriptionKey);
    text("entitlements", kSecCodeInfoEntitlementsDict);

    NSZone *first = NSDefaultMallocZone();
    NSZone *made = NSCreateZone(4096, 4096, 1);
    printf("zone %d %d %d %d\n", first != 0, first == NSDefaultMallocZone(), made != 0, made != first);
    NSRecycleZone(made);

    double now = CFAbsoluteTimeGetCurrent();
    double unix = (double)time(0) - 978307200.0;
    printf("clock %d %d\n", now - unix < 2.0 && unix - now < 2.0, CFAbsoluteTimeGetCurrent() >= now);

    NSDictionary *dictionary = [NSDictionary dictionaryWithObject:@"value" forKey:@"key"];
    const void *found = CFDictionaryGetValue((CFDictionaryRef)dictionary, @"key");
    printf("dictionary %s %d\n", [(NSString *)found UTF8String], CFDictionaryGetValue((CFDictionaryRef)dictionary, @"none") == 0);
    objc_autoreleasePoolPop(pool);
    return 0;
}
