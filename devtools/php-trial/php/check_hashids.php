<?php
// Does the Rust core give byte-for-byte what PHP's hashids gives? Random inputs, several
// settings, encode and decode, plus decoding of mangled ids. Exits 1 on the first difference.
declare(strict_types=1);
require __DIR__ . '/autoload.php';
require __DIR__ . '/RustHashids.php';

use Hashids\Hashids;

mt_srand(20261202);
$configs = [
    ['', 0, 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890'],
    ['this is my salt', 16, 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890'],
    ['this is my salt', 30, 'xzal86grmb4jhysfoqp3we7291kuct5iv0nd'],
    ['0', 0, 'cCsSfFhHuUiItT01'],
    ['`~!@#$%^&*()-_=+\\|\'";:/?.>,<{[}]', 100, 'abdegjklmnopqrSF'],
    ['   ', 1000, 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890`~!@#$%^&*()-_=+\\|\'";:/?.>,<{[}]'],
];
$checked = 0;
foreach ($configs as [$salt, $min, $alpha]) {
    $p = new Hashids($salt, $min, $alpha);
    $r = new RustHashids($salt, $min, $alpha);
    for ($t = 0; $t < 3000; $t++) {
        $k = mt_rand(1, 6);
        $nums = [];
        for ($j = 0; $j < $k; $j++) {
            $nums[] = match (mt_rand(0, 3)) {
                0 => mt_rand(0, 100),
                1 => mt_rand(0, 1_000_000),
                2 => mt_rand(0, PHP_INT_MAX),
                3 => PHP_INT_MAX - mt_rand(0, 3),
            };
        }
        $a = $p->encode($nums);
        $b = $r->encode($nums);
        if ($a !== $b) {
            fwrite(STDERR, "encode differs for [" . implode(',', $nums) . "] salt '$salt' min $min: PHP '$a' Rust '$b'\n");
            exit(1);
        }
        $mangled = [$a, ' ' . $a . "\n", substr($a, 1), strrev($a), $a . substr($alpha, mt_rand(0, 15), 1), '0', ''];
        foreach ($mangled as $id) {
            $da = $p->decode($id);
            $db = $r->decode($id);
            if ($da !== $db) {
                fwrite(STDERR, "decode differs for '$id' salt '$salt' min $min: PHP " . json_encode($da) . ' Rust ' . json_encode($db) . "\n");
                exit(1);
            }
        }
        $checked++;
    }
}
echo "same results: $checked number lists x (1 encode + 7 decodes) over ", count($configs), " settings\n";
