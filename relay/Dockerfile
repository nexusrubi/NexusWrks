FROM rust:1-slim AS build
WORKDIR /src
COPY . .
RUN cargo build --release

FROM debian:stable-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/nexus-relay /usr/local/bin/nexus-relay
ENV NEXUS_KEY_FILE=/data/nexus-relay-key.pk8
RUN mkdir -p /data
VOLUME /data
EXPOSE 9881 9882
CMD ["nexus-relay", "9881"]
