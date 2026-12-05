FROM library/rust:1.100-alpine3.24 AS build
COPY . /src
WORKDIR /src
ENV CLANG_PATH=/usr/bin/clang
ENV LIBCLANG_PATH=/usr/lib/llvm22/lib
RUN apk add -U \
        acl-dev \
        build-base \
        bzip2-dev \
        clang \
        clang-dev \
        cmake \
        libb2-dev \
        libgcrypt-dev \
        libxml2-dev \
        lz4-dev \
        openssl-dev \
        xz-dev \
        zlib-dev \
        zstd-dev && \
    cargo install --force --path .

FROM library/alpine:3.24
COPY --from=build /usr/local/cargo/bin/chiri /usr/bin
RUN apk add -U \
        acl \
        libb2 \
        libbz2 \
        libgcrypt \
        libxml2 \
        libssl3 \
        lz4-libs \
        xz \
        zlib \
        zstd
ENTRYPOINT ["/usr/bin/chiri"]
