FROM rust:1-bookworm AS build
WORKDIR /app
COPY service/Cargo.toml ./Cargo.toml
COPY service/src ./src
RUN cargo build --release --bin misidemp-service
FROM debian:bookworm-slim
COPY --from=build /app/target/release/misidemp-service /usr/local/bin/misidemp-service
ENV MISIDEMP_BIND=0.0.0.0:8080
EXPOSE 8080
USER 65534:65534
ENTRYPOINT ["misidemp-service"]
