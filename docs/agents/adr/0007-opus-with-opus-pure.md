# 0007 — Opus with opus-pure

## Context
Symphonia 0.5 (used for every other backing-track format) has no Opus decoder. The audit listed Opus as unsupported, and the app refused those files.

## Options
1. Upgrade to Symphonia 0.6. It also has no Opus decoder, and the API changes touch every format.
2. Add native `libopus` bindings (`opus`/`audiopus`). Needs a C library built for Mac, Windows, Linux and Android.
3. Add `opus-pure`: pure Rust, no dependencies, decodes Ogg Opus and handles pre-skip and end-trim.

## Decision
Use option 3 for Ogg Opus files, detected by the `OpusHead` header. `Source` holds either Symphonia or the Opus reader; seeking decodes from the start because Opus has no index. Everything else (worker queue, resampling, backing-track UI, Studio decode) uses the same `Source` API.

## Trade-offs
Opus support adds no native build steps and works on every target Rust compiles for. Seeking an Opus file decodes up to the target position instead of jumping. Opus inside other containers than Ogg (such as CAF) is not read.
