ARG NODE_IMAGE=node:26-alpine
ARG BUN_IMAGE=oven/bun:1.5.0-alpine
# ort-sys prebuilt libraries need the newer libstdc++ shipped with Debian trixie.
ARG RUST_IMAGE=rust:1.95-trixie
ARG RUNTIME_IMAGE=debian:trixie-slim

FROM --platform=$BUILDPLATFORM ${BUN_IMAGE} AS bun

FROM --platform=$BUILDPLATFORM ${NODE_IMAGE} AS web
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun
WORKDIR /src
COPY VERSIONS Cargo.toml ./
COPY api-docs ./api-docs
COPY web ./web
RUN --mount=type=cache,target=/root/.bun/install/cache \
    cd web \
 && bun install --frozen-lockfile \
 && bun run --filter @insight/visual build \
 && bun run --filter @insight/mgt build

FROM ${RUST_IMAGE} AS backend
WORKDIR /src
RUN set -eux; \
    apt-get update; \
    apt-get install -y --no-install-recommends \
      build-essential ca-certificates clang git libclang-dev libopencv-dev nasm pkg-config perl; \
    rm -rf /var/lib/apt/lists/*
# Link-name packages for the system libraries referenced by the static OpenCV archives.
RUN set -eux; \
    apt-get update; \
    apt-get install -y --no-install-recommends \
      libblas-dev libglx-dev liblapack-dev libprotobuf-dev; \
    rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps ./apps
# Link the OpenCV modules selected by the crate from Debian's static archives.
# The dynamic libraries at the end are dependencies of those static archives and
# are installed explicitly in the runtime stage instead of any libopencv* package.
ENV OPENCV_LINK_LIBS="static=opencv_objdetect,static=opencv_calib3d,static=opencv_features2d,static=opencv_dnn,static=opencv_flann,static=opencv_imgproc,static=opencv_core,dylib=tbb,dylib=z,dylib=protobuf,dylib=lapack,dylib=blas,dylib=GLX"
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    set -eux; \
    cargo clean -p opencv; \
    cargo build --locked --release -p insight-apps -p insight-worker; \
    if readelf -d target/release/insight-apps target/release/insight-worker | grep -q 'libopencv'; then \
      echo 'OpenCV must be statically linked' >&2; \
      exit 1; \
    fi; \
    mkdir -p /out/bin; \
    cp target/release/insight-apps target/release/insight-worker /out/bin/

FROM ${RUNTIME_IMAGE} AS runtime
ENV TZ=Asia/Shanghai \
    INSIGHT_HTTP__BIND=127.0.0.1:18080 \
    INSIGHT_HTTP_ONLY=true \
    INSIGHT_VISUAL_DOMAIN=visual.insight.localhost \
    INSIGHT_MGT_DOMAIN=mgt.insight.localhost \
    INSIGHT_HTTPS_PUBLIC_PORT=8443 \
    INSIGHT_RECORDING__SPOOL_DIR=/data/recording-spool \
    INSIGHT_STORAGE__ROOT=/data/recordings \
    INSIGHT_ANALYTICS__SPOOL_DIR=/data/analytics-spool
# OpenCV is linked statically; install only its remaining shared dependencies.
RUN set -eux; \
    export DEBIAN_FRONTEND=noninteractive; \
    apt-get update; \
    apt-get install -y --no-install-recommends \
      ca-certificates curl gettext-base libblas3 libgcc-s1 libglx0 libgfortran5 \
      liblapack3 libprotobuf32t64 libstdc++6 libtbb12 nginx supervisor tzdata zlib1g; \
    rm -rf /var/lib/apt/lists/* /etc/nginx/sites-enabled/default /etc/supervisor/conf.d/*; \
    mkdir -p /app/bin /app/config /app/frontends/visual /app/frontends/mgt \
      /app/logs /app/run/nginx /data /etc/nginx/templates /etc/nginx/snippets; \
    sed -i -E '/^[[:space:]]*user[[:space:]]+www-data;/d; s|^[[:space:]]*pid[[:space:]]+[^;]*;|pid /app/run/nginx.pid;|' /etc/nginx/nginx.conf; \
    groupadd --gid 10001 insight; \
    useradd --uid 10001 --gid insight --home-dir /data --no-create-home --shell /usr/sbin/nologin insight; \
    chown -R insight:insight /app /data /var/lib/nginx /var/log/nginx /etc/nginx/conf.d /etc/nginx/templates /etc/nginx/snippets
WORKDIR /app
COPY --chown=10001:10001 --chmod=644 deploy/supervisord.conf /etc/supervisor/supervisord.conf
COPY --chown=10001:10001 --chmod=755 deploy/scripts/ /usr/local/bin/
COPY --chown=10001:10001 --chmod=644 deploy/nginx/*.template /etc/nginx/templates/
COPY --chown=10001:10001 --chmod=644 deploy/nginx/snippets/ /etc/nginx/snippets/
COPY --chown=10001:10001 --chmod=644 config/default.toml /app/config/default.toml
COPY --from=web --chown=10001:10001 /src/web/apps/visual/dist/ /app/frontends/visual/
COPY --from=web --chown=10001:10001 /src/web/apps/mgt/dist/ /app/frontends/mgt/
COPY --from=backend --chown=10001:10001 /out/bin/ /app/bin/
EXPOSE 8080 8443
HEALTHCHECK --interval=15s --timeout=5s --start-period=90s --retries=5 \
  CMD ["/usr/local/bin/healthcheck.sh"]
USER insight
CMD ["/usr/bin/supervisord", "-c", "/etc/supervisor/supervisord.conf", "-n"]
