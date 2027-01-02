// Waiting for a lock that the only thread already holds never ends, so the runtime stops by name instead.
__attribute__((objc_root_class))
@interface NSObject {
    void *isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSLock : NSObject
- (void)lock;
@end

int main(void) {
    NSLock *lock = [[NSLock alloc] init];
    [lock lock];
    [lock lock];
    return 0;
}
