# syntax=docker/dockerfile:1
# Builds one binary of the Rust workspace: --build-arg BIN=api|worker
FROM rust:1.100-slim-trixie AS build
ARG BIN
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    cargo build --release --locked -p ${BIN} --bin ${BIN} \
 && cp target/release/${BIN} /app

FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=build /app /app
USER nonroot
ENTRYPOINT ["/app"]
