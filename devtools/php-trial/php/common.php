<?php
// Shared by the trial's PHP scripts: the Rust library through FFI (loaded once, kept in a
// static), the timing method, and a note of how PHP is configured.
declare(strict_types=1);

final class T
{
    public static FFI $f;
    public static FFI\CData $buf;   // char[4096], PHP-owned output buffer, reused
    public static FFI\CData $lenp;  // size_t[1]
    public static FFI\CData $ibuf;  // int64_t[64], reused

    public const HEADER = <<<'H'
        int64_t rt_zero(void);
        int64_t rt_inc(int64_t x);
        int64_t rt_sum_bytes(const char *s, size_t len);
        int64_t rt_rev_into(const char *s, size_t len, char *out, size_t cap);
        char *rt_rev_alloc(const char *s, size_t len, size_t *out_len);
        void rt_free(char *p, size_t len);
        int64_t rt_ints_to_str(const int64_t *nums, size_t n, char *out, size_t cap);
        int64_t rt_str_to_ints(const char *s, size_t len, int64_t *out, size_t cap);
        typedef struct Hashids Hashids;
        Hashids *rt_hashids_new(const char *salt, size_t salt_len, int64_t min_len,
                                const char *alphabet, size_t alphabet_len, int32_t *err);
        void rt_hashids_free(Hashids *h);
        int64_t rt_hashids_encode(const Hashids *h, const int64_t *nums, size_t n, char *out, size_t cap);
        int64_t rt_hashids_decode(const Hashids *h, const char *s, size_t len, int64_t *out, size_t cap);
        H;

    public static function load(): void
    {
        if (isset(self::$f)) {
            return;
        }
        self::$f = FFI::cdef(self::HEADER, __DIR__ . '/../rust/target/release/libphp_trial.so');
        self::$buf = self::$f->new('char[4096]');
        self::$lenp = self::$f->new('size_t[1]');
        self::$ibuf = self::$f->new('int64_t[64]');
    }
}

function php_config(): string
{
    $jit = 'off';
    if (function_exists('opcache_get_status')) {
        $st = @opcache_get_status(false);
        if (is_array($st) && !empty($st['jit']['on'])) {
            $jit = 'on (' . ini_get('opcache.jit') . ')';
        }
        $oc = is_array($st) && !empty($st['opcache_enabled']) ? 'on' : 'off';
    } else {
        $oc = 'not loaded';
    }
    return sprintf('PHP %s, opcache %s, JIT %s, %d CPUs, %s', PHP_VERSION, $oc, $jit,
        (int) trim((string) shell_exec('nproc')), php_uname('m'));
}

/**
 * Warm-up (doubling the batch until one runs >= 200 ms), then 7 batches; the median, min and
 * max nanoseconds per call, minus $loopNs (the empty loop's median per iteration).
 * $batch(int $n) runs the body $n times in its own loop.
 */
function measure(string $name, callable $batch, float $loopNs = 0.0): array
{
    $n = 1000;
    while (true) {
        $t = hrtime(true);
        $batch($n);
        if (hrtime(true) - $t >= 200_000_000) {
            break;
        }
        $n *= 2;
    }
    $r = [];
    for ($k = 0; $k < 7; $k++) {
        $t = hrtime(true);
        $batch($n);
        $r[] = (hrtime(true) - $t) / $n;
    }
    sort($r);
    $row = ['name' => $name, 'median' => $r[3] - $loopNs, 'min' => $r[0] - $loopNs, 'max' => $r[6] - $loopNs, 'n' => $n];
    printf("| %-58s | %9.1f | %9.1f | %9.1f |\n", $name, $row['median'], $row['min'], $row['max']);
    return $row;
}

function table_head(string $title): void
{
    echo "\n$title\n\n";
    printf("| %-58s | %9s | %9s | %9s |\n", 'call', 'median ns', 'min ns', 'max ns');
    echo '|', str_repeat('-', 60), '|', str_repeat('-', 10), ':|', str_repeat('-', 10), ':|', str_repeat('-', 10), ":|\n";
}

function empty_loop_ns(): float
{
    $row = measure('(empty loop, per iteration; not subtracted)', function (int $n) {
        for ($i = 0; $i < $n; $i++) {
        }
    });
    return $row['median'];
}
