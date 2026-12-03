<?php
// Stands in for Composer's vendor/autoload.php, with a choice of Hashids\Hashids:
//   HASHIDS_IMPL=rust        the Rust-backed drop-in (./Hashids.php) for Hashids\Hashids and
//                            the library's own files for everything else (the default);
//   HASHIDS_IMPL=<src dir>   every Hashids\ class from that folder (the original, or a copy
//                            with a planted bug).
// HASHIDS_COUNT=1 prints, at exit, how many calls the drop-in took and how many it handed to
// the original PHP class.
$impl = getenv('HASHIDS_IMPL') ?: 'rust';
$src = $impl === 'rust' ? '/dl/libs/hashids/src/' : rtrim($impl, '/') . '/';
spl_autoload_register(function (string $class) use ($impl, $src): void {
    if ($impl === 'rust' && $class === 'Hashids\\Hashids') {
        require __DIR__ . '/Hashids.php';
        return;
    }
    $map = ['Hashids\\Tests\\' => '/dl/libs/hashids/tests/', 'Hashids\\' => $src];
    foreach ($map as $prefix => $dir) {
        if (str_starts_with($class, $prefix)) {
            $file = $dir . str_replace('\\', '/', substr($class, strlen($prefix))) . '.php';
            if (is_file($file)) {
                require $file;
            }
            return;
        }
    }
});
if ($impl === 'rust' && getenv('HASHIDS_COUNT')) {
    register_shutdown_function(function (): void {
        if (class_exists('Hashids\\RustBridge', false)) {
            fprintf(STDERR, "drop-in: %d calls, %d handed to the PHP class\n",
                \Hashids\RustBridge::$calls, \Hashids\RustBridge::$fallbacks);
            foreach (\Hashids\RustBridge::$why as $why => $n) {
                fprintf(STDERR, "  %4d  %s\n", $n, $why);
            }
        }
    });
}
