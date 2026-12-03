#define FFI_SCOPE "HASHIDS"
#define FFI_LIB "/trial/hashids/rust/target/release/libhashids_rs.so"

typedef struct HxHandle HxHandle;
HxHandle *hx_new(const char *salt, size_t salt_len, int64_t min_len, const char *alphabet, size_t alphabet_len, int32_t *err);
void hx_free(HxHandle *h);
int64_t hx_encode_ints(HxHandle *h, const int64_t *nums, size_t n, char *out, size_t cap);
int64_t hx_encode_list(HxHandle *h, const char *digits, size_t len, const int64_t *keys, size_t n, char *out, size_t cap, int64_t *at);
int64_t hx_decode(HxHandle *h, const char *s, size_t len, int64_t *out, size_t cap);
int64_t hx_encode_hex(HxHandle *h, const char *s, size_t len, char *out, size_t cap);
int64_t hx_decode_hex(HxHandle *h, const char *s, size_t len, char *out, size_t cap);
int64_t hx_take(const HxHandle *h, char *out, size_t cap);
