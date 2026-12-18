# hadolint global ignore=DL3008

# The images are pinned by their digest, which Dependabot updates
# (.github/dependabot.yml): the build cache of the CI, which cache.yml pushes
# on each change of this file, then stays the one of the images it builds.

# Composer, for the builder
FROM composer/composer:2.11.3@sha256:a56847da3e25d17432fb33a49764b0971fff4f9f9276a42d37973558b2ad308f AS composer

FROM debian:13.8-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS php-base

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

# The key of the PHP packages of Sury, 2025.11.18: when Sury renews it, its
# SHA-256 is the one of debsuryorg-archive-keyring in the Packages of
# https://packages.sury.org/php/dists/trixie/main/binary-amd64/
ARG SURY_KEYRING_SHA256=7511384559c9ddf1d5ce5f60be429ae9d4e7d01d9480d6f1b7a30c0810cf8b60
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        curl \
        ca-certificates \
        gnupg \
    && curl -sSfLo /tmp/debsuryorg-archive-keyring.deb https://packages.sury.org/debsuryorg-archive-keyring.deb \
    && echo "${SURY_KEYRING_SHA256}  /tmp/debsuryorg-archive-keyring.deb" | sha256sum -c - \
    && dpkg -i /tmp/debsuryorg-archive-keyring.deb \
    && echo "deb [signed-by=/usr/share/keyrings/deb.sury.org-php.gpg] https://packages.sury.org/php/ trixie main" > /etc/apt/sources.list.d/sury.list \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        bash-completion \
        procps \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*

ARG PHP_VERSION

# The demos store their data in SQLite
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        "php${PHP_VERSION}-apcu" \
        "php${PHP_VERSION}-bcmath" \
        "php${PHP_VERSION}-cli" \
        "php${PHP_VERSION}-common" \
        "php${PHP_VERSION}-curl" \
        "php${PHP_VERSION}-gd" \
        "php${PHP_VERSION}-iconv" \
        "php${PHP_VERSION}-intl" \
        "php${PHP_VERSION}-mbstring" \
        "php${PHP_VERSION}-sqlite3" \
        "php${PHP_VERSION}-uuid" \
        "php${PHP_VERSION}-xml" \
        "php${PHP_VERSION}-zip" \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*

# Every PHP setting of every image: each stage enables its own ones with phpenmod
COPY php/mods-available/ /etc/php/${PHP_VERSION}/mods-available/

ENV PHP_VERSION=${PHP_VERSION}
ENV HOME=/home/app
ENV COMPOSER_MEMORY_LIMIT=-1

WORKDIR /var/www

FROM php-base AS frontend

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        nginx \
        "php${PHP_VERSION}-fpm" \
        runit \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/* \
    && rm -r "/etc/php/${PHP_VERSION}/fpm/pool.d/"

RUN useradd -s /bin/false nginx

# The container runs as the host user, so the socket directory must be writable by anyone
COPY php/fpm/php-fpm.conf /etc/php/${PHP_VERSION}/fpm/php-fpm.conf
COPY nginx/nginx.conf /etc/nginx/nginx.conf
COPY nginx/conf.d/ /etc/nginx/conf.d/
RUN mkdir -p /var/run/php && chmod 1777 /var/run/php
RUN rm -rf /etc/service/
COPY runit/ /etc/service/
RUN mkdir -p /etc/service/nginx/supervise /etc/service/php-fpm/supervise \
    && chmod 777 /etc/service/*/supervise/

RUN phpenmod app-default \
    && phpenmod -s fpm app-fpm

EXPOSE 8080

CMD ["runsvdir", "-P", "/etc/service"]

FROM php-base AS builder

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

# Default toys; rsync stages the projects for production (mobile/stage.sh)
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        "git" \
        "make" \
        "php${PHP_VERSION}-dev" \
        "rsync" \
        "unzip" \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*

# What the Rust crates build and link against: PHP as a library (libphp, its
# headers and php-config come with php-dev), clang for the PHP bindings
# (bindgen, through ext-php-rs), and the libraries of Tauri on Linux
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential \
        clang \
        libayatana-appindicator3-dev \
        libclang-dev \
        "libphp${PHP_VERSION}-embed" \
        librsvg2-dev \
        libwebkit2gtk-4.1-dev \
        libxdo-dev \
        pkg-config \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*

# Rust, for every user: the container runs as the host's raw UID. A pinned
# release, installed by a pinned rustup-init, checked against the SHA-256 of
# https://static.rust-lang.org/rustup/archive/<version>/<target>/rustup-init.sha256:
# `castor qa:outdated` says when a newer stable is out. Keep in sync with the
# static stage below. The workflows key their cargo caches on its version
ARG RUST_VERSION=1.100.0
ARG RUSTUP_VERSION=1.29.3
ARG RUSTUP_SHA256_AMD64=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
ARG RUSTUP_SHA256_ARM64=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282
ENV RUSTUP_HOME=/usr/local/rustup
ENV PATH="/usr/local/cargo/bin:$PATH"
RUN case "$(dpkg --print-architecture)" in \
        amd64) target=x86_64-unknown-linux-gnu; sha256="${RUSTUP_SHA256_AMD64}" ;; \
        arm64) target=aarch64-unknown-linux-gnu; sha256="${RUSTUP_SHA256_ARM64}" ;; \
        *) echo "No rustup-init for $(dpkg --print-architecture)." >&2; exit 1 ;; \
    esac \
    && curl --proto '=https' --tlsv1.2 -sSfLo /tmp/rustup-init "https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/${target}/rustup-init" \
    && echo "${sha256}  /tmp/rustup-init" | sha256sum -c - \
    && chmod +x /tmp/rustup-init \
    && CARGO_HOME=/usr/local/cargo /tmp/rustup-init -y --no-modify-path --profile minimal \
        --default-toolchain "${RUST_VERSION}" --component clippy,rustfmt \
    && rm /tmp/rustup-init \
    && rustc --version

# The cargo registry lives in the mounted home (.home/), to survive the
# container. The build goes to its own target directory: the host links
# another libphp, and cargo would reuse the bindings generated for one with the
# other.
ENV CARGO_HOME=/home/app/.cargo
ENV CARGO_TARGET_DIR=/var/www/target/docker

# Config
RUN phpenmod app-default \
    && phpenmod -s cli app-builder

# A second PHP, its command and the extensions of the test suites, with the
# same settings: for the dependencies that PHP_VERSION is too new for
# (qa\lowest_runs() in .castor/qa.php). `php` stays PHP_VERSION
ARG PHP_PREVIOUS_VERSION
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        "php${PHP_PREVIOUS_VERSION}-cli" \
        "php${PHP_PREVIOUS_VERSION}-curl" \
        "php${PHP_PREVIOUS_VERSION}-intl" \
        "php${PHP_PREVIOUS_VERSION}-mbstring" \
        "php${PHP_PREVIOUS_VERSION}-sqlite3" \
        "php${PHP_PREVIOUS_VERSION}-xml" \
        "php${PHP_PREVIOUS_VERSION}-zip" \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*
COPY php/mods-available/ /etc/php/${PHP_PREVIOUS_VERSION}/mods-available/
RUN phpenmod -v "${PHP_PREVIOUS_VERSION}" app-default \
    && phpenmod -v "${PHP_PREVIOUS_VERSION}" -s cli app-builder \
    && php --version | grep -q "^PHP ${PHP_VERSION}\."

# Composer
COPY --from=composer /usr/bin/composer /usr/bin/composer

# Autocompletion: the script of Symfony 7.4.22
ADD --checksum=sha256:aef8296538b17cb94c0d6cb5b30e9f8ca22a8964cb9f8dc6708a34357ecd232a https://raw.githubusercontent.com/symfony/symfony/9da29ec8b7991e3b54255fdf7fa3c5ab2c32f024/src/Symfony/Component/Console/Resources/completion.bash /tmp/completion.bash

# Composer symfony/console version is too old, and doest not support "API version feature", so we remove it
# Hey, while we are at it, let's add some more completion
RUN sed /tmp/completion.bash \
        -e "s/{{ COMMAND_NAME }}/composer/g" \
        -e 's/"-a{{ VERSION }}"//g' \
        -e "s/{{ VERSION }}/1/g"  \
        > /etc/bash_completion.d/composer \
    && sed /tmp/completion.bash \
        -e "s/{{ COMMAND_NAME }}/console/g" \
        -e "s/{{ VERSION }}/1/g"  \
        > /etc/bash_completion.d/console

# What static-php-cli needs to build PHP and its libraries (castor
# static-php:build): its doctor would install them with sudo
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        autopoint \
        bison \
        cmake \
        flex \
        re2c \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*

# Python, for Zensical, which builds the documentation: `castor install` puts
# it in a virtual environment, tools/zensical/.venv
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        python3-venv \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*

# Third party tools
ENV PATH="$PATH:/var/www/tools/bin"

# We can't rely on \u: the container runs as the host's raw UID, which has no
# /etc/passwd entry, so bash would print "I have no name!" instead.
RUN cat >> /etc/bash.bashrc <<'EOF'
. /etc/bash_completion

PS1='\[\e[01;33m\]builder \[\e[00;32m\]\w\[\e[0m\] '
EOF

WORKDIR /var/www

# The builder, plus what an Android build needs (castor mobile:android): a JDK,
# the Android SDK with an NDK, the Android targets of Rust and the Tauri
# command. Linux x86_64 only: Google ships no NDK for Linux on ARM.
FROM builder AS android

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        default-jdk-headless \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /usr/share/doc/*

ENV JAVA_HOME=/usr/lib/jvm/default-java

# The versions the Android project of Tauri asks for (crates/nativella/gen/android):
# Gradle installs what is missing, so the SDK is writable by the user of the
# container, the host's raw UID. The SHA-1 of the command line tools is in
# https://dl.google.com/android/repository/repository2-3.xml
ARG ANDROID_CMDLINE_TOOLS=16111833
ARG ANDROID_CMDLINE_TOOLS_SHA256=0877a1d048fe4a24efe2eff536ca4223f7adeb58648bb81909d33c446918cfa8
ARG ANDROID_NDK=29.0.14206865
ENV ANDROID_HOME=/opt/android-sdk
ENV NDK_HOME=/opt/android-sdk/ndk/${ANDROID_NDK}
RUN curl -sSfL -o /tmp/cmdline-tools.zip "https://dl.google.com/android/repository/commandlinetools-linux-${ANDROID_CMDLINE_TOOLS}_latest.zip" \
    && echo "${ANDROID_CMDLINE_TOOLS_SHA256}  /tmp/cmdline-tools.zip" | sha256sum -c - \
    && mkdir -p "${ANDROID_HOME}/cmdline-tools" \
    && unzip -q /tmp/cmdline-tools.zip -d "${ANDROID_HOME}/cmdline-tools" \
    && mv "${ANDROID_HOME}/cmdline-tools/cmdline-tools" "${ANDROID_HOME}/cmdline-tools/latest" \
    && "${ANDROID_HOME}/cmdline-tools/latest/bin/android" --no-metrics --sdk="${ANDROID_HOME}" sdk install \
        "build-tools;36.0.0" \
        "ndk;${ANDROID_NDK}" \
        "platform-tools" \
        "platforms;android-37.0" \
    && chmod -R a+rwX "${ANDROID_HOME}" \
    && rm -rf /tmp/*

# The four Android targets of Rust: `cargo tauri android init` adds them all,
# and rustup is not writable in the container. The Tauri command of
# TAURI_CLI_VERSION in .castor/mobile.php, which castor docker:build gives
ARG TAURI_CLI_VERSION
ARG TAURI_CLI_SHA256
RUN rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android \
    && curl -sSfL -o /tmp/cargo-tauri.tgz "https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v${TAURI_CLI_VERSION}/cargo-tauri-x86_64-unknown-linux-gnu.tgz" \
    && echo "${TAURI_CLI_SHA256}  /tmp/cargo-tauri.tgz" | sha256sum -c - \
    && tar xzf /tmp/cargo-tauri.tgz -C /usr/local/bin cargo-tauri \
    && rm /tmp/cargo-tauri.tgz \
    && cargo tauri --version

# Builds what Nativella distributes for Linux: PHP as a static library (castor
# static-php:build) and the executables linked against it (--static on the
# tasks that build the crates). On Ubuntu 22.04, for its glibc, 2.35: an
# executable runs on the glibc it was built with, or a newer one. Built on
# Debian 13, it would need glibc 2.41, which not even Ubuntu 24.04 has. No
# PHP here: the projects are staged in the builder.
FROM ubuntu:22.04@sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb AS static

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

ARG DEBIAN_FRONTEND=noninteractive

# What the Rust crates build with: clang for the PHP bindings (bindgen,
# through ext-php-rs), the libraries of Tauri on Linux, OpenSSL. Then what
# static-php-cli needs to build PHP and its libraries: its doctor would
# install them with sudo. The copyright files stay: the link kit has those of
# what it ships of binutils, glibc and GCC (.castor/link-kit.php).
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        autoconf \
        automake \
        autopoint \
        bison \
        build-essential \
        bzip2 \
        ca-certificates \
        clang \
        cmake \
        curl \
        flex \
        git \
        gperf \
        libayatana-appindicator3-dev \
        libclang-dev \
        librsvg2-dev \
        libssl-dev \
        libtool \
        libwebkit2gtk-4.1-dev \
        libxdo-dev \
        patch \
        pkg-config \
        re2c \
        unzip \
        xz-utils \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* \
    && find /usr/share/doc -type f ! -name copyright -delete

# Rust, for every user: the container runs as the host's raw UID. Keep in
# sync with the builder stage above
ARG RUST_VERSION=1.100.0
ARG RUSTUP_VERSION=1.29.3
ARG RUSTUP_SHA256_AMD64=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
ARG RUSTUP_SHA256_ARM64=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282
ENV RUSTUP_HOME=/usr/local/rustup
ENV PATH="/usr/local/cargo/bin:$PATH"
RUN case "$(dpkg --print-architecture)" in \
        amd64) target=x86_64-unknown-linux-gnu; sha256="${RUSTUP_SHA256_AMD64}" ;; \
        arm64) target=aarch64-unknown-linux-gnu; sha256="${RUSTUP_SHA256_ARM64}" ;; \
        *) echo "No rustup-init for $(dpkg --print-architecture)." >&2; exit 1 ;; \
    esac \
    && curl --proto '=https' --tlsv1.2 -sSfLo /tmp/rustup-init "https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/${target}/rustup-init" \
    && echo "${sha256}  /tmp/rustup-init" | sha256sum -c - \
    && chmod +x /tmp/rustup-init \
    && CARGO_HOME=/usr/local/cargo /tmp/rustup-init -y --no-modify-path --profile minimal \
        --default-toolchain "${RUST_VERSION}" --component clippy,rustfmt \
    && rm /tmp/rustup-init \
    && rustc --version

# As in the builder: the cargo registry in the mounted home (.home/), the
# build in a target directory of its own
ENV HOME=/home/app
ENV CARGO_HOME=/home/app/.cargo
ENV CARGO_TARGET_DIR=/var/www/target/docker-static

WORKDIR /var/www
