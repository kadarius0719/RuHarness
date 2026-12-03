<?php
// The test program (the judge's "driver", in PHP): calls hashids' public interface with a
// designed set of inputs and prints every result on its own line, in a fixed text form:
//   <n> <call> => <value>          the returned value, type and content (bytes outside
//                                  printable ASCII as \xHH)
//   <n> <call> => throws <Class>: <message>
//      notice <LEVEL>: <message>   each warning/notice/deprecation PHP raised during the call
// Nothing in it varies from run to run. Which Hashids\Hashids it tests is the autoloader's
// choice (HASHIDS_IMPL, see autoload.php): run it on the original and on the drop-in and
// compare the outputs byte for byte.
//   run.sh sh -c 'HASHIDS_IMPL=/dl/libs/hashids/src php hashids/test_program.php > a.txt'
//   run.sh sh -c 'HASHIDS_IMPL=rust php hashids/test_program.php > b.txt'
// With the argument "nomath" (run under `php -n -d extension=ffi`, so no bcmath) it only
// constructs one object, to show the missing-math-extension exception.
require __DIR__ . '/autoload.php';

use Hashids\Hashids;
use Hashids\HashidsInterface;

const LEVELS = [E_WARNING => 'E_WARNING', E_NOTICE => 'E_NOTICE', E_DEPRECATED => 'E_DEPRECATED',
    E_USER_WARNING => 'E_USER_WARNING', E_USER_NOTICE => 'E_USER_NOTICE', E_USER_DEPRECATED => 'E_USER_DEPRECATED'];
$GLOBALS['notices'] = [];
set_error_handler(function (int $no, string $msg): bool {
    $GLOBALS['notices'][] = (LEVELS[$no] ?? "E_$no") . ': ' . $msg;
    return true;
});

function esc(string $s): string
{
    $o = '';
    for ($i = 0, $n = strlen($s); $i < $n; $i++) {
        $c = $s[$i];
        $b = ord($c);
        $o .= ($b >= 0x20 && $b < 0x7f && $c !== '"' && $c !== '\\') ? $c : sprintf('\\x%02x', $b);
    }
    return $o;
}

function show(mixed $v): string
{
    return match (true) {
        $v === null => 'null',
        is_bool($v) => $v ? 'true' : 'false',
        is_int($v) => "int($v)",
        is_float($v) => 'float(' . var_export($v, true) . ')',
        is_string($v) => 'string(' . strlen($v) . ') "' . esc($v) . '"',
        is_array($v) => 'array(' . count($v) . ') [' . implode(', ', array_map(
            fn ($k) => (is_int($k) ? $k : '"' . esc($k) . '"') . ' => ' . show($v[$k]), array_keys($v))) . ']',
        is_object($v) => 'object(' . get_class($v) . ')',
        default => gettype($v),
    };
}

$GLOBALS['case'] = 0;
/** Runs one call, prints its line (and its notices); returns the value or null if it threw. */
function call(string $label, callable $f): mixed
{
    $GLOBALS['notices'] = [];
    $n = ++$GLOBALS['case'];
    try {
        $r = $f();
        $line = show($r);
    } catch (Throwable $e) {
        $r = null;
        $line = 'throws ' . get_class($e) . ': ' . esc($e->getMessage());
    }
    echo "$n ", esc($label), " => $line\n";
    foreach ($GLOBALS['notices'] as $m) {
        echo '   notice ', esc($m), "\n";
    }
    return $r;
}

/** A short printable form of an input value for the label. */
function lab(mixed $v): string
{
    if (is_string($v)) {
        return strlen($v) > 40 ? '"' . substr($v, 0, 12) . '..."(' . strlen($v) . ')' : "\"$v\"";
    }
    return show($v);
}

if (($argv[1] ?? '') === 'nomath') {
    call('new Hashids() without bcmath or gmp', fn () => new Hashids());
    exit(0);
}

// --- The interface itself -----------------------------------------------------------------
$rc = new ReflectionClass(Hashids::class);
call('class', fn () => [$rc->getName(), $rc->isFinal(), $rc->isAbstract(), $rc->getInterfaceNames()]);
call('public constants', fn () => $rc->getConstants(ReflectionClassConstant::IS_PUBLIC));
foreach ($rc->getMethods(ReflectionMethod::IS_PUBLIC) as $m) {
    call('method ' . $m->getName(), fn () => [
        (string) $m->getReturnType(),
        $m->isStatic(),
        array_map(fn (ReflectionParameter $p) => [
            $p->getName(), (string) $p->getType(), $p->isVariadic(),
            $p->isDefaultValueAvailable() ? $p->getDefaultValue() : '(none)'], $m->getParameters()),
    ]);
}

// --- The constructor's errors -------------------------------------------------------------
$bad = [
    ['', 0, '1234567890'], ['', 0, ''], ['', 0, 'a cdefghijklmnopqrstuvwxyz'], ['', 0, 'abcdefghijklmno'],
    ['', 0, 'aabbccddeeffgghhiijjkkllmmnnoo'], ['', 0, ' abc'], ['', 0, 'abcdefghijklmnop '],
    ['', 0, 'áàãăâeéèêiíìĩoó'], ['', 0, "abcdefghijklmn\xff\xfe"], ['', 0, "abcdefghijklmnop\x00"],
    ['salt', 3, "abcdefghijklm\nnop"],
];
foreach ($bad as [$s, $m, $a]) {
    call('new(' . lab($s) . ", $m, " . lab($a) . ')', fn () => new Hashids($s, $m, $a) instanceof HashidsInterface);
}
call('new(minHashLength: "abc")', fn () => new Hashids('', 'abc'));
call('new(minHashLength: "7")', fn () => (new Hashids('', '7'))->encode(1));
call('new(minHashLength: 7.5)', fn () => (new Hashids('', 7.5))->encode(1));
call('new(named alphabet)', fn () => (new Hashids(alphabet: 'abcdefghijklmnopqrstuvwxyz'))->encode(1, 2));
call('new(named minHashLength)', fn () => (new Hashids(minHashLength: 12))->encode(3));
call('new(unknown named)', fn () => new Hashids(foo: 1));

// --- Settings -------------------------------------------------------------------------------
$big60 = '123456789012345678901234567890123456789012345678901234567890';
$settings = [
    'default' => [],
    'salt' => ['this is my salt'],
    'salt+min16' => ['this is my salt', 16],
    'custom' => ['this is my salt', 30, 'xzal86grmb4jhysfoqp3we7291kuct5iv0nd'],
    'min1' => ['', 1],
    'min-5' => ['', -5],
    'min100' => ['pepper', 100],
    'shortest alphabet' => ['', 0, '0123456789abcdef'],
    'shortest alphabet+salt' => ['salt', 8, 'fedcba9876543210'],
    'no separators' => ['', 0, 'abdegjklmnopqrvwxyzABDEGJKLMNOPQRVWXYZ1234567890'],
    'separators only' => ['', 0, 'cCsSfFhHuUiItT01'],
    'separators only+salt' => ['0', 3, 'cCsSfFhHuUiItT01'],
    // Added after the planted-bug run: exactly 3 letters that are not separators (the
    // constructor's `mb_strlen($this->alphabet) < 3` boundary).
    'three non-separators' => ['', 0, 'cfhistuCFHISTxyz'],
    'duplicates' => ['', 0, 'aabbccddeeffgghhiijjkkllmmnnoopp'],
    'punctuation' => ['`~!@#$%^&*()-_=+\\|\'";:/?.>,<{[}]', 10, 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890`~!@#$%^&*()-_=+\\|\'";:/?.>,<{[}]'],
    'spaces salt' => ['   '],
    'vietnamese' => ['世界', 0, 'áàãăâeéèêiíìĩoóòõôơuúùũưyýỳđ'],
    'cjk min9' => ['', 9, '零0一1二2三3四4五5六6七7七8八9九'],
    'emoji' => ['🔑', 5, '😀😁😂🤣😃😄😅😆😉😊😋😎😍😘🥰😗😙😚'],
    'tab in alphabet' => ['', 0, "\tabcdefghijklmnopq"],
    'nul in salt' => ["a\0b"],
    'latin-1 salt' => ["caf\xe9", 4],
    'broken utf-8 alphabet' => ['', 0, "abcdefghijklmnop\xff\xfe"],
    'newline salt' => ["line1\nline2"],
    'newline alphabet' => ['', 0, "abcdefghijklmnopqrstuvwxyz\n"],
];

$values = [
    '0' => [0], '1' => [1], '12345' => [12345], '[1,2,3]' => [[1, 2, 3]], '1,2,3' => [1, 2, 3],
    'PHP_INT_MAX' => [PHP_INT_MAX], '"PHP_INT_MAX"' => ['9223372036854775807'],
    '"PHP_INT_MAX+1"' => ['9223372036854775808'], '"2^64-1"' => ['18446744073709551615'],
    '60 digits' => [$big60], '[60 digits, 1]' => [[$big60, 1]], '["2^63", 5]' => [['9223372036854775808', 5]],
    '"007"' => ['007'], '-1' => [-1], '[1,-1]' => [[1, -1]], '"abc"' => ['abc'], '"12a"' => ['12a'],
    '""' => [''], 'null' => [null], '[]' => [[]], '()' => [], 'true' => [true], 'false' => [false],
    '1.0' => [1.0], '1.5' => [1.5], '[[1]]' => [[[1]]], '[5=>1,9=>2]' => [[5 => 1, 9 => 2]],
    '[1=>3]' => [[1 => 3]], '["a"=>1]' => [['a' => 1]], '[-100=>5]' => [[-100 => 5]],
    '[-200=>1,-201=>2]' => [[-200 => 1, -201 => 2]], '1..20' => [range(1, 20)],
    '12 fives' => [array_fill(0, 12, 5)], '0,0,0' => [0, 0, 0], '[" 12"]' => [[' 12']],
    '["1",2,"3"]' => [['1', 2, '3']],
    '[2^64-1, 2^64-1, 7]' => [['18446744073709551615', '18446744073709551615', 7]],
    '1e3 ints' => [[1000, 1001, 1002, 999999999999, 0]],
];
// Settings past the first two get a shorter list, to keep the output readable.
$short = ['0', '1', '12345', '1,2,3', 'PHP_INT_MAX', '"2^64-1"', '60 digits', '[60 digits, 1]', '-1', '"abc"', '1..20'];

$objects = [];
foreach ($settings as $name => $args) {
    $h = call("new [$name]", fn () => new Hashids(...$args));
    if ($h === null) {
        continue;
    }
    $objects[$name] = $h;
    $ids = [];
    foreach ($values as $vname => $args2) {
        if (!in_array($vname, $short, true) && !in_array($name, ['default', 'salt+min16'], true)) {
            continue;
        }
        $id = call("[$name] encode($vname)", fn () => $h->encode(...$args2));
        if (is_string($id) && $id !== '') {
            $ids[$vname] = $id;
        }
    }
    // Decode each id, then mangled forms of it.
    foreach ($ids as $vname => $id) {
        call("[$name] decode(id of $vname)", fn () => $h->decode($id));
    }
    $first = $ids['1,2,3'] ?? reset($ids);
    $long = $ids['1..20'] ?? $first;
    $chars = mb_str_split($first);
    $mangled = [
        'last char dropped' => mb_substr($first, 0, -1),
        'first char dropped' => mb_substr($first, 1),
        'reversed' => implode('', array_reverse($chars)),
        'doubled' => $first . $first,
        'extra char' => $first . $chars[0],
        'two chars swapped' => count($chars) > 2 ? $chars[1] . $chars[0] . implode('', array_slice($chars, 2)) : $first,
        'padded with spaces' => "  $first  ",
        'tab and newline around' => "\t$first\n",
        'space inside' => mb_substr($first, 0, 2) . ' ' . mb_substr($first, 2),
        'newline inside' => mb_substr($first, 0, 2) . "\n" . mb_substr($first, 2),
        'upper-cased' => strtoupper($first),
        'with !' => $first . '!',
        'with é' => 'é' . $first,
        'not UTF-8' => $first . "\xff",
        'long id cut in half' => mb_substr($long, 0, intdiv(mb_strlen($long), 2)),
        'long id, middle char removed' => mb_substr($long, 0, 10) . mb_substr($long, 11),
    ];
    foreach ($mangled as $what => $m) {
        call("[$name] decode($what)", fn () => $h->decode($m));
    }
    foreach (['', '0', ' ', '00', 'f', 'a', '!!!', "\x00", 'gY', 'o2fXhV', 'jvNx4BjM5KYjv', 'zXVjmzBamYlqX',
        'abcdefghcijklmnopqrstuvwxyzcABCDEFGHIJKLMNOPfQRSTUVWXYZ', str_repeat('zZ9', 30)] as $lit) {
        call("[$name] decode(" . lab($lit) . ')', fn () => $h->decode($lit));
    }
    // Hex.
    $hexes = ['', '0', 'f', '00', 'deadbeef', 'DEADBEEF', 'abcdef123456', '507f1f77bcf86cd799439011', 'abc',
        'xyz', '12g4', ' ab', 'ab ', str_repeat('f', 60), str_repeat('0', 24), '0x1f'];
    $hexIds = [];
    foreach ($hexes as $x) {
        $hid = call("[$name] encodeHex(" . lab($x) . ')', fn () => $h->encodeHex($x));
        if (is_string($hid) && $hid !== '') {
            $hexIds[$x] = $hid;
        }
    }
    foreach ($hexIds as $x => $hid) {
        call("[$name] decodeHex(id of " . lab($x) . ')', fn () => $h->decodeHex($hid));
    }
    foreach (['' => '', 'mangled' => ($hexIds['deadbeef'] ?? 'x') . 'a', 'not UTF-8' => "ab\xc3",
        'id of 0' => $ids['0'] ?? '', 'id of 2^64-1' => $ids['"2^64-1"'] ?? '',
        'id of [60 digits, 1]' => $ids['[60 digits, 1]'] ?? ''] as $what => $hid) {
        call("[$name] decodeHex($what)", fn () => $h->decodeHex($hid));
    }
}

// --- Across objects -------------------------------------------------------------------------
$a = new Hashids('salt A');
$b = new Hashids('salt B');
$idA = $a->encode(1, 2, 3);
call('id from salt A decoded with salt B', fn () => $b->decode($idA));
call('id from salt A decoded with salt A', fn () => $a->decode($idA));
call('default id decoded by custom', fn () => $objects['custom']->decode($objects['default']->encode(5)));
$c = clone $a;
unset($a);
call('clone, original freed', fn () => [$c->encode(7), $c->decode($idA)]);
call('two clones', fn () => [(clone $c)->encode(8), (clone $c)->encode(8)]);
bcscale(2);
call('bcscale(2): encode', fn () => (new Hashids('this is my salt', 12))->encode(1));
call('bcscale(2): decode', fn () => (new Hashids('this is my salt', 12))->decode('DngB0NV05ev1'));
bcscale(0);
// Added after the planted-bug run: every minimum length from 0 to 60 (one of them makes the
// padding loop overshoot by exactly one character, the `$excess > 0` boundary).
foreach (range(0, 60) as $min) {
    $id = call("min $min encode(1)", fn () => (new Hashids('', $min))->encode(1));
    call("min $min decode", fn () => (new Hashids('', $min))->decode((string) $id));
}
call('min1000 encode length', fn () => mb_strlen((new Hashids('', 1000))->encode(1, 2, 3)));
call('min1000 round trip', fn () => ($h = new Hashids('x', 1000)) && $h->decode($h->encode(4, 5)) === [4, 5]);
echo "cases: {$GLOBALS['case']}\n";
