<?php
// Part C: hashids per call in PHP. Part D: the same calls through RustHashids (Rust core
// behind FFI). Run: run.sh php php/bench_hashids.php  (add the -d opcache flags for the JIT run).
declare(strict_types=1);
require __DIR__ . '/autoload.php';
require __DIR__ . '/RustHashids.php';

use Hashids\Hashids;

$alpha = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890';
$configs = ['default' => ['', 0], 'salt+min16' => ['this is my salt', 16]];
$inputs = ['1 int' => [12345], '3 ints' => [1, 22, 333], 'large int' => [PHP_INT_MAX]];
mt_srand(7);
$varied = [];
for ($k = 0; $k < 1000; $k++) {
    $varied[] = mt_rand(1, 1_000_000);
}

echo '# Parts C and D: ', php_config(), "\n";
table_head('Loop cost');
$loop = empty_loop_ns();

foreach (['PHP hashids (part C)' => 'php', 'Rust core behind FFI (part D)' => 'rust'] as $title => $impl) {
    table_head($title);
    foreach ($configs as $cname => [$salt, $min]) {
        $h = $impl === 'php' ? new Hashids($salt, $min, $alpha) : new RustHashids($salt, $min, $alpha);
        foreach ($inputs as $iname => $nums) {
            $id = $h->encode($nums);
            if ($h->decode($id) !== $nums) {
                throw new Exception("round trip $impl $cname $iname");
            }
            measure("$cname encode $iname", function (int $n) use ($h, $nums) { for ($i = 0; $i < $n; $i++) { $x = $h->encode($nums); } }, $loop);
            measure("$cname decode $iname ('$id')", function (int $n) use ($h, $id) { for ($i = 0; $i < $n; $i++) { $x = $h->decode($id); } }, $loop);
        }
        // The same input over and over lets PHP's shuffle memo table answer every time; 1000
        // different numbers in turn is closer to real use (the table still warms up).
        $ids = array_map(fn ($v) => $h->encode($v), $varied);
        measure("$cname encode 1 int, 1000 different in turn", function (int $n) use ($h, $varied) {
            for ($i = 0; $i < $n; $i++) { $x = $h->encode($varied[$i % 1000]); }
        }, $loop);
        measure("$cname decode 1 int, 1000 different in turn", function (int $n) use ($h, $ids) {
            for ($i = 0; $i < $n; $i++) { $x = $h->decode($ids[$i % 1000]); }
        }, $loop);
    }
}
