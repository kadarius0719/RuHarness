<?php
// Part 5: one page served by `php -S`, using the Rust-backed Hashids\Hashids (preloaded by
// preload.php; no autoloader needed).
use Hashids\Hashids;

// Without preloading, the autoloader brings the class in (and FFI then refuses, see RESULTS.md).
class_exists(Hashids::class, false) || require '/trial/hashids/autoload.php';

$h = new Hashids('this is my salt', 16);
$id = $h->encode(1, 22, 333);
header('Content-Type: text/plain');
echo 'SAPI ', PHP_SAPI, ', ffi.enable=', ini_get('ffi.enable'), "\n";
echo "encode(1, 22, 333) = $id\n";
echo 'decode = ', json_encode($h->decode($id)), "\n";
echo 'encodeHex(507f1f77bcf86cd799439011) = ', $h->encodeHex('507f1f77bcf86cd799439011'), "\n";
echo 'calls ', \Hashids\RustBridge::$calls, ', handed to PHP ', \Hashids\RustBridge::$fallbacks, "\n";
