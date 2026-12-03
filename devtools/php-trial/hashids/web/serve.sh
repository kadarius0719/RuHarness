#!/bin/sh
# Part 5: one page from `php -S`, without and with preloading, fetched with curl.
#   devtools/php-trial/run.sh sh hashids/web/serve.sh
web=/trial/hashids/web
echo "== 1. no preload (the autoloader loads the drop-in, FFI::cdef in a request)"
php -S 127.0.0.1:8080 -t $web > /tmp/s1.log 2>&1 &
pid=$!; sleep 1
curl -s http://127.0.0.1:8080/index.php | sed 's/<[^>]*>//g' | grep -v '^$' | head -4
kill $pid
echo "== 2. preload: ffi.preload for the declarations, opcache.preload for the classes"
php -d opcache.enable=1 -d opcache.preload=$web/preload.php -d opcache.preload_user=www-data \
    -d ffi.preload=/trial/hashids/hashids.h -S 127.0.0.1:8081 -t $web > /tmp/s2.log 2>&1 &
pid=$!; sleep 1.5
curl -s http://127.0.0.1:8081/index.php
echo "-- a second request:"
curl -s http://127.0.0.1:8081/index.php | tail -2
kill $pid
echo "-- server log:"; grep -v 'Accepted\|Closing\|\[200\]' /tmp/s2.log | head -5
