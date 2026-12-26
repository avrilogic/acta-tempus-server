# syntax=docker/dockerfile:1

# One image, one program: it serves the API and the web app built into it.
# Generated code is checked in, so the build needs neither buf nor protoc.

# ── Web app: a static SvelteKit build ─────────────────────────────────────────
FROM --platform=$BUILDPLATFORM node:26-alpine AS webui
WORKDIR /src/webui
COPY webui/package.json webui/package-lock.json webui/.npmrc ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY webui/ ./
# "Was ist neu" shows them.
COPY CHANGELOG.md CHANGELOG.de.md /src/
# The version the app reports; open pages notice a new one (docu/release.md).
ARG APP_VERSION
ENV APP_VERSION=${APP_VERSION}
RUN npm run build

# ── The program, with the web app inside ──────────────────────────────────────
FROM rust:1.99-trixie AS backend
WORKDIR /src/backend
COPY backend/ ./
COPY --from=webui /src/webui/build/ ./crates/server/dist/
# The caches keep crates and compiled dependencies between builds. target/ is a
# cache and not part of the layer, so the program is copied out. cargo looks only
# at the time of a file: without `touch`, an older commit would get the program
# of a newer one.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=acta-tempus-target,target=/src/backend/target,sharing=locked \
    find . -path ./target -prune -o -type f -exec touch {} + && \
    cargo build --release --locked && \
    cp target/release/acta-tempus /acta-tempus && \
    mkdir /data

# ── What runs: no shell, no package manager ───────────────────────────────────
FROM gcr.io/distroless/cc-debian13
COPY --from=backend /acta-tempus /acta-tempus
# Uploads with STORAGE_DRIVER=fs. The user is the one of the images before
# (node), so that existing volumes stay writable.
COPY --from=backend --chown=1000:1000 /data /data
USER 1000:1000
ARG APP_VERSION
ENV NODE_ENV=production \
    APP_VERSION=${APP_VERSION}
VOLUME ["/data"]
EXPOSE 3000
HEALTHCHECK --interval=10s --timeout=5s --start-period=60s --retries=3 CMD ["/acta-tempus", "healthcheck"]
ENTRYPOINT ["/acta-tempus"]
