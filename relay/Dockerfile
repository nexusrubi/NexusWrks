FROM rust:1-slim AS build
WORKDIR /src
COPY . .
RUN cargo build --release

FROM debian:stable-slim
COPY --from=build /src/target/release/nexus-relay /usr/local/bin/nexus-relay
EXPOSE 9881
CMD ["nexus-relay", "9881"]
