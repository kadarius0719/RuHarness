<?php
// Stands in for Composer's vendor/autoload.php: maps hashids' two PSR-4 prefixes to the clone
// in the downloads folder (mounted at /dl), so its tests run from the PHPUnit single file.
spl_autoload_register(function (string $class): void {
    $map = ['Hashids\\Tests\\' => '/dl/libs/hashids/tests/', 'Hashids\\' => '/dl/libs/hashids/src/'];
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
