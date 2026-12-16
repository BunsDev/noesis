FROM node:24-bookworm AS browser
WORKDIR /build
COPY package*.json ./
COPY packages/sdk/package.json packages/sdk/
COPY apps/workbench/package.json apps/workbench/
RUN npm ci --no-audit --no-fund
COPY apps/workbench/ apps/workbench/
COPY apps/editor/ui/analysis.* apps/editor/ui/projects.* apps/editor/ui/project-files.js apps/editor/ui/
RUN npm run web

FROM rust:bookworm AS native
WORKDIR /build
COPY Cargo.lock Cargo.toml ./
COPY crates/ crates/
COPY examples/ examples/
RUN cargo build --locked --release --bin noesis

FROM debian:bookworm-slim
WORKDIR /app
COPY --from=native /build/target/release/noesis /usr/local/bin/noesis
COPY --from=browser /build/apps/workbench/dist/ /app/workbench/
COPY examples/ examples/
ENV NOESIS_DB=:memory: NOESIS_ASSETS=/app/workbench
USER 65534:65534
ENTRYPOINT ["noesis"]
CMD ["demo"]
