<?php

/**
 * PHP trial, day two: a drop-in for vinkla/hashids' class Hashids\Hashids, backed by Rust
 * (rust/, loaded through PHP's FFI). Same namespace, name, interface, constants, constructor and
 * public methods, parameter names included; load it instead of the library's src/Hashids.php
 * (autoload.php does). The library's other files (HashidsInterface, Math\*) stay the library's.
 *
 * What stays in PHP here, and why:
 * - the constructor's mb_detect_encoding / mb_convert_encoding calls and the math-extension
 *   check: the same calls as the original, so the same strings and the same exceptions;
 * - encode's argument handling and its ctype_digit check of every value: PHP's own casts, so the
 *   same warnings ("Array to string conversion") at the same moments;
 * - the deprecation notices PHP's `%` operator gives for a number past PHP_INT_MAX
 *   ("Implicit conversion from float-string ... loses precision"): Rust says which values the
 *   original fed to `%`, and this file feeds the same values to `%`, so PHP itself decides
 *   whether to notice (same level and message; the file and line are this file's);
 * - decodeHex's dechex() when a value is past PHP_INT_MAX: PHP's own TypeError.
 * Everything else (the alphabet set-up, shuffles, bcmath arithmetic, guards, minimum length,
 * decoding and its re-encode check, the hex chunks) is Rust.
 *
 * Handed to the original PHP class instead (counted in RustBridge::$fallbacks): a salt or
 * alphabet with a newline (the original's split helper glues "\n" to the character before it
 * and then indexes past its arrays with warnings), an id that is not valid UTF-8 and has a part
 * before the last long enough to decode past PHP_INT_MAX (the notice it gives depends on
 * mbstring's handling of broken bytes; shorter broken ids are a silent [] and stay in Rust), and
 * encode() of an array with string keys, keys beyond +-2^40, or objects.
 */

namespace Hashids;

use FFI;
use FFI\CData;
use InvalidArgumentException;
use RuntimeException;

/** @internal The FFI link to the Rust library, its reused buffers, and the counters. */
final class RustBridge
{
    public static FFI $f;
    public static CData $buf;   // char[4096]: results come back here
    public static CData $ibuf;  // int64_t[64]: ints go in and come back here
    public static CData $err;   // int32_t[1]
    public static CData $at;    // int64_t[1]
    public static int $calls = 0;
    public static int $fallbacks = 0;
    /** @var array<string, int> the fallbacks by reason */
    public static array $why = [];
    /** The original class, renamed and loaded only when a call is handed to it. */
    public static string $original = '/dl/libs/hashids/src/Hashids.php';
    private static bool $originalLoaded = false;

    public static function load(): void
    {
        if (ini_get('opcache.preload')) {
            try {
                self::$f = FFI::scope('HASHIDS');   // a web server: FFI::load in the preload script
            } catch (FFI\Exception) {
            }
        }
        if (!isset(self::$f)) {
            $header = preg_replace('/^#.*$/m', '', (string) file_get_contents(__DIR__ . '/hashids.h'));
            self::$f = FFI::cdef($header, __DIR__ . '/rust/target/release/libhashids_rs.so');
        }
        self::$buf = self::$f->new('char[4096]');
        self::$ibuf = self::$f->new('int64_t[64]');
        self::$err = self::$f->new('int32_t[1]');
        self::$at = self::$f->new('int64_t[1]');
    }

    /** A result longer than the shared buffer. */
    public static function take(CData $h, int $len): string
    {
        $b = self::$f->new("char[$len]");
        self::$f->hx_take($h, $b, $len);
        return FFI::string($b, $len);
    }

    public static function original(string $salt, int $minHashLength, string $alphabet): HashidsInterface
    {
        if (!self::$originalLoaded) {
            $code = (string) file_get_contents(self::$original);
            $code = str_replace('class Hashids implements', 'class HashidsPhpOriginal implements', $code);
            eval('?>' . $code);
            self::$originalLoaded = true;
        }
        return new HashidsPhpOriginal($salt, $minHashLength, $alphabet);
    }
}

/** @internal Frees a Rust handle when the last Hashids object using it goes. */
final class RustHandle
{
    public function __construct(private CData $h)
    {
    }

    public function __destruct()
    {
        RustBridge::$f->hx_free($this->h);
    }
}

class Hashids implements HashidsInterface
{
    public const GUARD_DIV = 12;
    public const SEP_DIV = 3.5;

    /** The Rust handle; null when the whole object is handed to the PHP class. */
    private ?CData $h = null;
    /** Owns the handle and frees it (so this class needs no __destruct or __clone of its own
     *  and shows the same public methods as the original; a clone shares the handle). */
    private ?RustHandle $owner = null;
    /** The original PHP class for these settings, made on the first call handed to it. */
    private ?HashidsInterface $php = null;
    /** @var array{string, int, string} the arguments as given (for the PHP class) */
    private array $given;

    /** @throws \InvalidArgumentException */
    public function __construct(
        string $salt = '',
        int $minHashLength = 0,
        string $alphabet = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890',
    ) {
        RustBridge::$calls++;
        $this->given = [$salt, $minHashLength, $alphabet];
        $s = mb_convert_encoding($salt, 'UTF-8', mb_detect_encoding($salt));
        $a = mb_convert_encoding($alphabet, 'UTF-8', mb_detect_encoding($alphabet));
        if (!extension_loaded('gmp') && !extension_loaded('bcmath')) {
            throw new RuntimeException('Missing math extension for Hashids, install either bcmath or gmp.');
        }
        isset(RustBridge::$f) || RustBridge::load();
        $h = RustBridge::$f->hx_new($s, strlen($s), $minHashLength, $a, strlen($a), RustBridge::$err);
        if ($h === null) {   // FFI gives a NULL pointer back as PHP's null
            match (RustBridge::$err[0]) {
                1 => throw new InvalidArgumentException('The Hashids alphabet must contain at least 16 unique characters.'),
                2 => throw new InvalidArgumentException('The Hashids alphabet can\'t contain spaces.'),
                default => $this->php('new: newline in salt or alphabet'),
            };
            return;
        }
        $this->h = $h;
        $this->owner = new RustHandle($h);
    }

    /** The original PHP class for this object's settings (a call handed back, counted). */
    private function php(string $why): HashidsInterface
    {
        RustBridge::$fallbacks++;
        RustBridge::$why[$why] = (RustBridge::$why[$why] ?? 0) + 1;
        return $this->php ??= RustBridge::original(...$this->given);
    }

    public function encode(...$numbers): string
    {
        RustBridge::$calls++;
        if ($this->h === null) {
            return $this->php('call on a handed-over object')->encode(...$numbers);
        }
        if (1 === count($numbers) && is_array($numbers[0])) {
            $numbers = $numbers[0];
        }
        if (!$numbers) {
            return '';
        }
        $ints = true;
        foreach ($numbers as $number) {
            if (is_int($number)) {
                if ($number < 0) {
                    return '';
                }
            } elseif (is_string($number)) {
                if (!ctype_digit($number)) {
                    return '';
                }
                $ints = false;
            } elseif (is_object($number)) {
                return $this->php('encode: an object value')->encode($numbers);
            } elseif (!ctype_digit((string) $number)) {
                return '';
            } else {
                $ints = false;   // true, or a float such as 1.0: PHP uses its string "1"
            }
        }
        if (!$ints || !array_is_list($numbers)) {
            return $this->encodeList($numbers);
        }
        $f = RustBridge::$f;
        $n = count($numbers);
        $ib = $n <= 64 ? RustBridge::$ibuf : $f->new("int64_t[$n]");
        $j = 0;
        foreach ($numbers as $v) {
            $ib[$j++] = $v;
        }
        $len = $f->hx_encode_ints($this->h, $ib, $n, RustBridge::$buf, 4096);
        return $len <= 4096 ? FFI::string(RustBridge::$buf, $len) : RustBridge::take($this->h, $len);
    }

    /** encode() of numeric strings (any length) or of an array with its own keys. */
    private function encodeList(array $numbers): string
    {
        $f = RustBridge::$f;
        $n = count($numbers);
        $keys = null;
        if (!array_is_list($numbers)) {
            $keys = $f->new("int64_t[$n]");
            $j = 0;
            foreach ($numbers as $k => $_) {
                if (!is_int($k) || $k > 1 << 40 || $k < -(1 << 40)) {
                    return $this->php('encode: a string key or a key past 2^40')->encode($numbers);
                }
                $keys[$j++] = $k;
            }
        }
        $parts = [];
        foreach ($numbers as $v) {
            $parts[] = (string) $v;
        }
        $digits = implode(',', $parts);
        $len = $f->hx_encode_list($this->h, $digits, strlen($digits), $keys, $n, RustBridge::$buf, 4096, RustBridge::$at);
        if ($len === -1) {
            throw new \DivisionByZeroError('Modulo by zero');
        }
        // The original runs `$number %= ...` on every value but the last (by key), up to the
        // element where it stopped; PHP's `%` notices a number past PHP_INT_MAX.
        $stop = $len === -2 ? RustBridge::$at[0] : $n - 1;
        $p = 0;
        foreach ($numbers as $k => $v) {
            if ($p++ > $stop) {
                break;
            }
            if (is_string($v) && strlen($v) > 18 && $k + 1 < $n) {
                $_ = $v % 1;
            }
        }
        if ($len === -2) {
            throw new \DivisionByZeroError('Modulo by zero');
        }
        if ($len < 0) {
            throw new \LogicException('hashids: the Rust core refused values PHP accepted');
        }
        return $len <= 4096 ? FFI::string(RustBridge::$buf, $len) : RustBridge::take($this->h, $len);
    }

    public function decode(string $hash): array
    {
        RustBridge::$calls++;
        return $this->decodeOne($hash);
    }

    private function decodeOne(string $hash): array
    {
        if ($this->h === null) {
            return $this->php('call on a handed-over object')->decode($hash);
        }
        $k = RustBridge::$f->hx_decode($this->h, $hash, strlen($hash), RustBridge::$ibuf, 64);
        if ($k >= 0) {
            $ib = RustBridge::$ibuf;
            $ret = [];
            for ($j = 0; $j < $k; $j++) {
                $ret[] = $ib[$j];
            }
            return $ret;
        }
        if ($k === -3) {
            return $this->php('decode: id not UTF-8')->decode($hash);
        }
        // Values past PHP_INT_MAX (returned as strings), and the notices the original's
        // re-encode check gives for them.
        $len = RustBridge::$f->hx_take($this->h, RustBridge::$buf, 4096);
        $text = $len <= 4096 ? FFI::string(RustBridge::$buf, $len) : RustBridge::take($this->h, $len);
        [$values, $noticed] = explode('|', $text, 2);
        if ($noticed !== '') {
            foreach (explode(',', $noticed) as $v) {
                $_ = $v % 1;
            }
        }
        $ret = [];
        if ($values !== '') {
            foreach (explode(',', $values) as $v) {
                $ret[] = $v[0] === 'i' ? (int) substr($v, 1) : substr($v, 1);
            }
        }
        return $ret;
    }

    public function encodeHex(string $str): string
    {
        RustBridge::$calls++;
        if ($this->h === null) {
            return $this->php('call on a handed-over object')->encodeHex($str);
        }
        $len = RustBridge::$f->hx_encode_hex($this->h, $str, strlen($str), RustBridge::$buf, 4096);
        return $len <= 4096 ? FFI::string(RustBridge::$buf, $len) : RustBridge::take($this->h, $len);
    }

    public function decodeHex(string $hash): string
    {
        RustBridge::$calls++;
        if ($this->h === null) {
            return $this->php('call on a handed-over object')->decodeHex($hash);
        }
        $len = RustBridge::$f->hx_decode_hex($this->h, $hash, strlen($hash), RustBridge::$buf, 4096);
        if ($len >= 0) {
            return $len <= 4096 ? FFI::string(RustBridge::$buf, $len) : RustBridge::take($this->h, $len);
        }
        if ($len === -3) {
            return $this->php('decodeHex: id not UTF-8')->decodeHex($hash);
        }
        $ret = '';
        foreach ($this->decodeOne($hash) as $number) {
            $ret .= mb_substr(dechex($number), 1);
        }
        return $ret;
    }
}
