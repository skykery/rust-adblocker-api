# stage 1: build
FROM rust:1.82 AS builder

WORKDIR /usr/src/rust-adblocker-api

COPY Cargo.toml ./
COPY src ./src
COPY easylist.txt ./
COPY custom-list.txt ./

RUN cargo build --release

# stage 2: runtime
FROM debian:bookworm-slim

WORKDIR /app
COPY --from=builder /usr/src/rust-adblocker-api/target/release/rust-adblocker-api .
COPY easylist.txt .
COPY custom-list.txt .

CMD ["./rust-adblocker-api"]


