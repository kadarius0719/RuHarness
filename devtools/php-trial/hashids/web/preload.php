<?php
// Part 5: opcache.preload script for a web server (`php -S` here). With ffi.enable=preload (PHP's
// default) a request may not call FFI::cdef or FFI::load, nor FFI's static helpers
// (FFI::string ...) unless the calling code was itself preloaded. So:
// (1) the C declarations come from `ffi.preload=/trial/hashids/hashids.h` (that header names the
//     scope "HASHIDS" and the library path); requests open it with FFI::scope('HASHIDS').
//     FFI::load() here instead is refused when the server runs as root, because preloading as
//     root needs opcache.preload_user, and FFI::load does not work with that setting;
// (2) this script preloads the drop-in class and the library interface it implements, so their
//     methods count as preloaded code.
require '/dl/libs/hashids/src/HashidsInterface.php';
require __DIR__ . '/../Hashids.php';
