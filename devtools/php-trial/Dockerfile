# The PHP trial's container: PHP 8.3 CLI with FFI and bcmath, and a Rust toolchain.
# Nothing here is installed on the Mac; run.sh builds and runs it.
FROM php:8.3-cli

RUN apt-get update \
 && apt-get install -y --no-install-recommends libffi-dev git unzip ca-certificates curl gcc libc6-dev \
 && docker-php-ext-install ffi bcmath \
 && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain stable --no-modify-path \
 && rustc -V && cargo -V

WORKDIR /trial
