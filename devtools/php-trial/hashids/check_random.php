<?php
// Random cross-check: the drop-in against the original class in one process (the original is
// loaded under another name, as the drop-in's fallback loads it), on random numbers, numeric
// strings, ids, mangled ids, random characters and random bytes, hex strings; each result and
// every notice raised must be the same. Exits 1 at the first difference.
//   run.sh sh -c 'HASHIDS_COUNT=1 php hashids/check_random.php [cases per setting]'
require __DIR__ . '/autoload.php';

use Hashids\Hashids;
use Hashids\RustBridge;

$per = (int) ($argv[1] ?? 2000);
mt_srand(20261202);
$GLOBALS['n'] = [];
set_error_handler(function (int $no, string $msg): bool {
    $GLOBALS['n'][] = "$no $msg";
    return true;
});

function outcome(callable $f): string
{
    $GLOBALS['n'] = [];
    try {
        $r = var_export($f(), true);
    } catch (Throwable $e) {
        $r = 'throws ' . get_class($e) . ': ' . $e->getMessage();
    }
    return $r . ' | ' . implode(' / ', $GLOBALS['n']);
}

$checked = 0;
function same(string $what, callable $orig, callable $rust): void
{
    $a = outcome($orig);
    $b = outcome($rust);
    if ($a !== $b) {
        echo "DIFFERENT: $what\n  original: $a\n  drop-in:  $b\n";
        exit(1);
    }
    $GLOBALS['checked']++;
}

function rnd_digits(int $max): string
{
    $s = (string) mt_rand(1, 9);
    for ($i = mt_rand(0, $max); $i > 0; $i--) {
        $s .= mt_rand(0, 9);
    }
    return $s;
}

function rnd_number(): int|string
{
    return match (mt_rand(0, 7)) {
        0 => mt_rand(0, 100),
        1 => mt_rand(0, 1_000_000),
        2 => mt_rand(0, PHP_INT_MAX),
        3 => (string) mt_rand(0, 1_000_000),
        4 => '00' . mt_rand(0, 999),
        5 => rnd_digits(25),
        6 => rnd_digits(60),
        default => (string) (PHP_INT_MAX - mt_rand(0, 5)) . (mt_rand(0, 1) ? '' : (string) mt_rand(0, 9)),
    };
}

$settings = [
    ['', 0, 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890'],
    ['this is my salt', 16, 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890'],
    ['this is my salt', 30, 'xzal86grmb4jhysfoqp3we7291kuct5iv0nd'],
    ['0', 0, 'cCsSfFhHuUiItT01'],
    ['salt', 5, '0123456789abcdef'],
    ['`~!@#$%^&*()-_=+\\|\'";:/?.>,<{[}]', 100, 'abdegjklmnopqrSF'],
    ['   ', 0, 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890`~!@#$%^&*()-_=+\\|\'";:/?.>,<{[}]'],
    ['世界', 0, 'áàãăâeéèêiíìĩoóòõôơuúùũưyýỳđ'],
    ['', 9, '零0一1二2三3四4五5六6七7七8八9九'],
    ['🔑', 3, '😀😁😂🤣😃😄😅😆😉😊😋😎😍😘🥰😗😙😚?'],
    ['?', 0, 'abcdefghijklmnop?'],
];

foreach ($settings as [$salt, $min, $alpha]) {
    $r = new Hashids($salt, $min, $alpha);
    $p = RustBridge::original($salt, $min, $alpha);
    $chars = mb_str_split($alpha . 'cfhistuCFHISTU');
    for ($t = 0; $t < $per; $t++) {
        $nums = [];
        for ($j = mt_rand(1, 6); $j > 0; $j--) {
            $nums[] = rnd_number();
        }
        if (mt_rand(0, 30) === 0) {
            $nums[mt_rand(0, count($nums) - 1)] = mt_rand(0, 1) ? -mt_rand(1, 9) : 'x' . mt_rand(0, 9);
        }
        same('encode ' . json_encode($nums), fn () => $p->encode($nums), fn () => $r->encode($nums));
        $id = $p->encode($nums);
        $cs = mb_str_split($id);
        $tries = [$id, " $id\t", mb_substr($id, 0, -1), mb_substr($id, 1), implode('', array_reverse($cs)), $id . $chars[mt_rand(0, count($chars) - 1)]];
        if ($cs) {
            $k = mt_rand(0, count($cs) - 1);
            $cs[$k] = $chars[mt_rand(0, count($chars) - 1)];
            $tries[] = implode('', $cs);
        }
        $s = '';
        for ($j = mt_rand(1, 40); $j > 0; $j--) {
            $s .= $chars[mt_rand(0, count($chars) - 1)];
        }
        $tries[] = $s;
        $b = '';
        for ($j = mt_rand(1, 12); $j > 0; $j--) {
            $b .= mt_rand(0, 3) ? $chars[mt_rand(0, count($chars) - 1)] : chr(mt_rand(0x80, 0xff));
        }
        $tries[] = $b;
        foreach ($tries as $x) {
            same('decode ' . bin2hex($x), fn () => $p->decode($x), fn () => $r->decode($x));
        }
        $hex = '';
        for ($j = mt_rand(0, 60); $j > 0; $j--) {
            $hex .= '0123456789abcdefABCDEF'[mt_rand(0, 21)];
        }
        if (mt_rand(0, 20) === 0) {
            $hex .= 'g';
        }
        same("encodeHex $hex", fn () => $p->encodeHex($hex), fn () => $r->encodeHex($hex));
        $hid = $p->encodeHex($hex);
        foreach ([$hid, mb_substr($hid, 0, -1), $s, $id] as $x) {
            same('decodeHex ' . bin2hex($x), fn () => $p->decodeHex($x), fn () => $r->decodeHex($x));
        }
    }
}
echo "same on all $checked calls (", count($settings), " settings, $per rounds each)\n";
