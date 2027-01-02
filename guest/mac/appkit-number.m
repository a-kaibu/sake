// What a number answers for each way of making it: the values read as other types, the string it writes,
// equality and order between numbers of different types. Declares what it uses; needs no SDK header.
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
- (BOOL)isEqual:(id)other;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSNumber : NSObject
+ (NSNumber *)numberWithBool:(BOOL)value;
+ (NSNumber *)numberWithInt:(int)value;
+ (NSNumber *)numberWithUnsignedInt:(unsigned)value;
+ (NSNumber *)numberWithInteger:(NSInteger)value;
+ (NSNumber *)numberWithUnsignedInteger:(NSUInteger)value;
+ (NSNumber *)numberWithLongLong:(long long)value;
+ (NSNumber *)numberWithUnsignedLongLong:(unsigned long long)value;
+ (NSNumber *)numberWithFloat:(float)value;
+ (NSNumber *)numberWithDouble:(double)value;
- (BOOL)boolValue;
- (int)intValue;
- (unsigned)unsignedIntValue;
- (NSInteger)integerValue;
- (NSUInteger)unsignedIntegerValue;
- (long long)longLongValue;
- (unsigned long long)unsignedLongLongValue;
- (float)floatValue;
- (double)doubleValue;
- (NSString *)stringValue;
- (BOOL)isEqualToNumber:(NSNumber *)other;
- (NSInteger)compare:(NSNumber *)other;
@end

int printf(const char *, ...);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

static void said(const char *name, NSNumber *number) {
    printf("%s [%s] bool %d int %d uint %u integer %ld uinteger %lu longlong %lld ulonglong %llu float %.9g double %.17g\n",
           name, [[number stringValue] UTF8String], [number boolValue], [number intValue], [number unsignedIntValue],
           [number integerValue], [number unsignedIntegerValue], [number longLongValue], [number unsignedLongLongValue],
           [number floatValue], [number doubleValue]);
}

static void compared(const char *name, NSNumber *a, NSNumber *b) {
    printf("%s equal %d number %d compare %ld\n", name, [a isEqual:b], [a isEqualToNumber:b], [a compare:b]);
}

int main(void) {
    void *pool = objc_autoreleasePoolPush();
    said("yes", [NSNumber numberWithBool:1]);
    said("no", [NSNumber numberWithBool:0]);
    said("int", [NSNumber numberWithInt:42]);
    said("negative", [NSNumber numberWithInt:-1]);
    said("uint", [NSNumber numberWithUnsignedInt:4294967295u]);
    said("integer", [NSNumber numberWithInteger:-9000000000L]);
    said("uinteger", [NSNumber numberWithUnsignedInteger:18446744073709551615UL]);
    said("longlong", [NSNumber numberWithLongLong:9223372036854775807LL]);
    said("ulonglong", [NSNumber numberWithUnsignedLongLong:9223372036854775808ULL]);
    said("float", [NSNumber numberWithFloat:0.1f]);
    said("double", [NSNumber numberWithDouble:0.1]);
    said("half", [NSNumber numberWithDouble:-2.5]);
    said("whole", [NSNumber numberWithDouble:3.0]);
    said("large", [NSNumber numberWithDouble:1e21]);
    said("small", [NSNumber numberWithDouble:1e-7]);
    said("d-0.5", [NSNumber numberWithDouble:-0.5]);
    said("d-1", [NSNumber numberWithDouble:-1.0]);
    said("d-1e10", [NSNumber numberWithDouble:-1e10]);
    said("d-1e19", [NSNumber numberWithDouble:-1e19]);
    said("d-1e21", [NSNumber numberWithDouble:-1e21]);
    said("d-2^63", [NSNumber numberWithDouble:-9223372036854775808.0]);
    said("d2^63", [NSNumber numberWithDouble:9223372036854775808.0]);
    said("d1e19", [NSNumber numberWithDouble:1e19]);
    said("d2^64", [NSNumber numberWithDouble:18446744073709551616.0]);
    said("d1.9e19", [NSNumber numberWithDouble:1.9e19]);
    said("d1e30", [NSNumber numberWithDouble:1e30]);
    said("f-2.5", [NSNumber numberWithFloat:-2.5f]);
    said("f1e21", [NSNumber numberWithFloat:1e21f]);
    said("d123456.789", [NSNumber numberWithDouble:123456.789]);
    said("d1/3", [NSNumber numberWithDouble:1.0 / 3.0]);
    said("f1/3", [NSNumber numberWithFloat:1.0f / 3.0f]);
    said("d-0", [NSNumber numberWithDouble:-0.0]);
    said("inf", [NSNumber numberWithDouble:__builtin_inf()]);
    said("nan", [NSNumber numberWithDouble:__builtin_nan("")]);
    compared("int int", [NSNumber numberWithInt:1], [NSNumber numberWithInt:1]);
    compared("int bool", [NSNumber numberWithInt:1], [NSNumber numberWithBool:1]);
    compared("int double", [NSNumber numberWithInt:1], [NSNumber numberWithDouble:1.0]);
    compared("less", [NSNumber numberWithInt:1], [NSNumber numberWithDouble:1.5]);
    compared("signed unsigned", [NSNumber numberWithInt:-1], [NSNumber numberWithUnsignedInteger:18446744073709551615UL]);
    compared("float double", [NSNumber numberWithFloat:0.1f], [NSNumber numberWithDouble:0.1]);
    compared("large", [NSNumber numberWithLongLong:9007199254740993LL], [NSNumber numberWithDouble:9007199254740992.0]);
    objc_autoreleasePoolPop(pool);
    return 0;
}
