<?php
// Planted bugs, the judge's way (crates/harness-scan/src/mutate.rs), for PHP: every mutation
// site of hashids' src/Hashids.php, one bug per copy, mechanically. For each copy that still
// loads (`php -l`): does the test program's output differ from the original's (caught)? And
// does the library's own PHPUnit suite fail on it (caught)? A run that does not end within the
// time limit counts as caught (the original's runs end in well under a second).
//
//   run.sh php hashids/plant.php                   all sites, both checks; scratch under
//                                                  /dl/work/plant (never committed)
//   run.sh php hashids/plant.php --list            print the sites only
//
// Operators (as the C judge's, plus three marked PHP):
//   arith          binary + - * / %          +<->-  *->/  /->*  %->*
//   relational     < <= > >= == != === !==   <-><=  >-> >=  ==<->!=  ===<->!==
//   logical        && ||                     &&<->||
//   literal        integer literal           n -> n+1
//   literal-zero   integer literal, n != 0   n -> 0
//   not-delete     !x                        x
//   cast-delete    (int)x (string)x          x
//   string-literal first character of a string literal in a body, when a letter or digit:
//                  the next one (z->a, Z->A, 9->0)
//   compound (PHP) += -= %=                  +=<->-=  %=->*=
//   statement-delete (PHP) a statement that starts with a variable (an assignment or a
//                  method call for its effect): removed
// Scope: method bodies only (the signature and parameter defaults never), plus integer
// literals of class constants (the C judge's table elements).

$lib = '/dl/libs/hashids/src';
$src = file_get_contents("$lib/Hashids.php");
$tokens = token_get_all($src);
$text = fn ($t) => is_array($t) ? $t[1] : $t;
$id = fn ($t) => is_array($t) ? $t[0] : $t;
$line = function (int $i) use ($tokens): int {
    for ($j = $i; $j >= 0; $j--) {
        if (is_array($tokens[$j])) {
            return $tokens[$j][2] + substr_count(implode('', array_map(fn ($t) => is_array($t) ? $t[1] : $t, array_slice($tokens, $j, $i - $j))), "\n");
        }
    }
    return 1;
};

/** Index of the previous token that is not whitespace or a comment. */
$prev = function (int $i) use ($tokens, $id): ?int {
    for ($j = $i - 1; $j >= 0; $j--) {
        if (!in_array($id($tokens[$j]), [T_WHITESPACE, T_COMMENT, T_DOC_COMMENT], true)) {
            return $j;
        }
    }
    return null;
};
$next = function (int $i) use ($tokens, $id): ?int {
    for ($j = $i + 1; $j < count($tokens); $j++) {
        if (!in_array($id($tokens[$j]), [T_WHITESPACE, T_COMMENT, T_DOC_COMMENT], true)) {
            return $j;
        }
    }
    return null;
};
$valueEnd = fn ($t) => in_array($id($t), [T_VARIABLE, T_LNUMBER, T_DNUMBER, T_CONSTANT_ENCAPSED_STRING, T_STRING, ')', ']'], true);

$mutants = [];   // [start, end (exclusive token index), replacement, operator, from]
$add = function (int $start, int $end, string $with, string $op) use (&$mutants, $tokens, $text) {
    $from = implode('', array_map($text, array_slice($tokens, $start, $end - $start)));
    $mutants[] = [$start, $end, $with, $op, $from];
};

$depth = 0;
$bodyDepth = null;     // depth inside the current method body
$pendingFn = false;
$inConst = false;
$paren = 0;
$swaps = [
    '+' => ['arith', '-'], '-' => ['arith', '+'], '*' => ['arith', '/'], '/' => ['arith', '*'], '%' => ['arith', '*'],
    '<' => ['relational', '<='], '>' => ['relational', '>='],
    T_IS_SMALLER_OR_EQUAL => ['relational', '<'], T_IS_GREATER_OR_EQUAL => ['relational', '>'],
    T_IS_EQUAL => ['relational', '!='], T_IS_NOT_EQUAL => ['relational', '=='],
    T_IS_IDENTICAL => ['relational', '!=='], T_IS_NOT_IDENTICAL => ['relational', '==='],
    T_BOOLEAN_AND => ['logical', '||'], T_BOOLEAN_OR => ['logical', '&&'],
    T_PLUS_EQUAL => ['compound', '-='], T_MINUS_EQUAL => ['compound', '+='], T_MOD_EQUAL => ['compound', '*='],
];
foreach ($tokens as $i => $t) {
    $k = $id($t);
    $inBody = $bodyDepth !== null && $depth >= $bodyDepth;
    if ($k === T_FUNCTION) {
        $pendingFn = true;
    } elseif ($k === T_CONST) {
        $inConst = true;
    } elseif ($k === ';') {
        $pendingFn = $pendingFn && false;
        $inConst = false;
    }
    if ($k === '{' || $k === T_CURLY_OPEN || $k === T_DOLLAR_OPEN_CURLY_BRACES) {
        $depth++;
        if ($pendingFn && $k === '{') {
            $bodyDepth = $depth;
            $pendingFn = false;
        }
        continue;
    }
    if ($k === '}') {
        $depth--;
        if ($bodyDepth !== null && $depth < $bodyDepth) {
            $bodyDepth = null;
        }
        continue;
    }
    if ($k === T_LNUMBER && ($inBody || $inConst)) {
        $n = (int) $t[1];
        $add($i, $i + 1, (string) ($n + 1), 'literal');
        if ($n !== 0) {
            $add($i, $i + 1, '0', 'literal-zero');
        }
        continue;
    }
    if (!$inBody) {
        continue;
    }
    if ($k === '(') {
        $paren++;
    } elseif ($k === ')') {
        $paren--;
    }
    if (isset($swaps[$k])) {
        $p = $prev($i);
        if (in_array($k, ['+', '-'], true) && ($p === null || !$valueEnd($tokens[$p]))) {
            continue;   // unary
        }
        [$op, $with] = $swaps[$k];
        $add($i, $i + 1, $with, $op);
    } elseif ($k === '!') {
        $add($i, $i + 1, '', 'not-delete');
    } elseif ($k === T_INT_CAST || $k === T_STRING_CAST) {
        $add($i, $i + 1, '', 'cast-delete');
    } elseif ($k === T_CONSTANT_ENCAPSED_STRING && strlen($t[1]) > 2 && ctype_alnum($t[1][1])) {
        $c = $t[1][1];
        $nc = match (true) { $c === 'z' => 'a', $c === 'Z' => 'A', $c === '9' => '0', default => chr(ord($c) + 1) };
        $add($i, $i + 1, $t[1][0] . $nc . substr($t[1], 2), 'string-literal');
    } elseif ($k === T_VARIABLE && $paren === 0) {
        $p = $prev($i);
        if ($p !== null && in_array($id($tokens[$p]), [';', '{', '}'], true)) {
            // A statement that starts with a variable: up to its ';' at the same nesting.
            $d = 0;
            for ($j = $i; $j < count($tokens); $j++) {
                $kk = $id($tokens[$j]);
                $d += in_array($kk, ['(', '[', '{'], true) ? 1 : (in_array($kk, [')', ']', '}'], true) ? -1 : 0);
                if ($kk === ';' && $d === 0) {
                    break;
                }
            }
            $span = implode('', array_map($text, array_slice($tokens, $i, $j + 1 - $i)));
            $add($i, $j + 1, str_repeat("\n", substr_count($span, "\n")) . ';', 'statement-delete');
        }
    }
}

function apply(array $tokens, array $m): string
{
    [$start, $end, $with] = $m;
    $o = '';
    foreach ($tokens as $i => $t) {
        if ($i === $start) {
            $o .= $with;
        }
        if ($i >= $start && $i < $end) {
            continue;
        }
        $o .= is_array($t) ? $t[1] : $t;
    }
    return $o;
}

$lineOf = fn (array $m) => $line($m[0]);
if (in_array('--list', $argv, true)) {
    foreach ($mutants as $n => $m) {
        printf("%3d  line %3d  %-16s %s  ->  %s\n", $n + 1, $lineOf($m), $m[3], trim($m[4]), trim($m[2]) === '' ? '(removed)' : trim($m[2]));
    }
    exit(0);
}

// --- Run them -------------------------------------------------------------------------------
$work = '/dl/work/plant';
@mkdir("$work/src/Math", 0777, true);
foreach (['HashidsInterface.php', 'Math/BCMath.php', 'Math/Gmp.php', 'Math/MathInterface.php'] as $f) {
    copy("$lib/$f", "$work/src/$f");
}
$tp = __DIR__ . '/test_program.php';
$auto = __DIR__ . '/autoload.php';
$limit = 20;
// The test program in both its modes: the normal run, and the "nomath" run without bcmath
// (`php -n -d extension=ffi`), which is the only way to reach the missing-extension exception.
// The "--no-nomath" flag leaves the second out (to reproduce the first run's score).
$nomath = !in_array('--no-nomath', $argv, true);
$runTp = function () use ($tp, $work, $limit, $nomath): array {
    exec("HASHIDS_IMPL=$work/src timeout $limit php -d memory_limit=512M $tp > $work/out.txt 2>/dev/null", $o, $rc);
    $out = (string) @file_get_contents("$work/out.txt");
    if ($nomath && $rc === 0) {
        exec("HASHIDS_IMPL=$work/src timeout $limit php -n -d extension=ffi $tp nomath > $work/out2.txt 2>/dev/null", $o, $rc);
        $out .= "--- nomath\n" . @file_get_contents("$work/out2.txt");
    }
    return [$rc, $out];
};
$runUnit = function () use ($auto, $work, $limit): int {
    exec("HASHIDS_IMPL=$work/src timeout $limit php -d memory_limit=512M /dl/tools/phpunit-12.phar --no-configuration --bootstrap $auto /dl/libs/hashids/tests > $work/unit.txt 2>&1", $o, $rc);
    return $rc;
};

file_put_contents("$work/src/Hashids.php", $src);
[$rc0, $base] = $runTp();
$u0 = $runUnit();
if ($rc0 !== 0 || $u0 !== 0) {
    fwrite(STDERR, "the original does not pass its own checks here (test program $rc0, PHPUnit $u0)\n");
    exit(2);
}
$srcLines = explode("\n", $src);
$rows = [];
$tally = ['planted' => 0, 'no-load' => 0, 'tp' => 0, 'unit' => 0, 'both' => 0, 'neither' => 0];
foreach ($mutants as $n => $m) {
    $code = apply($tokens, $m);
    file_put_contents("$work/src/Hashids.php", $code);
    $tally['planted']++;
    exec("php -l $work/src/Hashids.php 2>&1", $o, $lint);
    $ln = $lineOf($m);
    $where = trim($m[4]) . ' -> ' . (trim($m[2]) === '' ? '(removed)' : trim($m[2]));
    if ($lint !== 0) {
        $tally['no-load']++;
        $rows[] = [$n + 1, $ln, $m[3], $where, 'no-load', 'no-load', trim($srcLines[$ln - 1])];
        continue;
    }
    [$rc, $out] = $runTp();
    $tpCaught = $rc === 124 ? 'timeout' : ($out !== $base ? 'caught' : 'survived');
    $uc = $runUnit();
    $unitCaught = $uc === 124 ? 'timeout' : ($uc !== 0 ? 'caught' : 'survived');
    $a = $tpCaught !== 'survived';
    $b = $unitCaught !== 'survived';
    $tally['tp'] += (int) $a;
    $tally['unit'] += (int) $b;
    $tally['both'] += (int) ($a && $b);
    $tally['neither'] += (int) (!$a && !$b);
    $rows[] = [$n + 1, $ln, $m[3], $where, $tpCaught, $unitCaught, trim($srcLines[$ln - 1])];
    fprintf(STDERR, "\r%d/%d", $n + 1, count($mutants));
}
fwrite(STDERR, "\n");
file_put_contents("$work/src/Hashids.php", $src);

$f = fopen("$work/results.tsv", 'w');
fputcsv($f, ['n', 'line', 'operator', 'change', 'test program', 'phpunit', 'source line'], "\t");
foreach ($rows as $r) {
    fputcsv($f, $r, "\t");
}
fclose($f);
$loaded = $tally['planted'] - $tally['no-load'];
printf("planted %d, do not load %d, load %d\n", $tally['planted'], $tally['no-load'], $loaded);
printf("caught by the test program: %d of %d; by the PHPUnit suite: %d of %d; by both %d; by neither %d\n",
    $tally['tp'], $loaded, $tally['unit'], $loaded, $tally['both'], $tally['neither']);
echo "\nsurvivors of the test program:\n";
foreach ($rows as $r) {
    if ($r[4] === 'survived') {
        printf("  #%d line %d %s: %s   [PHPUnit: %s]   | %s\n", $r[0], $r[1], $r[2], $r[3], $r[5], $r[6]);
    }
}
echo "\nsurvivors of PHPUnit that the test program caught: ",
    count(array_filter($rows, fn ($r) => $r[5] === 'survived' && $r[4] !== 'survived')), "\n";
