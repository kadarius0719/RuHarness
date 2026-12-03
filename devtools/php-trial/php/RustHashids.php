<?php
// A day-one sketch of "hashids in Rust behind the same PHP interface": encode and decode go to
// the Rust core through FFI; anything the core does not handle (numeric strings, non-ASCII
// alphabets, numbers above PHP_INT_MAX, characters outside the alphabet) goes to the PHP class.
// Not a finished port: the constructor's exceptions are mirrored, encodeHex/decodeHex are PHP's.
declare(strict_types=1);

require_once __DIR__ . '/common.php';

use Hashids\Hashids;

final class RustHashids
{
    private FFI\CData $h;
    private ?Hashids $php = null;

    public function __construct(
        private string $salt = '',
        private int $minHashLength = 0,
        private string $alphabet = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890',
    ) {
        T::load();
        $err = T::$f->new('int32_t[1]');
        $this->h = T::$f->rt_hashids_new($salt, strlen($salt), $minHashLength, $alphabet, strlen($alphabet), $err);
        if (FFI::isNull($this->h)) {
            match ($err[0]) {
                1 => throw new InvalidArgumentException('The Hashids alphabet must contain at least 16 unique characters.'),
                2 => throw new InvalidArgumentException('The Hashids alphabet can\'t contain spaces.'),
                default => $this->php = new Hashids($salt, $minHashLength, $alphabet),
            };
        }
    }

    public function __destruct()
    {
        if (!FFI::isNull($this->h)) {
            T::$f->rt_hashids_free($this->h);
        }
    }

    private function php(): Hashids
    {
        return $this->php ??= new Hashids($this->salt, $this->minHashLength, $this->alphabet);
    }

    public function encode(...$numbers): string
    {
        if (1 === count($numbers) && is_array($numbers[0])) {
            $numbers = $numbers[0];
        }
        $n = 0;
        foreach ($numbers as $v) {
            if (!is_int($v) || $n === 64 || FFI::isNull($this->h)) {
                return $this->php()->encode($numbers);
            }
            T::$ibuf[$n++] = $v;
        }
        if ($n === 0) {
            return '';
        }
        $len = T::$f->rt_hashids_encode($this->h, T::$ibuf, $n, T::$buf, 4096);
        return $len < 0 ? $this->php()->encode($numbers) : FFI::string(T::$buf, $len);
    }

    public function decode(string $hash): array
    {
        if (FFI::isNull($this->h)) {
            return $this->php()->decode($hash);
        }
        $k = T::$f->rt_hashids_decode($this->h, $hash, strlen($hash), T::$ibuf, 64);
        if ($k < 0) {
            return $this->php()->decode($hash);
        }
        $r = [];
        for ($j = 0; $j < $k; $j++) {
            $r[] = T::$ibuf[$j];
        }
        return $r;
    }
}
