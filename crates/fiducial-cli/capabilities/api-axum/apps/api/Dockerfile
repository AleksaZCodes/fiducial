# Build for the platform the image runs on:
#   docker buildx build --platform linux/arm64 -t <product>-<app>:latest apps/<app>
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release

FROM debian:bookworm-slim
# wget: the derived Compose healthcheck reads /healthz with it.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates wget \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/app /usr/local/bin/app
ENV PORT=8080
EXPOSE 8080
# The data volume is created owned by the user the service runs as.
RUN mkdir /data && chown nobody /data
USER nobody
CMD ["app"]
