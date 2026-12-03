<?php
// Part B: the cost of one call from PHP into Rust through FFI, per call shape, against PHP's own
// userland and built-in functions. Run: run.sh php php/bench_ffi.php  (add the -d opcache flags
// for the JIT run).
declare(strict_types=1);
require __DIR__ . '/common.php';
T::load();

function php_empty() {}
function php_inc(int $x): int { return $x + 1; }

// The hashids-shaped wrappers: what a PHP method in front of Rust would do.
function ffi_ints_to_str_fresh(array $ints): string
{
    $n = count($ints);
    $a = T::$f->new("int64_t[$n]");
    foreach ($ints as $i => $v) {
        $a[$i] = $v;
    }
    $len = T::$f->rt_ints_to_str($a, $n, T::$buf, 4096);
    return FFI::string(T::$buf, $len);
}
function ffi_ints_to_str_reused(array $ints): string
{
    $n = 0;
    foreach ($ints as $v) {
        T::$ibuf[$n++] = $v;
    }
    $len = T::$f->rt_ints_to_str(T::$ibuf, $n, T::$buf, 4096);
    return FFI::string(T::$buf, $len);
}
function ffi_str_to_ints(string $s): array
{
    $k = T::$f->rt_str_to_ints($s, strlen($s), T::$ibuf, 64);
    $r = [];
    for ($j = 0; $j < $k; $j++) {
        $r[] = T::$ibuf[$j];
    }
    return $r;
}
function php_ints_to_str(array $ints): string { return implode(',', $ints); }
function php_str_to_ints(string $s): array { return array_map('intval', explode(',', $s)); }

// Sanity: the probes return what they should.
$s16 = 'jR8ZN0o2fXhVgLpm';
$s1k = str_repeat('abcdefgh', 128);
assert(T::$f->rt_sum_bytes($s16, 16) === array_sum(array_map('ord', str_split($s16))));
$l = T::$f->rt_rev_into($s16, 16, T::$buf, 4096);
if (FFI::string(T::$buf, $l) !== strrev($s16)) { throw new Exception('rev_into'); }
$p = T::$f->rt_rev_alloc($s1k, 1024, T::$lenp);
if (FFI::string($p, T::$lenp[0]) !== strrev($s1k)) { throw new Exception('rev_alloc'); }
T::$f->rt_free($p, T::$lenp[0]);
foreach ([[123456789], [1, 22, 333], range(1000001, 1000010)] as $ints) {
    $str = implode(',', $ints);
    if (ffi_ints_to_str_fresh($ints) !== $str || ffi_ints_to_str_reused($ints) !== $str || ffi_str_to_ints($str) !== $ints) {
        throw new Exception('ints ' . $str);
    }
}

echo '# Part B: ', php_config(), "\n";
table_head('Loop cost (subtracted from every row below)');
$loop = empty_loop_ns();

table_head('Baselines: PHP calling PHP and PHP calling its own C');
measure('PHP userland: php_empty()', function (int $n) { for ($i = 0; $i < $n; $i++) { $x = php_empty(); } }, $loop);
measure('PHP userland: php_inc($i)', function (int $n) { for ($i = 0; $i < $n; $i++) { $x = php_inc($i); } }, $loop);
measure('built-in: strlen($s16) (compiled to an opcode)', function (int $n) use ($s16) { for ($i = 0; $i < $n; $i++) { $x = strlen($s16); } }, $loop);
measure('built-in: crc32($s16)', function (int $n) use ($s16) { for ($i = 0; $i < $n; $i++) { $x = crc32($s16); } }, $loop);
measure('built-in: strrev($s16)', function (int $n) use ($s16) { for ($i = 0; $i < $n; $i++) { $x = strrev($s16); } }, $loop);
measure('built-in: strrev($s1k)', function (int $n) use ($s1k) { for ($i = 0; $i < $n; $i++) { $x = strrev($s1k); } }, $loop);

table_head('FFI into Rust (library kept in a static: T::$f)');
measure('1. rt_zero()', function (int $n) { for ($i = 0; $i < $n; $i++) { $x = T::$f->rt_zero(); } }, $loop);
measure('2. rt_inc($i)', function (int $n) { for ($i = 0; $i < $n; $i++) { $x = T::$f->rt_inc($i); } }, $loop);
measure('3. rt_sum_bytes($s16, 16)', function (int $n) use ($s16) { for ($i = 0; $i < $n; $i++) { $x = T::$f->rt_sum_bytes($s16, 16); } }, $loop);
measure('3. rt_sum_bytes($s1k, 1024)', function (int $n) use ($s1k) { for ($i = 0; $i < $n; $i++) { $x = T::$f->rt_sum_bytes($s1k, 1024); } }, $loop);
measure('4. rev into PHP buffer + FFI::string, 16 B', function (int $n) use ($s16) {
    for ($i = 0; $i < $n; $i++) { $len = T::$f->rt_rev_into($s16, 16, T::$buf, 4096); $x = FFI::string(T::$buf, $len); }
}, $loop);
measure('4. rev into PHP buffer + FFI::string, 1 KB', function (int $n) use ($s1k) {
    for ($i = 0; $i < $n; $i++) { $len = T::$f->rt_rev_into($s1k, 1024, T::$buf, 4096); $x = FFI::string(T::$buf, $len); }
}, $loop);
measure('5. rev Rust-allocated + FFI::string + rt_free, 16 B', function (int $n) use ($s16) {
    for ($i = 0; $i < $n; $i++) { $p = T::$f->rt_rev_alloc($s16, 16, T::$lenp); $len = T::$lenp[0]; $x = FFI::string($p, $len); T::$f->rt_free($p, $len); }
}, $loop);
measure('5. rev Rust-allocated + FFI::string + rt_free, 1 KB', function (int $n) use ($s1k) {
    for ($i = 0; $i < $n; $i++) { $p = T::$f->rt_rev_alloc($s1k, 1024, T::$lenp); $len = T::$lenp[0]; $x = FFI::string($p, $len); T::$f->rt_free($p, $len); }
}, $loop);

table_head('6. Hashids shape: a PHP wrapper function around the call (wrapper cost included)');
foreach ([1 => [123456789], 3 => [1, 22, 333], 10 => range(1000001, 1000010)] as $k => $ints) {
    $str = implode(',', $ints);
    measure("6a. $k ints -> string, new int64_t[$k] per call", function (int $n) use ($ints) { for ($i = 0; $i < $n; $i++) { $x = ffi_ints_to_str_fresh($ints); } }, $loop);
    measure("6a. $k ints -> string, reused int64_t[64]", function (int $n) use ($ints) { for ($i = 0; $i < $n; $i++) { $x = ffi_ints_to_str_reused($ints); } }, $loop);
    measure("6b. string -> $k ints (unpacked into a PHP array)", function (int $n) use ($str) { for ($i = 0; $i < $n; $i++) { $x = ffi_str_to_ints($str); } }, $loop);
    measure("    PHP alone: implode, $k ints", function (int $n) use ($ints) { for ($i = 0; $i < $n; $i++) { $x = php_ints_to_str($ints); } }, $loop);
    measure("    PHP alone: explode + intval, $k ints", function (int $n) use ($str) { for ($i = 0; $i < $n; $i++) { $x = php_str_to_ints($str); } }, $loop);
}
