<?php
// Part 4: the finished class's speed, day one's method (php/common.php: warm-up to a batch of
// 200 ms or more, then 7 batches; the median, fastest and slowest batch in ns per call, minus
// the empty loop). Which Hashids\Hashids is timed is the autoloader's choice, so the original
// and the drop-in each run in a process of their own:
//   run.sh sh -c 'HASHIDS_IMPL=/dl/libs/hashids/src php hashids/bench.php'
//   run.sh sh -c 'HASHIDS_IMPL=rust php hashids/bench.php'
// (add -d opcache.enable_cli=1 -d opcache.jit=tracing -d opcache.jit_buffer_size=64M for the JIT)
require __DIR__ . '/autoload.php';
require __DIR__ . '/../php/common.php';

use Hashids\Hashids;

$impl = getenv('HASHIDS_IMPL') === 'rust' ? 'drop-in (Rust)' : 'original (PHP)';
echo "# $impl: ", php_config(), "\n";
table_head('Loop cost');
$loop = empty_loop_ns();
table_head($impl);

$configs = ['default' => ['', 0], 'salt+min16' => ['this is my salt', 16]];
$inputs = [
    '1 int' => [12345],
    '3 ints' => [1, 22, 333],
    'large int' => [PHP_INT_MAX],
    'past PHP_INT_MAX' => ['18446744073709551616'],
];
$hex = '507f1f77bcf86cd799439011';
foreach ($configs as $cname => [$salt, $min]) {
    $h = new Hashids($salt, $min);
    foreach ($inputs as $iname => $nums) {
        $id = $h->encode($nums);
        if ($h->decode($id) != $nums) {
            throw new Exception("round trip $cname $iname");
        }
        measure("$cname encode $iname", function (int $n) use ($h, $nums) {
            for ($i = 0; $i < $n; $i++) {
                $x = $h->encode($nums);
            }
        }, $loop);
        measure("$cname decode $iname", function (int $n) use ($h, $id) {
            for ($i = 0; $i < $n; $i++) {
                $x = $h->decode($id);
            }
        }, $loop);
    }
    $hid = $h->encodeHex($hex);
    if ($h->decodeHex($hid) !== $hex) {
        throw new Exception("hex round trip $cname");
    }
    measure("$cname encodeHex 24 hex", function (int $n) use ($h, $hex) {
        for ($i = 0; $i < $n; $i++) {
            $x = $h->encodeHex($hex);
        }
    }, $loop);
    measure("$cname decodeHex 24 hex", function (int $n) use ($h, $hid) {
        for ($i = 0; $i < $n; $i++) {
            $x = $h->decodeHex($hid);
        }
    }, $loop);
    // An object per call, as a web request makes one.
    measure("$cname new Hashids(...)", function (int $n) use ($salt, $min) {
        for ($i = 0; $i < $n; $i++) {
            $x = new Hashids($salt, $min);
        }
    }, $loop);
    measure("$cname new + encode 1 int", function (int $n) use ($salt, $min) {
        for ($i = 0; $i < $n; $i++) {
            $x = (new Hashids($salt, $min))->encode(12345);
        }
    }, $loop);
}
