# R2 Wasm measurements

**The client module size and compile plus instantiate gates pass.** The workspace build is
81,704 Brotli bytes against the 81,920 byte limit. Chromium at 4× CPU slowdown measured
8.85 ms median and 21.60 ms p95 over 50 streaming runs against the 30 ms limit.
The scratch build independently reached 81,873 bytes and 21.70 ms p95.
[Gate and thresholds](../../../docs/plans/005-all-server-code-in-rust.md#7-the-wasm-core-in-canopyjs-bundle-and-startup-gate)

## Build and replay

Install the workspace dependencies with Bun. Put `wasm-opt` and `wasm2js` from Binaryen version 133
on PATH, or set `CANOPY_WASM_OPT` and `CANOPY_WASM2JS` to their absolute paths. CI can download the
platform archive from the pinned official release, check its SHA-256 against the release asset
digest, extract it and add its `bin` directory to PATH before invoking the split build. Binaryen
is an Apache 2.0 build tool. The generated modules have no Binaryen runtime dependency.
[Binaryen version 133 release](https://github.com/WebAssembly/binaryen/releases/tag/version_133)

```sh
bun --filter @canopy/wasm build:native --split
bun bench/baselines/r2/conformance.mjs
fnm exec --using=24 -- node bench/baselines/r2/conformance.mjs
fnm exec --using=26 -- node bench/baselines/r2/conformance.mjs
deno run --no-prompt --allow-read=conformance,packages/wasm/generated --node-modules-dir=manual bench/baselines/r2/conformance.mjs
node apps/studio/node_modules/@playwright/test/cli.js install chromium firefox webkit
fnm exec --using=26 -- node bench/baselines/r2/browser.mjs
fnm exec --using=26 -- node bench/baselines/r2/measure.mjs --chromium
bun bench/baselines/r2/measure.mjs
```

The script uses Rust's `wasm32-unknown-unknown` target and the wasm-bindgen CLI version from
`Cargo.lock`. Artifacts go under `packages/wasm/generated/{client,transforms,authoring}`. Each
directory contains a Wasm binary, its web loader, a JavaScript entry, the Binaryen translation
and declarations. The JavaScript entry initializes on import. The existing combined build
remains available without `--split` for the embedded binding.

Canopy.js can call `loadTransforms()` from the generated `transforms/load.js` on its first
sort, projection or update. The loader shares one initialization promise across callers
and retries failed initialization. It selects the JavaScript translation when WebAssembly
is absent. Pass Wasm bytes or a response on hosts that provide their own asset loading.
The matcher and transforms each own their own document handles. Transfer a page as BSON
and release each handle with its module's generated `free()` method.

The tuning probes used an index snapshot with the repository's `CARGO_TARGET_DIR` while
the workspace had concurrent crate edits. The final build also ran in the workspace on Rust 1.100.0.
The runners live here alongside the split build and measurement instructions. They share one
replay using the same fixtures and load the document transforms on first use. The browser runner
also verifies the request order and that the JavaScript run makes no Wasm requests. The nightly
Linux job builds the modules and runs Deno and all three Playwright browsers.

| Runtime on Windows 11 | Wasm                         | wasm2js              | Wasm with strict CSP |
| --------------------- | ---------------------------- | -------------------- | -------------------- |
| Bun 1.4.5             | Pass                         | Pass                 | N/A                  |
| Node 24.22.1          | Pass                         | Pass                 | N/A                  |
| Node 26.12.1          | Pass                         | Pass                 | N/A                  |
| Deno 2.9.8            | Pass                         | Pass                 | N/A                  |
| Chromium 156.0.8078.4 | Pass with `wasm-unsafe-eval` | Pass with strict CSP | Refused as expected  |
| Firefox 157.0         | Pass with `wasm-unsafe-eval` | Pass with strict CSP | Refused as expected  |
| WebKit 27.2           | Pass with `wasm-unsafe-eval` | Pass with strict CSP | Refused as expected  |
| Hermes                | N/A                          | Pass (desktop CLI)   | N/A                  |

The strict policy is `script-src 'self'`. The JavaScript runner selects the fallback explicitly
and hides the WebAssembly global so the current lazy loader takes its JavaScript branch.
The Wasm refusal check uses the real loader and checks for a CSP compilation error.
Node and Bun also run the JavaScript replay with `globalThis.WebAssembly` absent.

The replay compares the MongoDB matcher decisions for 1,991
valid filters and checks the nine refused filters, compares all 200 sorts and 200 projections,
and checks the 1,995 update results or refusals handled by the Rust updater. Update vectors 163,
596, 893, 1111 and 1949 report `CANOPY_INVALID_QUERY` with
`UnsupportedQueryError: Decimal128 arithmetic is not evaluated in process`.
It checks lazy loading, retry after failed initialization, atomic failure
on a retained page, the typed protocol fixture's EJSON payloads, canonical query and hash vectors,
policy set versions and compiled
decisions, 15 canonical policy bundle hashes, and the 35 inference, 27 validator and six
restriction cases.

## Hermes desktop CLI

Build the split modules first. The runner uses the workspace install for esbuild, TypeScript and
the BSON fixture helper. It bundles the fixtures and the wasm2js entries with UTF8 and base64 host
shims. The transforms initialize on first use. With `--legacy`, TypeScript lowers the BSON helper's
classes to ES5 and the runner enables Hermes's class flag for the remaining native classes.

- **Hermes 0.12.0.** Extract the CLI archive for your platform from the
  [official v0.13.0 release](https://github.com/meta/hermes/releases/tag/v0.13.0).
  The Windows archive reports Hermes 0.12.0 and bytecode version 96. Its measured archive SHA-256
  is `485907ae87f267f7901f45c12979fea9703967ee2fa930bab887d022de9d6478`.
  Use the archive's `hermes` and `hermesc` together.
- **Hermes 1.0.0.** Fetch `hermes-compiler@250829098.0.19` with
  `npm pack hermes-compiler@250829098.0.19 --pack-destination target`.
  Check the [npm tarball](https://registry.npmjs.org/hermes-compiler/-/hermes-compiler-250829098.0.19.tgz)
  SHA-256 `839af099f0926b5ebbd738ba54764a3f40e35dfc3aac91babf56f8eb7c69280e` before extracting it.
  Its `hermesc` directory has platform binaries for Linux, macOS and Windows. The package ships
  the compiler. Build the matching `hermes` CLI from the
  [package source revision](https://github.com/meta/hermes/tree/40b4c8d4e22ed2b9af46aba81aec3ca8aa5e169c)
  using the [Hermes build instructions](https://github.com/meta/hermes/blob/40b4c8d4e22ed2b9af46aba81aec3ca8aa5e169c/doc/BuildingAndRunning.md).
  For example, after checking out that source under `target/hermes-source`, run
  `cmake -S target/hermes-source -B target/hermes-source/out -G Ninja -DCMAKE_BUILD_TYPE=Release`
  followed by `cmake --build target/hermes-source/out --target hermes`. Both executables used here
  report bytecode version 98.

```sh
bun bench/baselines/r2/hermes.mjs --legacy --hermes target/hermes/hermes.exe --hermesc target/hermes/hermesc.exe --bench
bun bench/baselines/r2/hermes.mjs --hermes target/hermes-source/out/bin/hermes.exe --hermesc target/hermes-modern/package/hermesc/win64-bin/hermesc.exe --bench
```

Substitute executable paths for your platform as needed. `CANOPY_HERMES` and `CANOPY_HERMESC` also
accept paths. Omit `--bench` to run conformance alone. The replay
prints each fixture's result and exits nonzero on compilation, runtime or assertion failure.
A replay assertion failure identifies the active fixture and any fixtures still pending.

Both Windows 11 x64 CLI runs passed all 11 sets exercised by the shared R2 replay.

| Vector set                                     | Hermes 0.12.0 | Hermes 1.0.0 |
| ---------------------------------------------- | ------------: | -----------: |
| `matcher/filters`                              |         2,000 |        2,000 |
| `matcher/sorts`                                |           200 |          200 |
| `matcher/projections`                          |           200 |          200 |
| `matcher/updates`                              |         1,995 |        1,995 |
| `policy/policy` (set cases)                    |           761 |          761 |
| `policy/pipeline`                              |         2,242 |        2,242 |
| `query/query` (query cases)                    |         2,972 |        2,972 |
| `schema/schema`                                |            68 |           68 |
| `authoring/policy/vectors`                     |            15 |           15 |
| `authoring/policy/publishing`                  |            15 |           15 |
| `protocol/07-typed-values` (document payloads) |             3 |            3 |

Filter passes include nine expected refusals. Updates also verified the five expected
unsupported Decimal128 arithmetic cases. Pipeline passes include 431 accepts and 1,811
expected refusals. The authoring and publishing fixtures share the same 15 policy bundles.

### Desktop CLI timings

Windows 11 x64 on an AMD Ryzen 5 5600H. Each entry is the median of five samples, alternating
the two implementations. The ratio is wasm2js time divided by TypeScript time. Both implementations
run in the same Hermes CLI. Matcher times are in microseconds per scan of 1,000 documents with
50 scans per sample. Filter compilation and BSON page construction happen before timing. The
shared dotted path scenario is omitted because it includes a regex outside this benchmark's
supported filter subset. Codec times are in microseconds per frame over 1,000 passes of the five
server frames in the typed protocol fixture, with 100 warmup passes. They include the host encoding
shims. React Native device performance is unmeasured.

| Workload                   | 0.12.0 TypeScript / wasm2js / ratio | 1.0.0 TypeScript / wasm2js / ratio |
| -------------------------- | ----------------------------------: | ---------------------------------: |
| equality (DLS owner)       |                 1320 / 3460 / 2.62× |                1160 / 3200 / 2.76× |
| `range and $in`            |               14420 / 34020 / 2.36× |               8360 / 21420 / 2.56× |
| `$or of 3 branches`        |                9280 / 26940 / 2.90× |               4840 / 16140 / 3.33× |
| `$elemMatch`               |                5460 / 18340 / 3.36× |               5080 / 19560 / 3.85× |
| DLS and user filter        |                 1840 / 5660 / 3.08× |                1060 / 3640 / 3.43× |
| canonical EJSON (5 frames) |               46.6 / 868.2 / 18.63× |              38.8 / 946.4 / 24.39× |

The original baseline also verified the extracted schema crate and the native schema vectors.
Its license check passed with the existing `jsonpath-rust` manifest warning.
The combined binding passed all four tests in `bunx vitest run --project wasm`.
Vitest skipped the placeholder for a missing generated build. The matcher and protocol passed
54 Rust unit tests with `cargo test -j 2 -p canopy-protocol -p canopy-matcher --lib`.
The build and benchmark scripts passed `bunx biome check`, and
`cargo clippy -j 2 -p canopy-wasm --all-targets -- -D warnings` passed.

Generated frame types, policy lint diagnostics, canonical unresolved config resolution,
collection schema bundle validation and the remaining query and policy authoring vectors are
still open. The protocol replay exercises the typed EJSON payloads.
The launcher config export validates the existing Rust launcher
format. The Canopy.js integration, root bundle growth, first live query and optimistic update latency
measurements are pending.

## Code section profile

Function body sizes come from the Wasm code section, joined by function index to the name
section. This diagnostic build retained names through wasm-bindgen and `wasm-opt -g -Oz`.
It used the full client surface before the transform split with fat LTO and `opt-level=z`.
A function can include inlined code from other modules.

| Symbol group   | Function body bytes |
| -------------- | ------------------: |
| `core::slice`  |              25,393 |
| Matcher filter |              21,789 |
| `core::fmt`    |              16,910 |
| Matcher update |              15,668 |
| BSON codec     |              12,854 |
| Matcher regex  |              12,691 |
| EJSON codec    |              12,044 |
| `core::iter`   |               9,647 |

The largest individual bodies were float formatting (9,972 bytes), the update walker
(8,250), the EJSON decoder (7,510), an iterator instantiation for batch updates (6,785),
the regex sequence parser (4,817) and the allocator (4,815). The generic quicksort for
regex option letters occupied another 3,150 bytes on its own. That sort now uses a heap
for both owned and raw BSON comparisons. Regex case folding now keeps its two candidates
on the stack, and batch updates use one loop with an atomic assignment after all documents succeed.
In the named split client, regex symbols accounted for 12,460 of 160,002 function body bytes (7.8%),
with another 479 bytes attributed to Unicode helpers. Attribution excludes inlined code and Unicode
data stored outside the code section.

## Size

Windows 11 on an AMD Ryzen 5 5600H. Sizes are bytes, with gzip level 9 and Brotli quality 11.
The JavaScript fallback includes both glue and translation. The original build measured:

| Artifact                      |       Raw |    Gzip |  Brotli |
| ----------------------------- | --------: | ------: | ------: |
| Client Wasm                   |   283,617 | 129,593 | 109,247 |
| Client Wasm glue              |    30,454 |   5,326 |   4,697 |
| Client JavaScript fallback    | 1,857,390 | 263,640 | 194,293 |
| Authoring Wasm                |   565,478 | 241,625 | 195,255 |
| Authoring Wasm glue           |    41,926 |   6,021 |   5,237 |
| Authoring JavaScript fallback | 3,663,328 | 507,209 | 352,433 |

The workspace build now measures:

| Artifact                       |       Raw |    Gzip |  Brotli |
| ------------------------------ | --------: | ------: | ------: |
| Client Wasm                    |   195,551 |  94,480 |  81,704 |
| Client Wasm glue               |    25,567 |   4,825 |   4,261 |
| Client JavaScript fallback     | 1,228,460 | 186,081 | 141,157 |
| Transforms Wasm                |   249,441 | 116,136 |  99,067 |
| Transforms Wasm glue           |    16,570 |   3,647 |   3,213 |
| Transforms JavaScript fallback | 1,616,091 | 234,687 | 174,714 |
| Authoring Wasm                 |   513,374 | 223,748 | 183,758 |
| Authoring Wasm glue            |    41,926 |   6,021 |   5,237 |
| Authoring JavaScript fallback  | 3,383,809 | 459,624 | 322,798 |

The original client code section accounted for 240,151 raw bytes (84.7%). The workspace
build's code section is 159,412 bytes and its data section is 33,627 bytes.
Each row below measures the standalone client at that step. Diagnostic builds retained
names to attribute code. Their production equivalents stripped names and debug data.

| Build change                                                                      | Client Brotli bytes |
| --------------------------------------------------------------------------------- | ------------------: |
| Baseline, size optimization, thin LTO, one codegen unit, stripped, Binaryen `-Oz` |             109,247 |
| Fat LTO, names retained for attribution                                           |             115,732 |
| Fat LTO, names and debug data stripped                                            |             105,903 |
| Binaryen `-Oz --converge`                                                         |             105,338 |
| Error string changes and explicit batch update loop                               |             105,440 |
| Explicit Wasm-only abort strategy                                                 |             105,521 |
| Trial of `opt-level=s` in place of `z`                                            |             116,698 |
| Production split with `opt-level=z`                                               |              83,714 |
| Diagnostic split with heap sorting for option letters                             |              82,235 |
| Diagnostic split with allocation-free case folding                                |              82,158 |
| Diagnostic split with Binaryen data flow optimization                             |              81,675 |
| Final workspace build with Binaryen data flow optimization                        |              81,704 |

The error changes preserved the error strings, moved numeric error formatting off the
successful filter path and removed the Wasm boundary's format macro. No library error
path at that boundary used Debug formatting. Binaryen merge and inline tuning failed
to improve on the converged full client. The Wasm profile inherits one codegen unit from
release. Explicit panic abort is scoped to the split Wasm target.

## Startup

Fifty samples per module in the final build and 20 in the baseline. Each Wasm sample has a
distinct custom section to bypass reuse of compiled bytes. Node 26 starts the clock after reading the binary. Headless Chromium
156.0.8078.4 uses streaming compilation from a local response with 4x CPU throttling, with
timing starting when the response headers arrive. Wasm loader import happens before timing.
The baseline's other client run measured 32.30 ms p95.

| Module    | Node 26 median / p95 (ms) | Chromium median / p95 (ms) | Node 26 fallback import median / p95 (ms) |
| --------- | ------------------------: | -------------------------: | ----------------------------------------: |
| Client    |               1.92 / 5.97 |              20.55 / 28.20 |                               3.14 / 8.02 |
| Authoring |              3.79 / 18.75 |              21.90 / 29.90 |                              5.48 / 28.57 |

Workspace build results:

| Module     | Node 26 median / p95 (ms) | Chromium median / p95 (ms) | Node 26 fallback import median / p95 (ms) |
| ---------- | ------------------------: | -------------------------: | ----------------------------------------: |
| Client     |               0.94 / 1.21 |               8.85 / 21.60 |                               1.46 / 3.51 |
| Transforms |               1.02 / 2.03 |               8.75 / 16.60 |                               1.25 / 3.47 |
| Authoring  |               1.51 / 3.28 |              12.20 / 19.10 |                               1.55 / 2.52 |

The JavaScript import times include creation of a fresh module instance. The runtime can cache
the translated dependency after the first import, so these figures do not represent a cold
Hermes load.

## Matcher and EJSON throughput

The benchmark uses the six 1,000 document [R0 scenarios](../r0/README.md#standard-scenarios-1000-documents).
BSON serialization, loading the retained page and compiling the filter are outside the timer.
Each timed pass includes the call boundary and reads its decision bytes in JavaScript.
All results are checked against the corresponding handwritten predicate. The table reports
nanoseconds per document over the fastest of seven passes after warmup. Baseline timings:

| Scenario                | Node 26 Wasm | Node 26 JS | Bun Wasm | Bun JS |
| ----------------------- | -----------: | ---------: | -------: | -----: |
| Equality (DLS owner)    |       127.40 |     356.00 |   102.69 | 164.64 |
| Range and `$in`         |       358.94 |   1,698.84 |   317.64 | 669.34 |
| `$or` of three branches |       484.02 |   1,604.25 |   288.69 | 766.55 |
| Dotted path             |       337.09 |   1,029.77 |   197.46 | 567.55 |
| `$elemMatch`            |       402.95 |   1,688.92 |   331.05 | 842.75 |
| DLS and user filter     |       120.60 |     444.63 |   105.15 | 181.92 |

Against the R0 timings, Node exceeded the 1.2x budget on equality, dotted paths, `$elemMatch`
and the combined DLS and user filter. Bun's Wasm exceeded 1.2x on the combined filter
(105.15 ns against a budget of 104.76 ns).

Workspace build timings:

| Scenario                | Node 26 Wasm | Node 26 JS | Bun Wasm | Bun JS |
| ----------------------- | -----------: | ---------: | -------: | -----: |
| Equality (DLS owner)    |        57.56 |     147.02 |    77.38 | 127.10 |
| Range and `$in`         |       187.87 |     732.06 |   178.95 | 497.03 |
| `$or` of three branches |       211.01 |     751.85 |   209.78 | 504.58 |
| Dotted path             |       154.63 |     405.39 |   156.90 | 319.31 |
| `$elemMatch`            |       233.64 |     794.66 |   226.21 | 527.40 |
| DLS and user filter     |        68.21 |     225.40 |    73.08 | 149.96 |

The workspace Wasm run was within the 1.2× matcher budget in all six scenarios on both hosts.
The JavaScript fallback results are host runtime observations. The 3x gate calls for Hermes
and CSP measurements.

The EJSON benchmark parses and canonicalizes the complete JSON text of the typed protocol
fixture's server frames and checks identical output against the TypeScript codec. The numbers
include encoding the canonical result across the Wasm boundary and exclude frame validation.

| Runtime | TypeScript (µs/frame) | Wasm (µs/frame) | wasm2js (µs/frame) |
| ------- | --------------------: | --------------: | -----------------: |
| Node 26 |                  9.41 |           12.28 |              45.13 |
| Bun     |                  4.20 |            8.80 |              18.84 |

Workspace build:

| Runtime | TypeScript (µs/frame) | Wasm (µs/frame) | wasm2js (µs/frame) |
| ------- | --------------------: | --------------: | -----------------: |
| Node 26 |                  4.26 |            5.97 |              15.21 |
| Bun     |                  2.93 |            5.88 |              12.97 |

## Canopy.js adoption

Canopy.js vendors the client and transforms builds with `bun scripts/sync-wasm.ts` and loads both at
client creation (see the R2 adoption checkpoint in the plan 005 progress log for every result).
`root-entry.ts` builds the R0 live query app against a Canopy.js `src` folder with code splitting and
reports the entry chunk, the lazy chunks and the Wasm assets. `startup.mjs` serves that output to headless
Chromium at 4x CPU slowdown. Start Canopy on port 3000 with `MONGODB_URI=mongodb://localhost:37017/?replicaSet=rs0`
and `CANOPY_PUBLISHABLE_KEYS=canopy_pk_dev_test123456`. Use `--csp strict` to serve the page without
`'wasm-unsafe-eval'`.

Both builds time the first snapshot and first `ready` from the same inline script start. Each run uses a fresh
browser context and the app uses neither hydration nor document caching. The first `stale` or `ready` state
therefore carries the server snapshot, which may be empty. The TypeScript build emits both events in the same
state. The Rust build can show the snapshot as `stale` while the client core initializes.

The JSON reports median and p95 in `first_live_query_result_ms` (first snapshot),
`first_live_query_ready_ms` (first `ready`), and `live_query_ready_delay_ms` (the difference within each run).
Pass the TypeScript JSON from the same CSP configuration as `--baseline` to include `startup_gate` in the
Rust report. The gate compares first snapshot medians and allows at most 5% over TypeScript.

```sh
bun bench/baselines/r2/root-entry.ts --src <baseline>/src --out target/app-ts
bun bench/baselines/r2/root-entry.ts --src ../Canopy.js/src --out target/app-rust
fnm exec --using=26 -- node bench/baselines/r2/startup.mjs --dir target/app-ts --runs 50 > target/startup-ts.json
fnm exec --using=26 -- node bench/baselines/r2/startup.mjs --dir target/app-rust --runs 50 --baseline target/startup-ts.json
```

| Build of the R0 app   | Eager JavaScript (Brotli) | Loaded at client creation           | First live query median (ms) |
| --------------------- | ------------------------: | ----------------------------------- | ---------------------------: |
| TypeScript core       |                    23,785 | update engine chunk 4,436           |              255.4 and 289.2 |
| Rust core, Wasm       |                    17,723 | glue 4,682, Wasm 79,938 and 102,347 |              334.6 and 348.8 |
| Rust core, strict CSP |                    17,723 | wasm2js 108,783 and 138,713         |                        359.8 |

Each median is one round of 50 runs against `canopyd` from `bun run dev` on MongoDB 8.0.34.

After the BSON crossing and the deferred sort the core loads after first paint, so the first live query no
longer waits for it. The same R0 app, measured again in two interleaved rounds of 50 runs each:

| Build of the R0 app         | Eager JavaScript (Brotli) | Loaded after first paint            | First live query median (ms) |
| --------------------------- | ------------------------: | ----------------------------------- | ---------------------------: |
| TypeScript core             |                    23,787 | update engine chunk 4,437           |              194.8 and 190.2 |
| Rust core, Wasm             |                    21,040 | glue 4,763, Wasm 81,646 and 102,006 |              202.3 and 183.9 |
| TypeScript core, strict CSP |                    23,787 | update engine chunk 4,437           |                        194.9 |
| Rust core, strict CSP       |                    21,040 | wasm2js 110,828 and 137,803         |                        192.9 |

### Canopy.js engine microbenchmark

Install Canopy's workspace dependencies and have a built Canopy.js checkout available with
`dist/client/engine.js` and the Wasm assets under `dist/core/wasm`. To prepare a checkout that
already vendors the desired Wasm build, run `bun install --frozen-lockfile` and `bun run build`
inside Canopy.js. From the Canopy repository root:

```sh
node apps/studio/node_modules/@playwright/test/cli.js install chromium
bun bench/baselines/r2/engine-bench.mjs
fnm exec --using=26 -- node bench/baselines/r2/engine-bench.mjs
fnm exec --using=26 -- node bench/baselines/r2/engine-bench.mjs --chromium
```

The default checkout is the sibling `../Canopy.js`. Use `--canopy-js <checkout>` to select another
build and `--rounds <count>` to change the default of three rounds. Chromium runs headless through
Studio's Playwright install with CDP CPU throttling set to 4x.

Each round alternates TypeScript and Wasm within each workload. Matching times are nanoseconds per
document from the fastest of 15 passes after warmup, with ten scans of 1,000 documents per pass.
Both implementations are checked against the six handwritten predicates. The dotted path fixture
uses the frozen full matcher because the lite matcher refuses its regex. The other five use the
[frozen lite matcher](./reference/README.md). Cold scans use fresh document objects with identical
contents for every scan, prepared before timing. Warm scans reuse the same document objects,
allowing the engine to reuse retained BSON and decoded documents. The 1.2x matching gate uses
the warm number, because the client keeps the documents of a live query retained in the core and
matches them there. The cold number measures first contact, when the engine encodes the document and
matches it directly as BSON. The second encounter decodes it into an owned slot. First contact is
reported beside the gate and is outside its threshold.
Both timings include the engine call and reading the decisions, and exclude
filter compilation and engine startup.

Optimistic update times are microseconds per application, from the median of 30 batches of 200
applications. `single` reuses the same input document and update, `chained` feeds each result into
the next update within its batch, and `fresh` uses new documents and update specs prepared before the
clock starts. JSON output includes each round and the minimum and maximum across rounds for both
implementations and their paired Wasm to TypeScript ratios. Use a quiet machine for gate measurements.

#### First contact and retention stages

Run the same benchmark with `--match-stages --rounds 5 --canopy-js <baseline>` against a build
of Canopy.js `d4dcb90`. The stage probe uses all eight fields of `benchDocument`, including its
arrays and subdocuments, and the owner equality filter. It times ten batches of 1,000 documents
per pass, takes the fastest of 15 passes after three warmups, and reverses stage order every other
round. Figures are minimum to maximum across five rounds, in nanoseconds per document.

| Isolated stage                                                 |      Bun 1.4.5 |   Node 26.13.1 | Chromium 156 at 4x |
| -------------------------------------------------------------- | -------------: | -------------: | -----------------: |
| JavaScript BSON encoding and slab write                        |   978 to 1,172 | 1,303 to 1,337 |     5,230 to 6,000 |
| Assemble the joined buffer from encoded BSON                   |       25 to 30 |       18 to 19 |           20 to 70 |
| Allocate and copy into Wasm memory                             |         5 to 7 |         5 to 8 |           10 to 20 |
| Remember first encounter with WeakSet                          |       22 to 24 |       46 to 48 |          70 to 210 |
| First match on raw BSON, net of copy                           |     336 to 365 |     351 to 364 |       670 to 1,650 |
| Decode into owned Rust documents and retain slots, net of copy | 2,741 to 2,883 | 2,547 to 2,670 |    6,750 to 12,290 |
| Associate retained slots in WeakMap and register finalizers    |       45 to 58 |       59 to 62 |         110 to 270 |
| Match the retained documents directly through the slot binding |       22 to 23 |       24 to 26 |          50 to 140 |

The two net timings subtract the independently measured input allocation and copy from each
round. They include binding return work. Retention also includes Rust slot insertion and
returning the slot numbers. The stages exclude end to end lookup, merge and decision conversion,
so their spreads cannot be added to reproduce the end to end figures.

The revised engine writes consecutive BSON into a reusable JavaScript buffer and returns the
core's raw decisions immediately when the whole batch is new. The retained path uses the
protocol's batch decoder, which avoids allocating an intermediate vector of BSON slices.
Finalizer registration stays per object so each slot can be reclaimed when its document dies.
The input copy remains in the binding and accounts for at most 20 ns per document in this probe.

#### Matching before and after batch encoding

Each entry is the five round spread in Wasm nanoseconds per document, followed by the spread of
the paired Wasm to TypeScript ratios. The arrow separates Canopy `9e397129` and Canopy.js
`d4dcb90` from the revised build. Each round alternates TypeScript and Wasm. The warm gate
remains 1.2x. Median warm owner equality is 0.71x on Bun, 0.78x on Node and 1.45x on
Chromium. The other five Chromium scenarios stay within the gate across all five rounds.
Median cold owner equality fell 12% on Bun, 36% on Node and 28% on Chromium.
The client module is 81,328 Brotli bytes at quality 11, with 592 bytes of headroom. A second split
build reproduced all 25 generated assets byte for byte.

**Cold matching**

| Scenario             |                                                           Bun 1.4.5 |                                                        Node 26.13.1 |                                                    Chromium 156 at 4x |
| -------------------- | ------------------------------------------------------------------: | ------------------------------------------------------------------: | --------------------------------------------------------------------: |
| equality (DLS owner) | 1,881 to 2,090 (48.27 to 60.11x) → 1,690 to 1,909 (41.97 to 68.43x) | 2,630 to 2,790 (48.47 to 89.75x) → 1,706 to 1,928 (29.00 to 57.50x) |  8,050 to 10,050 (67.08 to 98.00x) → 6,910 to 7,630 (60.92 to 69.80x) |
| range and `$in`      |   2,214 to 2,412 (9.83 to 10.55x) → 2,013 to 2,199 (9.16 to 11.17x) |   2,960 to 3,160 (11.60 to 13.76x) → 2,023 to 2,131 (8.19 to 8.85x) |  9,710 to 11,020 (11.99 to 13.60x) → 8,530 to 9,190 (10.63 to 10.94x) |
| `$or` of 3 branches  |   2,251 to 2,440 (10.04 to 10.29x) → 2,055 to 2,218 (9.15 to 9.41x) |   3,036 to 3,215 (14.27 to 14.75x) → 2,081 to 2,163 (9.44 to 9.80x) | 10,210 to 11,420 (13.61 to 15.28x) → 8,800 to 9,670 (11.58 to 13.07x) |
| dotted path          | 2,209 to 2,378 (23.46 to 25.16x) → 1,951 to 2,120 (20.04 to 22.54x) | 2,946 to 3,023 (25.44 to 26.55x) → 1,997 to 2,070 (16.57 to 17.75x) | 10,930 to 13,210 (26.81 to 28.11x) → 8,570 to 9,510 (20.90 to 23.24x) |
| `$elemMatch`         | 2,266 to 2,433 (14.07 to 14.70x) → 2,024 to 2,175 (12.70 to 13.73x) | 2,959 to 3,108 (17.79 to 18.83x) → 2,009 to 2,180 (11.69 to 12.59x) | 11,150 to 11,660 (18.31 to 20.03x) → 8,570 to 9,450 (14.05 to 15.32x) |
| DLS and user filter  | 1,968 to 2,139 (36.93 to 44.56x) → 1,735 to 1,923 (33.21 to 39.49x) | 2,687 to 2,858 (43.34 to 45.46x) → 1,723 to 1,820 (25.38 to 29.38x) |  9,810 to 10,230 (40.24 to 44.73x) → 7,250 to 8,060 (30.58 to 34.30x) |

**Warm matching**

| Scenario             |                                               Bun 1.4.5 |                                            Node 26.13.1 |                                      Chromium 156 at 4x |
| -------------------- | ------------------------------------------------------: | ------------------------------------------------------: | ------------------------------------------------------: |
| equality (DLS owner) |     28 to 36 (0.65 to 1.48x) → 28 to 34 (0.64 to 1.62x) |     39 to 41 (0.78 to 1.46x) → 41 to 43 (0.77 to 1.51x) | 150 to 180 (1.50 to 1.80x) → 150 to 180 (1.25 to 1.60x) |
| range and `$in`      | 123 to 128 (0.50 to 0.62x) → 119 to 123 (0.52 to 0.71x) | 133 to 138 (0.53 to 0.57x) → 128 to 130 (0.51 to 0.55x) | 540 to 570 (0.68 to 0.75x) → 230 to 600 (0.59 to 0.75x) |
| `$or` of 3 branches  | 131 to 135 (0.57 to 0.60x) → 130 to 133 (0.57 to 0.68x) | 145 to 147 (0.66 to 0.71x) → 149 to 150 (0.68 to 0.70x) | 630 to 660 (0.78 to 0.86x) → 620 to 740 (0.80 to 0.88x) |
| dotted path          |     73 to 77 (0.77 to 0.90x) → 75 to 77 (0.71 to 0.92x) |     84 to 87 (0.75 to 0.79x) → 86 to 87 (0.74 to 0.79x) | 360 to 390 (0.86 to 0.91x) → 360 to 370 (0.86 to 0.90x) |
| `$elemMatch`         | 138 to 140 (0.86 to 0.97x) → 141 to 146 (0.84 to 1.05x) | 149 to 152 (0.89 to 0.93x) → 149 to 154 (0.86 to 0.90x) | 620 to 680 (1.00 to 1.07x) → 640 to 670 (1.05 to 1.10x) |
| DLS and user filter  |     43 to 44 (0.86 to 0.99x) → 42 to 45 (0.80 to 1.00x) |     53 to 55 (0.90 to 0.92x) → 52 to 57 (0.83 to 0.93x) | 220 to 230 (0.92 to 1.00x) → 220 to 220 (0.96 to 1.00x) |

### Retained string equality profile

Chromium 156 at 4× CPU slowdown profiled 15,000 scans of the same 1,000 documents after 3,000
warmup scans. The CDP CPU profiler sampled at 100 μs. A temporary split client build kept its
function names through wasm-bindgen and Binaryen while keeping the release optimization passes.
The benchmark checked that exactly one document matched per scan.

Of the time attributed to the scan, 69% was in Wasm and 31% was in JavaScript. Field lookup
accounted for 23%, terminal value handling and string comparison for 25%, and the Wasm batch
entry for 20%. The batch entry includes the slot lookup and matcher dispatch, which the compiler
inlined. JavaScript slot lookup, shared buffer writes and binding calls took 11%. Decision
conversion and the benchmark's loop over the returned array were inlined into the same
JavaScript frame and accounted for the remaining 20% together. These shares exclude idle,
browser and garbage collector frames and are rounded independently.

For owned documents, a single path segment with string or BSON Symbol equality now tests the
field directly. It still tests immediate array elements and treats missing fields and other
types as nonmatches. Raw BSON, dotted paths and array positions use the general traversal.

The warm Chromium owner ratio ranged from 1.23× to 1.64× at baseline and from
1.00× to 1.30× after the change. Four of the five revised rounds met the 1.2× gate.
The other five Chromium scenarios met the gate in every revised round. A JavaScript
decision lookup table gave a 1.20× median warm owner ratio in Chromium and increased
the median cold owner time to 7,180 ns per document, so the existing conversion was kept.
The release client module is 81,583 Brotli bytes at quality 11, leaving 337 bytes under
the limit. A second run of the checked in split build reproduced all 23 split assets byte for byte.

Five interleaved rounds per runtime measured the release artifacts with `engine-bench.mjs`.
Each cell shows the median Wasm nanoseconds per document and the median paired ratio to
TypeScript, from the batch encoding baseline (Canopy `e2158298`, Canopy.js `f3d8db9`)
to the owned equality change.

**Warm matching**

| Scenario             |                 Bun 1.4.5 |              Node 26.13.1 |        Chromium 156 at 4× |
| :------------------- | ------------------------: | ------------------------: | ------------------------: |
| equality (DLS owner) |   29 (0.75×) → 22 (0.49×) |   42 (0.82×) → 30 (0.58×) | 170 (1.50×) → 130 (1.17×) |
| range and `$in`      | 121 (0.52×) → 112 (0.48×) | 136 (0.48×) → 131 (0.51×) | 560 (0.73×) → 570 (0.73×) |
| `$or` of 3 branches  |  132 (0.58×) → 87 (0.35×) |  151 (0.67×) → 97 (0.45×) | 650 (0.89×) → 420 (0.55×) |
| dotted path          |   75 (0.76×) → 75 (0.78×) |   89 (0.77×) → 88 (0.77×) | 370 (0.92×) → 360 (0.88×) |
| `$elemMatch`         | 143 (0.86×) → 125 (0.72×) | 148 (0.87×) → 133 (0.77×) | 640 (1.05×) → 570 (0.93×) |
| DLS and user filter  |   43 (0.96×) → 35 (0.74×) |   53 (0.88×) → 45 (0.75×) | 220 (1.00×) → 190 (0.86×) |

**Cold matching**

| Scenario             |                       Bun 1.4.5 |                    Node 26.13.1 |              Chromium 156 at 4× |
| :------------------- | ------------------------------: | ------------------------------: | ------------------------------: |
| equality (DLS owner) | 1,772 (43.82×) → 1,869 (42.32×) | 1,785 (32.55×) → 1,759 (32.09×) | 7,250 (60.50×) → 6,970 (63.00×) |
| range and `$in`      |   2,112 (9.24×) → 2,172 (9.38×) |   2,078 (7.45×) → 2,027 (7.84×) | 8,560 (10.97×) → 8,690 (10.36×) |
| `$or` of 3 branches  |   2,152 (9.22×) → 2,258 (9.03×) |   2,133 (9.49×) → 2,104 (9.94×) | 9,390 (12.31×) → 9,230 (12.17×) |
| dotted path          | 2,077 (20.62×) → 2,153 (21.36×) | 2,091 (17.43×) → 2,032 (17.45×) | 9,160 (21.50×) → 8,880 (21.98×) |
| `$elemMatch`         | 2,137 (12.73×) → 2,198 (12.76×) | 2,119 (12.76×) → 2,095 (11.92×) | 8,660 (14.20×) → 9,000 (14.84×) |
| DLS and user filter  | 1,857 (38.06×) → 1,922 (37.58×) | 1,820 (28.28×) → 1,759 (27.46×) | 7,370 (33.64×) → 7,650 (33.74×) |

## Measurements (2026-11-26)

Measurements on Windows 11 with an AMD processor under an idle machine state (reported processor load was 5% to 10%). Canopy.js was built from commit `0307378` on `refactor/rust-core`, where a live query reports ready status only after optimistic changes apply and the Rust core finishes initialization.

### Commands

```sh
# Canopy.js build
cd D:\Coding\Canopy.js
bun run build

# Engine microbenchmarks (5 rounds per host)
bun bench/baselines/r2/engine-bench.mjs --rounds 5
fnm exec --using=26 -- node bench/baselines/r2/engine-bench.mjs --rounds 5
fnm exec --using=26 -- node bench/baselines/r2/engine-bench.mjs --chromium --rounds 5

# Root entry builds and startup measurements (2 interleaved rounds of 50 runs, strict CSP too)
# With Canopy server running on port 3000 against MONGODB_URI=mongodb://localhost:37017/?replicaSet=rs0
bun bench/baselines/r2/root-entry.ts --src <baseline>/src --out target/app-ts
bun bench/baselines/r2/root-entry.ts --src ../Canopy.js/src --out target/app-rust
fnm exec --using=26 -- node bench/baselines/r2/startup.mjs --dir target/app-ts --runs 50
fnm exec --using=26 -- node bench/baselines/r2/startup.mjs --dir target/app-rust --runs 50
fnm exec --using=26 -- node bench/baselines/r2/startup.mjs --dir target/app-ts --runs 50 --csp strict
fnm exec --using=26 -- node bench/baselines/r2/startup.mjs --dir target/app-rust --runs 50 --csp strict
```

### Root entry and bundle size

| Build of the R0 app | Eager JavaScript (Brotli) | Lazy assets and Wasm modules                            | Total Brotli |
| ------------------- | ------------------------: | ------------------------------------------------------- | -----------: |
| TypeScript baseline |                    23,582 | update engine chunk 4,430                               |       28,012 |
| Rust core build     |                    21,408 | client Wasm 81,126, transforms Wasm 134,634, glue 4,910 |      545,119 |

The standalone client Wasm module is 81,126 Brotli bytes, meeting the 81,920 byte gate (80 KB). Eager JavaScript is 21,408 Brotli bytes, which is 2,174 bytes smaller than the TypeScript baseline entry.

### Startup first live query

These historical runs timed the first `ready` state. With Canopy.js commit `0307378`, the Rust query reports
ready once the core has loaded. A first snapshot comparison for the startup gate requires running the updated
benchmark. Module evaluation and first ready results over 50 runs per sample:

| Build and configuration | Evaluation median / p95 (ms) | First ready median / p95 (ms) | Wasm requests per run |
| ----------------------- | ---------------------------: | ----------------------------: | --------------------: |
| TypeScript round 1      |                28.80 / 31.60 |                97.30 / 118.40 |                     0 |
| Rust core round 1       |                 6.50 / 27.50 |               144.45 / 158.60 |                     2 |
| TypeScript round 2      |                28.25 / 30.50 |                 94.80 / 99.00 |                     0 |
| Rust core round 2       |                 6.45 / 26.90 |               148.40 / 164.00 |                     2 |
| TypeScript strict CSP   |                28.00 / 30.60 |                94.15 / 106.30 |                     0 |
| Rust core strict CSP    |                 6.30 / 27.00 |               195.95 / 207.10 |                     2 |

Module evaluation is 6.45 ms to 6.50 ms median in the two Rust runs without strict CSP. First ready is
144.45 ms and 148.40 ms in those runs, compared with 97.30 ms and 94.80 ms on the TypeScript baseline.

### First snapshot and startup gate (2026-11-26)

Measurements on Windows 11 with an AMD processor under an idle machine state (measured CPU load was 5%). Headless Chromium at 4x CPU slowdown loaded the R0 app built by `root-entry.ts` over two interleaved rounds of 50 runs for the TypeScript baseline and Rust core with default CSP, and one round of 50 runs each with strict CSP (`script-src 'self' 'nonce-r2startup'`). The Canopy dev server ran on port 3000 against a MongoDB replica set on port 37017 with publishable key `canopy_pk_dev_test123456`. Each Rust run passed the TypeScript JSON of the same CSP configuration as `--baseline`.

| Build and configuration | Evaluation median / p95 (ms) | First snapshot median / p95 (ms) | First ready median / p95 (ms) | Delay median / p95 (ms) |        Startup gate verdict |
| ----------------------- | ---------------------------: | -------------------------------: | ----------------------------: | ----------------------: | --------------------------: |
| TypeScript round 1      |                28.15 / 31.20 |                   96.15 / 104.80 |                96.15 / 104.80 |             0.00 / 0.00 |                    Baseline |
| Rust core round 1       |                  6.45 / 7.80 |                   95.10 / 113.20 |               150.00 / 174.80 |           55.65 / 65.10 | Pass (1.09% faster than TS) |
| TypeScript round 2      |                28.60 / 30.50 |                   97.80 / 102.20 |                97.80 / 102.20 |             0.00 / 0.00 |                    Baseline |
| Rust core round 2       |                 6.40 / 27.20 |                   95.35 / 102.60 |               150.20 / 156.80 |           55.20 / 59.90 | Pass (2.51% faster than TS) |
| TypeScript strict CSP   |                27.75 / 29.60 |                   95.05 / 106.30 |                95.05 / 106.30 |             0.00 / 0.00 |                    Baseline |
| Rust core strict CSP    |                 6.30 / 26.10 |                   96.10 / 102.70 |               200.80 / 223.40 |         104.60 / 121.90 |       Pass (+1.10% over TS) |

All startup gate criteria pass:

1. First snapshot timing: the startup gate requires the first snapshot shown (stale or ready) to be at most 5% over the TypeScript baseline. The Rust core first snapshot median was 95.10 ms in round 1 (1.09% faster than TypeScript at 96.15 ms), 95.35 ms in round 2 (2.51% faster than TypeScript at 97.80 ms), and 96.10 ms under strict CSP (1.10% over TypeScript at 95.05 ms, well within the 5% allowance).
2. Module evaluation: module compile and instantiate is 6.30 ms to 6.45 ms median across all Rust configurations (p95 between 7.80 ms and 27.20 ms), passing the 30 ms threshold.
3. Delay to ready: the live query shows its first server snapshot immediately as stale, then reports ready once the client core has loaded and optimistic changes apply. The median delay between the first snapshot and the ready state was 55.65 ms in round 1, 55.20 ms in round 2, and 104.60 ms under strict CSP with wasm2js fallback.

### Engine matching throughput (nanoseconds per document)

These runs used repeated document objects, the warm number the gate uses. Values are median [spread
min .. max] across 5 interleaved rounds.

| Scenario                |            Bun TypeScript |                  Bun Wasm (ratio) |        Node 26 TypeScript |              Node 26 Wasm (ratio) |    Chromium 4x TypeScript |          Chromium 4x Wasm (ratio) |
| ----------------------- | ------------------------: | --------------------------------: | ------------------------: | --------------------------------: | ------------------------: | --------------------------------: |
| equality (DLS owner)    |    41.45 [30.08 .. 45.03] |    28.61 [28.08 .. 37.26] (0.69x) |    49.42 [27.04 .. 49.62] |    47.51 [45.94 .. 51.09] (1.00x) |  100.00 [90.00 .. 120.00] | 200.00 [190.00 .. 200.00] (1.90x) |
| range and `$in`         | 240.62 [204.98 .. 263.44] | 122.60 [121.11 .. 124.77] (0.51x) | 248.17 [238.14 .. 252.59] | 138.39 [135.82 .. 140.01] (0.56x) | 800.00 [750.00 .. 840.00] | 590.00 [570.00 .. 630.00] (0.74x) |
| `$or` of three branches | 227.73 [217.36 .. 245.24] | 134.17 [132.80 .. 134.71] (0.59x) | 201.84 [200.73 .. 204.38] | 151.64 [150.48 .. 155.55] (0.75x) | 770.00 [710.00 .. 820.00] | 680.00 [650.00 .. 690.00] (0.88x) |
| dotted path             |   94.97 [84.36 .. 118.59] |    77.04 [76.17 .. 77.81] (0.82x) | 111.00 [107.44 .. 112.75] |    96.02 [94.76 .. 99.75] (0.88x) | 400.00 [400.00 .. 410.00] | 400.00 [400.00 .. 420.00] (1.00x) |
| `$elemMatch`            | 148.91 [142.01 .. 178.35] | 136.68 [134.91 .. 137.62] (0.92x) | 169.17 [164.90 .. 171.85] | 156.39 [155.88 .. 160.93] (0.94x) | 590.00 [580.00 .. 610.00] | 660.00 [650.00 .. 670.00] (1.12x) |
| DLS and user filter     |    44.46 [38.20 .. 54.78] |    47.61 [46.11 .. 48.97] (1.05x) |    57.18 [55.05 .. 59.02] |    63.77 [63.48 .. 67.85] (1.14x) | 210.00 [200.00 .. 220.00] | 270.00 [260.00 .. 280.00] (1.30x) |

The earlier figures for Chromium 4x equality (1.90x) and DLS and user filter (1.30x) in the measurements above did not reproduce in controlled runs against baseline Canopy.js `73b8da9`; see the Chromium matching optimization round below for the definitive measurements.

### Optimistic update latency (microseconds per operation)

Values are median [spread min .. max] across 5 interleaved rounds.

| Mode    |      Bun TypeScript |                Bun Wasm (ratio) |  Node 26 TypeScript |        Node 26 Wasm (ratio) | Chromium 4x TypeScript |       Chromium 4x Wasm (ratio) |
| ------- | ------------------: | ------------------------------: | ------------------: | --------------------------: | ---------------------: | -----------------------------: |
| single  | 1.06 [1.05 .. 1.83] |     4.62 [3.53 .. 7.31] (3.99x) | 1.34 [1.33 .. 2.59] | 4.33 [4.30 .. 4.92] (3.20x) |    7.75 [7.00 .. 8.00] | 22.75 [21.25 .. 23.50] (3.03x) |
| chained | 1.07 [1.05 .. 1.36] |     5.39 [3.74 .. 7.13] (4.99x) | 1.41 [1.33 .. 2.00] | 4.36 [4.13 .. 4.57] (2.93x) |    5.50 [5.00 .. 6.00] | 19.75 [19.00 .. 20.75] (3.59x) |
| fresh   | 1.08 [1.06 .. 1.15] | 16.13 [14.81 .. 16.71] (14.56x) | 1.36 [1.34 .. 1.76] | 8.56 [8.42 .. 9.42] (6.30x) |    5.75 [5.25 .. 6.00] | 41.50 [39.50 .. 42.50] (7.09x) |

### Optimistic update optimization round (single crossing and bounded ring)

#### Profile and root cause

Warm profiling of one update of the six field note with `$set` plus `$inc` (microseconds):
frozen TypeScript updater was 1.44 µs on Bun and 1.94 µs on Node; `engine.applyUpdate` before the change was
7.19 µs on Bun and 3.93 µs on Node; `UpdateCache.update` with a new slot freed immediately was 2.05 µs on Bun
and 2.01 µs on Node, but with the slot kept it rose to 3.27 µs on Bun and 2.03 µs on Node; JavaScript decode of
changes was 0.19 µs on Bun and 0.43 µs on Node.

The root cause was retention: every update result was retained in a Rust slot that was freed only when JavaScript
`FinalizationRegistry` finalizers ran, allowing retained documents to accumulate in linear memory (worst on Bun),
combined with approximately six boundary crossings per update operation.

#### Implementation change

The update pipeline was streamlined in Canopy commit `b752097e` and Canopy.js commit `73b8da9`:

1. `UpdateCache` retains the 256 documents updated last in a fixed ring buffer with identifiers that are never
   reused (up to 2^53). If an update targets an evicted document, the cache returns -1 and the engine sends the
   document again. This removes the need for `FinalizationRegistry` tracking on updates.
2. A single crossing per update: `reserveInput` prepares linear memory for the update BSON, `update(id, length, now)`
   executes the update and returns the document identifier, `output()` exposes the result words, and `takeError()`
   extracts errors.
3. Update changes are encoded straight to BSON in linear memory using `canopy_protocol::bson::encode_fields`.
4. The clock parameter is passed directly as a numeric timestamp. The transforms module exports `updateMemory()`.

#### Before and after update latency

Measurements across 5 rounds comparing Canopy.js `843aeb2` (before) with Canopy `b752097e` and Canopy.js `73b8da9`
(after), measured back to back on a quiet machine (about 11% CPU load). Figures report minimum to maximum Wasm
microseconds per update across 5 rounds with median in parentheses, followed by paired ratios to the frozen
TypeScript updater.

| Runtime and mode    | Before Wasm µs (median) | Before ratio to TS | After Wasm µs (median) | After ratio to TS | Gate verdict |
| ------------------- | ----------------------: | -----------------: | ---------------------: | ----------------: | -----------: |
| Bun single          |     3.08 to 5.68 (4.53) |      2.83 to 4.20x |    2.24 to 4.25 (2.27) |     1.66 to 2.17x |         Pass |
| Bun chained         |     3.35 to 4.90 (4.04) |      2.28 to 4.58x |    2.18 to 2.47 (2.26) |     1.83 to 2.16x |         Pass |
| Bun fresh           |  12.97 to 14.28 (13.85) |    11.13 to 12.36x |    4.88 to 5.42 (4.94) |     4.55 to 4.82x |    Not gated |
| Node 26 single      |     3.93 to 4.62 (4.19) |      1.89 to 3.29x |    2.50 to 3.00 (2.53) |     1.52 to 1.92x |         Pass |
| Node 26 chained     |     3.83 to 4.23 (3.99) |      2.20 to 3.14x |    2.49 to 2.71 (2.51) |     1.61 to 1.90x |         Pass |
| Node 26 fresh       |     7.50 to 8.24 (7.71) |      4.44 to 6.13x |    5.32 to 5.75 (5.43) |     3.47 to 4.09x |    Not gated |
| Chromium 4x single  |  18.50 to 19.50 (18.75) |      2.85 to 2.89x | 13.25 to 14.50 (14.00) |     1.89 to 2.23x |         Pass |
| Chromium 4x chained |  16.50 to 17.00 (17.00) |      3.00 to 3.40x | 12.00 to 14.00 (12.25) |     2.00 to 2.55x |         Pass |
| Chromium 4x fresh   |  34.25 to 37.25 (35.25) |      6.85 to 7.45x | 26.75 to 27.75 (27.50) |     5.35 to 5.55x |    Not gated |

The optimistic update gate (at most 3x and under 50 µs for single and chained) is now met across every host.
Warm matching ratios remain unchanged within noise. The client Wasm module is 81,467 Brotli bytes against the
81,920 byte gate (453 bytes of headroom).

### Chromium matching optimization round (slot reuse and direct string equality)

#### Profile and root cause

Warm profiling of owner equality in Chromium 156 at 4x CPU slowdown:
the WebAssembly crossing happens once per batch and was not the cost. `Document::get` accounted for 30% of execution time (String::eq then memcmp compiled to a loop over single bytes in the size optimized module). The per document call chain accounted for 26% (dynamic call to the compiled test, Result read and drop). JavaScript WeakMap slot lookup took about 16 ns per document at 4x CPU slowdown, and decision conversion took about 15 ns per document.

#### Implementation changes

The matching path was optimized in Canopy commit `f0100c2d` and Canopy.js commit `9a46df9`:

1. Per filter last batch slot reuse in Canopy.js (`9a46df9`): each compiled filter remembers the page of documents it matched last and their assigned slots. When the next match call receives the same documents in the same order, WeakMap lookups are skipped completely. Slot lookup drops from 16 ns to 3 ns per document at 4x CPU slowdown. The filter retains one page of documents until the next match call or `free()`, preserving assigned slots without caching match decisions.
2. Direct owner equality in `CompiledFilter::matches` (`f0100c2d`): when a whole filter is one top level field equal to a string or BSON Symbol, the compiled filter stores the field name and text and resolves an owned document directly through the fast path helper, bypassing the dynamic test call and Result read and drop.
3. Four byte at a time string compare (`f0100c2d`): field names and string values compare four bytes at a time in the single field equality path, replacing the byte loop of memcmp in the size optimized client module.
4. Inline hints on critical matching functions.

Update latency remains unchanged.

#### Before and after matching throughput

Measurements across 5 rounds comparing baseline Canopy.js `73b8da9` (before) with Canopy `f0100c2d` and Canopy.js `9a46df9` (after) on an AMD Ryzen 5 5600H (12 threads). Baseline runs had 9 to 12% processor load; final runs had 2 to 10% load. Microbenchmarks used `engine-bench.mjs --rounds 5`.

Warm equality in Chromium at 4x CPU slowdown dropped from 120 to 130 ns down to 80 to 90 ns per document (ratio 1.00 to 1.30x down to 0.67 to 0.80x). Each entry reports the five round spread in Wasm nanoseconds per document, followed by the spread of paired Wasm to TypeScript ratios:

| Scenario             |                                                       Bun 1.4.5 |                                                    Node 26.13.1 |                                              Chromium 156 at 4x | Gate verdict |
| -------------------- | --------------------------------------------------------------: | --------------------------------------------------------------: | --------------------------------------------------------------: | -----------: |
| equality (DLS owner) |     19.2 to 26.0 (0.45 to 1.24x) → 15.2 to 21.3 (0.36 to 0.98x) |     28.2 to 32.3 (0.56 to 1.08x) → 19.5 to 20.5 (0.40 to 0.78x) |   120.0 to 130.0 (1.00 to 1.30x) → 80.0 to 90.0 (0.67 to 0.80x) |         Pass |
| range and `$in`      | 133.0 to 140.4 (0.60 to 0.76x) → 120.7 to 124.7 (0.52 to 0.62x) | 127.0 to 134.5 (0.52 to 0.57x) → 124.0 to 129.4 (0.47 to 0.55x) | 520.0 to 710.0 (0.71 to 0.92x) → 540.0 to 570.0 (0.71 to 0.75x) |         Pass |
| `$or` of 3 branches  |     94.8 to 96.2 (0.43 to 0.52x) → 78.6 to 80.0 (0.35 to 0.39x) | 108.4 to 114.0 (0.49 to 0.54x) → 103.9 to 109.4 (0.50 to 0.54x) | 460.0 to 480.0 (0.60 to 0.71x) → 430.0 to 460.0 (0.57 to 0.63x) |         Pass |
| dotted path          |     87.8 to 91.1 (0.90 to 1.08x) → 62.2 to 65.6 (0.66 to 0.81x) |     77.4 to 79.1 (0.72 to 0.73x) → 73.0 to 76.0 (0.67 to 0.71x) | 300.0 to 450.0 (0.79 to 1.18x) → 300.0 to 320.0 (0.77 to 0.82x) |         Pass |
| `$elemMatch`         | 102.0 to 103.7 (0.67 to 0.76x) → 102.8 to 105.1 (0.63 to 0.75x) | 109.9 to 114.7 (0.68 to 0.70x) → 113.8 to 117.5 (0.68 to 0.73x) | 460.0 to 490.0 (0.78 to 0.87x) → 500.0 to 510.0 (0.82 to 0.85x) |         Pass |
| DLS and user filter  |     34.3 to 35.7 (0.69 to 0.80x) → 32.5 to 35.0 (0.68 to 0.78x) |     44.1 to 46.0 (0.76 to 0.82x) → 42.0 to 44.1 (0.75 to 0.77x) | 180.0 to 180.0 (0.82 to 0.90x) → 190.0 to 200.0 (0.86 to 0.91x) |         Pass |

The 1.2x matching gate now passes for all six filters on all three hosts in every round, with the worst ratio observed being 0.98x. An earlier preliminary note suggesting Chromium 4x was 1.90x on equality and 1.30x on DLS and user filter did not reproduce under controlled runs with baseline Canopy.js `73b8da9` (where equality was 1.00 to 1.30x and DLS and user filter was 0.82 to 0.90x).

The client module is 81,835 Brotli bytes, 85 bytes under the 81,920 byte gate. Headroom is narrow: the next client module change will hit the gate. With this round, every R2 speed gate in plan 005 §7 is met (size, startup, matching, update), except Hermes which the maintainer accepted as a known gap.

## Quiet machine confirmation (2026-11-30)

Azure Central India, `Standard_D4s_v3` with 4 vCPUs and 16 GiB provisioned RAM.
The x64 guest reported Intel Xeon Platinum 8272CL at 2.60 GHz, Ubuntu 24.04.5 LTS and kernel
`6.8.0-1074-azure`. Ten second samples averaged 96.50% idle before the Bun and Node runs,
98.75% idle before the Chromium run and 99.00% idle after startup. CPU steal was 0.00%
in all three samples. Tool versions were Bun 1.4.4, Node 26.13.1 via fnm, Chromium 156.0.8078.4
via Playwright 1.64.1, Rust and Cargo 1.100.0, Binaryen 133, wasm-bindgen 0.2.130 and MongoDB 8.0.34.

Canopy was at `d8cbe428` and Canopy.js was at `ce09f7e`. The startup TypeScript app used
Canopy.js `a3e4a12`, the revision used for the [frozen engine reference](./reference/README.md).
The locally rebuilt and vendored client Wasm files had the same SHA-256 digest.
The startup server ran release `canopyd` via `bun run dev --port 3000` against the local
replica set on port 37801.

The VM booted the Azure LTS 6.8 kernel for MongoDB compatibility. The archived Canopy checkout
needed local Git metadata for the frozen install's hook. The first Chromium engine launch
stopped before timing because Studio could not resolve `esbuild`. A symlink to the locked
0.28.2 copy in the workspace install resolved it. The successful launch completed all five
rounds. The completed Bun and Node measurements were retained.

Engine entries show the median and the minimum to maximum over five rounds.
Ratios use paired measurements. The warm matching limit is 1.2x in every round.
The single and chained update limits are 3x and strictly under 50 µs in every round.
The startup comparison uses two interleaved pairs of 50 runs under default CSP and one
pair of 50 under strict CSP. The first snapshot median may grow by at most 5% in each pair.

### Warm matching (ns per document)

| Scenario                | Bun TypeScript            | Bun Wasm (ratio)                                 | Node 26 TypeScript        | Node 26 Wasm (ratio)                             | Chromium 4x TypeScript       | Chromium 4x Wasm (ratio)                         | Gate verdict |
| ----------------------- | ------------------------- | ------------------------------------------------ | ------------------------- | ------------------------------------------------ | ---------------------------- | ------------------------------------------------ | ------------ |
| Equality (DLS owner)    | 88.14 [43.28 to 93.15]    | 27.45 [27.31 to 39.04] (0.31 [0.29 to 0.90]x)    | 98.70 [49.33 to 99.06]    | 35.93 [33.03 to 38.07] (0.38 [0.34 to 0.73]x)    | 220.00 [150.00 to 240.00]    | 120.00 [100.00 to 160.00] (0.67 [0.54 to 0.75]x) | Pass         |
| Range and `$in`         | 474.18 [334.69 to 481.84] | 203.97 [202.58 to 211.51] (0.43 [0.42 to 0.61]x) | 541.44 [493.82 to 545.79] | 190.97 [189.11 to 193.04] (0.35 [0.35 to 0.39]x) | 1520.00 [1430.00 to 1590.00] | 800.00 [480.00 to 860.00] (0.52 [0.32 to 0.56]x) | Pass         |
| `$or` of three branches | 428.22 [343.24 to 436.20] | 133.18 [132.60 to 133.81] (0.31 [0.31 to 0.39]x) | 422.78 [420.00 to 423.85] | 148.24 [147.90 to 149.24] (0.35 [0.35 to 0.35]x) | 1550.00 [1520.00 to 1580.00] | 620.00 [570.00 to 630.00] (0.39 [0.37 to 0.41]x) | Pass         |
| Dotted path             | 216.15 [184.00 to 226.11] | 116.07 [114.81 to 116.70] (0.53 [0.51 to 0.63]x) | 221.75 [218.76 to 223.79] | 117.49 [115.99 to 119.42] (0.53 [0.53 to 0.54]x) | 780.00 [200.00 to 880.00]    | 480.00 [120.00 to 490.00] (0.60 [0.56 to 0.62]x) | Pass         |
| `$elemMatch`            | 359.82 [307.97 to 366.54] | 171.49 [168.52 to 172.56] (0.48 [0.47 to 0.55]x) | 338.94 [335.93 to 340.76] | 175.13 [172.86 to 175.76] (0.52 [0.51 to 0.52]x) | 1270.00 [1020.00 to 1350.00] | 720.00 [480.00 to 840.00] (0.57 [0.47 to 0.62]x) | Pass         |
| DLS and user filter     | 99.05 [98.78 to 109.71]   | 53.31 [52.92 to 53.35] (0.53 [0.49 to 0.54]x)    | 111.36 [110.88 to 113.80] | 64.86 [64.67 to 66.08] (0.58 [0.57 to 0.59]x)    | 400.00 [370.00 to 420.00]    | 210.00 [70.00 to 220.00] (0.50 [0.18 to 0.59]x)  | Pass         |

### Cold matching (ns per document)

| Scenario                | Bun TypeScript            | Bun Wasm (ratio)                                       | Node 26 TypeScript        | Node 26 Wasm (ratio)                                   | Chromium 4x TypeScript       | Chromium 4x Wasm (ratio)                                  | Gate verdict |
| ----------------------- | ------------------------- | ------------------------------------------------------ | ------------------------- | ------------------------------------------------------ | ---------------------------- | --------------------------------------------------------- | ------------ |
| Equality (DLS owner)    | 107.35 [79.73 to 109.30]  | 3322.13 [3221.34 to 3338.82] (30.96 [30.39 to 40.40]x) | 126.86 [80.81 to 140.09]  | 3562.30 [3530.57 to 3586.75] (27.84 [25.20 to 44.38]x) | 310.00 [240.00 to 350.00]    | 14500.00 [13310.00 to 15950.00] (45.94 [42.66 to 61.35]x) | Ungated      |
| Range and `$in`         | 481.11 [342.77 to 482.45] | 3823.51 [3798.22 to 3906.96] (8.02 [7.89 to 11.10]x)   | 599.83 [577.29 to 623.17] | 4077.13 [4063.66 to 4100.70] (6.77 [6.54 to 7.10]x)    | 1690.00 [1630.00 to 1780.00] | 16930.00 [14560.00 to 17720.00] (9.78 [8.93 to 10.24]x)   | Ungated      |
| `$or` of three branches | 446.01 [357.36 to 468.56] | 3936.30 [3852.34 to 3960.21] (8.78 [8.40 to 10.78]x)   | 459.47 [456.25 to 463.78] | 4165.21 [4164.72 to 4200.10] (9.08 [8.98 to 9.13]x)    | 1630.00 [1170.00 to 1660.00] | 17020.00 [15250.00 to 18200.00] (10.44 [9.65 to 15.15]x)  | Ungated      |
| Dotted path             | 225.88 [194.83 to 227.83] | 3814.70 [3793.75 to 3847.10] (16.99 [16.83 to 19.47]x) | 271.08 [252.81 to 278.37] | 4027.65 [3986.14 to 4043.81] (14.70 [14.42 to 16.00]x) | 900.00 [210.00 to 940.00]    | 16970.00 [16240.00 to 17580.00] (18.86 [18.16 to 77.33]x) | Ungated      |
| `$elemMatch`            | 384.35 [354.51 to 392.40] | 3835.64 [3790.40 to 3911.10] (9.97 [9.78 to 10.69]x)   | 360.66 [357.79 to 364.97] | 4087.88 [4076.43 to 4095.50] (11.31 [11.22 to 11.43]x) | 1340.00 [1310.00 to 1380.00] | 17130.00 [16580.00 to 17860.00] (12.82 [12.66 to 12.98]x) | Ungated      |
| DLS and user filter     | 122.39 [121.15 to 129.35] | 3385.24 [3344.05 to 3411.43] (27.66 [25.85 to 28.13]x) | 153.16 [148.59 to 154.71] | 3616.41 [3604.87 to 3640.90] (23.61 [23.38 to 24.26]x) | 500.00 [480.00 to 530.00]    | 15050.00 [14150.00 to 15660.00] (30.94 [27.75 to 31.35]x) | Ungated      |

### Optimistic update (µs per operation)

| Scenario | Bun TypeScript      | Bun Wasm (ratio)                           | Node 26 TypeScript  | Node 26 Wasm (ratio)                        | Chromium 4x TypeScript | Chromium 4x Wasm (ratio)                      | Gate verdict |
| -------- | ------------------- | ------------------------------------------ | ------------------- | ------------------------------------------- | ---------------------- | --------------------------------------------- | ------------ |
| Single   | 1.59 [1.59 to 5.46] | 3.51 [3.45 to 7.75] (2.18 [1.42 to 2.21]x) | 2.18 [2.17 to 3.58] | 4.14 [4.04 to 5.49] (1.86 [1.51 to 1.91]x)  | 10.50 [10.00 to 11.50] | 21.25 [20.00 to 22.75] (1.98 [1.90 to 2.12]x) | Pass         |
| Chained  | 1.57 [1.56 to 4.23] | 3.42 [3.35 to 6.18] (2.15 [1.46 to 2.18]x) | 2.19 [2.18 to 2.74] | 4.06 [4.02 to 4.45] (1.84 [1.56 to 1.86]x)  | 9.00 [8.50 to 10.00]   | 18.25 [17.75 to 18.50] (1.97 [1.85 to 2.15]x) | Pass         |
| Fresh    | 1.64 [1.63 to 1.73] | 7.77 [7.63 to 8.36] (4.76 [4.66 to 4.83]x) | 2.23 [2.22 to 2.70] | 9.32 [9.12 to 10.08] (4.16 [3.73 to 4.18]x) | 8.00 [7.75 to 8.50]    | 42.75 [42.25 to 43.25] (5.37 [5.00 to 5.45]x) | Ungated      |

### First live query at 4x Chromium CPU slowdown

| Build and configuration | Evaluation median / p95 (ms) | First snapshot median / p95 (ms) | First ready median / p95 (ms) | Delay median / p95 (ms) | Wasm requests per run | Snapshot gate |
| ----------------------- | ---------------------------- | -------------------------------- | ----------------------------- | ----------------------- | --------------------- | ------------- |
| TypeScript, Round 1     | 22.40 / 26.50                | 132.50 / 143.60                  | 132.50 / 143.60               | 0.00 / 0.00             | 0                     | Baseline      |
| Rust core, Round 1      | 10.80 / 20.90                | 131.40 / 142.20                  | 210.20 / 220.80               | 77.45 / 86.20           | 2                     | Pass (-0.83%) |
| TypeScript, Round 2     | 22.40 / 27.80                | 130.45 / 138.90                  | 130.45 / 138.90               | 0.00 / 0.00             | 0                     | Baseline      |
| Rust core, Round 2      | 11.15 / 21.10                | 137.55 / 146.70                  | 218.70 / 240.10               | 80.90 / 98.40           | 2                     | Fail (+5.44%) |
| TypeScript, Strict CSP  | 23.30 / 28.10                | 134.15 / 146.80                  | 134.15 / 146.80               | 0.00 / 0.00             | 0                     | Baseline      |
| Rust core, Strict CSP   | 10.90 / 21.70                | 132.70 / 143.20                  | 311.90 / 338.00               | 177.95 / 213.00         | 2                     | Pass (-1.08%) |

The worst warm matching ratio was 0.90x. The worst gated update ratio was 2.21x and the
slowest gated update was 22.75 µs. Both gates pass. Cold matching and fresh updates are
diagnostic measurements.

Streaming compile and instantiate of the client module passed at 13.20 ms median and
14.90 ms p95 across 50 Chromium runs at 4x CPU slowdown, against the 30 ms limit.
The client module was 78,049 Brotli bytes. Eager app JavaScript was 23,654 Brotli bytes
for TypeScript and 21,880 bytes for Rust.

The overall first snapshot gate fails on this VM. The second default CSP pair measured
137.55 ms against 130.45 ms for TypeScript, or 5.44% slower. The first default CSP pair and
the strict CSP pair passed. The strict CSP runner counted two Wasm fetches per Rust page.

## Client JavaScript translation experiments

All variants used the same split client module and Binaryen 133. Client Wasm measured 81,583
Brotli bytes at quality 11, already 255 bytes above the requested 81,328 byte limit. The three
generated Wasm files kept their SHA-256 hashes listed below. Two independent split builds into
scratch output directories reproduced all 23 files, including the client, transforms and
authoring translations.

- Client: `4a87673c784fd9f966d8192a567c3a8f4b50f181db7c5de081b5c1c885015f70`
- Transforms: `a32f28c449723bd95c39a0d30c1ff7fc1df228cb9a2b21e57c4027615f60dacd`
- Authoring: `ca42ba3bd12675df130809fb26819f1aaac3731805fdf3e832d260da4d6d3e33`

Each variant used `--pedantic`, `--emscripten` and the four feature flags from the split build.
The inline variant ran `wasm-opt --optimize-level=3 --flexible-inline-max-function-size=120
--inlining-optimizing` on a copy before translating at `-O`. The memory variant ran
`wasm-opt --llvm-memory-copy-fill-lowering` on a copy. The rotate variant replaced only the
client JavaScript helper for 64 bit left rotation, using two 32 bit words. It agreed with a
BigInt reference for 257,280 inputs, including all rotation counts modulo 64.

Adding `--optimize-for-js` produced byte identical JavaScript, so its timings are those of
the baseline. Removing `--emscripten` retained the memory copy and fill helpers and emitted
eager ES module exports with a static Wasm import object in place of the instantiation API.
Binaryen rejected standalone `--i64-to-i32-lowering` both with and without flattening.

Hermes 1.0.0 sampling attributed 210 of 6,369 leaf samples to Binaryen's 64 bit rotate
helper across conformance and the benchmark together. The 1,236 samples beneath
`canonicalEjson` were spread across translated functions and the host decoder.

The Hermes cells show the spread of run medians as translated microseconds per 1,000
documents, except canonical EJSON, which is microseconds per frame. Parentheses give the
spread of the paired ratios to TypeScript. The five samples in each run alternate implementations.
Some runs overlapped other benchmarks and total CPU load reached 100%, so these spreads
include contention.

### Hermes 0.12.0

| Variant                    | Runs | Owner equality               | Range and `$in`                | `$or`                          | `$elemMatch`                   | DLS and user                  | Canonical EJSON                    |
| -------------------------- | ---- | ---------------------------- | ------------------------------ | ------------------------------ | ------------------------------ | ----------------------------- | ---------------------------------- |
| `-O` baseline              | 4    | 2360 to 4880 (1.79 to 1.86×) | 21600 to 45460 (1.99 to 2.57×) | 9980 to 25500 (1.63 to 1.94×)  | 16600 to 36440 (2.73 to 2.97×) | 3600 to 7600 (2.29 to 2.57×)  | 1120.4 to 1727.4 (18.27 to 28.74×) |
| `-O3`                      | 4    | 3320 to 6380 (1.79 to 2.07×) | 28320 to 60220 (2.24 to 3.31×) | 14420 to 24580 (1.56 to 1.78×) | 25120 to 36840 (2.60 to 2.91×) | 5440 to 7980 (2.20 to 2.43×)  | 1183.6 to 1693.4 (15.89 to 20.84×) |
| No optimization            | 3    | 3080 to 5480 (2.52 to 2.66×) | 29360 to 45780 (3.40 to 3.91×) | 13900 to 34640 (2.15 to 2.67×) | 22860 to 45920 (3.78 to 4.50×) | 4720 to 11500 (3.32 to 3.63×) | 1026.2 to 2051.0 (26.29 to 28.66×) |
| Inline on a copy           | 3    | 2400 to 8160 (1.85 to 1.88×) | 20740 to 38080 (2.46 to 2.51×) | 9840 to 13840 (1.66 to 1.73×)  | 16920 to 24940 (3.00 to 3.06×) | 3520 to 5200 (2.44 to 2.52×)  | 799.8 to 1614.8 (15.71 to 19.80×)  |
| `wasm-opt -O3` on a copy   | 3    | 2400 to 4980 (1.76 to 1.89×) | 21620 to 29020 (2.00 to 2.63×) | 10320 to 14020 (1.62 to 1.83×) | 16800 to 24620 (2.91 to 2.96×) | 3660 to 5620 (2.30 to 2.44×)  | 821.8 to 1828.0 (20.22 to 21.01×)  |
| Lower memory copy and fill | 3    | 2400 to 4680 (1.77 to 1.88×) | 21600 to 34400 (2.41 to 2.62×) | 10220 to 14360 (1.78 to 1.83×) | 16820 to 25820 (2.97 to 3.29×) | 3560 to 4760 (2.35 to 2.48×)  | 890.6 to 1770.6 (22.11 to 23.48×)  |
| Two word rotate            | 3    | 4540 to 5080 (1.78 to 1.85×) | 38380 to 57200 (1.97 to 2.99×) | 19820 to 23720 (1.54 to 1.80×) | 33080 to 40640 (2.42 to 3.02×) | 6820 to 7540 (2.37 to 2.47×)  | 1344.6 to 1592.8 (15.03 to 19.37×) |

### Hermes 1.0.0

| Variant                    | Runs | Owner equality               | Range and `$in`                | `$or`                          | `$elemMatch`                   | DLS and user                 | Canonical EJSON                    |
| -------------------------- | ---- | ---------------------------- | ------------------------------ | ------------------------------ | ------------------------------ | ---------------------------- | ---------------------------------- |
| `-O` baseline              | 4    | 1840 to 3000 (1.64 to 1.96×) | 17280 to 23960 (2.37 to 2.97×) | 8120 to 10960 (1.66 to 1.80×)  | 13400 to 27700 (2.88 to 3.20×) | 2600 to 8700 (2.41 to 3.26×) | 700.6 to 1341.0 (17.02 to 24.20×)  |
| `-O3`                      | 4    | 2980 to 5380 (1.57 to 1.73×) | 28540 to 38840 (2.22 to 2.56×) | 14340 to 16360 (1.52 to 1.80×) | 25840 to 31420 (2.75 to 3.51×) | 4860 to 6500 (2.24 to 2.53×) | 1108.6 to 1259.2 (14.99 to 21.46×) |
| No optimization            | 3    | 2300 to 4440 (2.13 to 2.56×) | 23800 to 42080 (3.48 to 4.42×) | 10940 to 18760 (2.34 to 2.71×) | 19420 to 29820 (3.50 to 5.11×) | 3340 to 5340 (2.90 to 3.57×) | 815.0 to 1164.6 (26.25 to 30.41×)  |
| Inline on a copy           | 3    | 1660 to 3380 (1.57 to 1.89×) | 16420 to 42960 (2.68 to 3.01×) | 7180 to 19640 (1.86 to 1.99×)  | 13060 to 30160 (3.35 to 3.40×) | 2360 to 6380 (2.29 to 2.45×) | 619.4 to 1089.4 (20.40 to 22.61×)  |
| `wasm-opt -O3` on a copy   | 3    | 1560 to 3280 (1.62 to 1.77×) | 16700 to 37460 (2.56 to 3.09×) | 7260 to 17540 (1.78 to 1.97×)  | 12940 to 26040 (2.85 to 3.34×) | 2380 to 4720 (1.96 to 2.38×) | 628.8 to 1091.2 (20.04 to 23.29×)  |
| Lower memory copy and fill | 3    | 1560 to 4980 (1.55 to 1.81×) | 16660 to 32400 (2.61 to 3.10×) | 7340 to 15960 (1.90 to 1.95×)  | 13040 to 26460 (2.67 to 3.82×) | 2380 to 5120 (2.33 to 2.42×) | 672.2 to 1226.8 (22.47 to 25.85×)  |
| Two word rotate            | 4    | 2980 to 3900 (1.58 to 1.84×) | 25320 to 41620 (2.36 to 3.32×) | 16160 to 21640 (1.64 to 1.93×) | 25700 to 32520 (2.85 to 2.99×) | 4720 to 8360 (2.19 to 3.07×) | 1114.4 to 1277.4 (16.43 to 24.19×) |

### Chromium strict CSP

Each entry used 12 runs at 4× CPU slowdown with `script-src 'self' 'nonce-r2startup'`.
The Canopy dev server used the MongoDB replica set on port 37017. Timings are median / p95
in milliseconds. The rotate variant and its controls ran separately under higher CPU load.

| Variant                    | Client JavaScript chunk Brotli bytes | Evaluation     | First snapshot  | First ready     | Snapshot gate |
| -------------------------- | ------------------------------------ | -------------- | --------------- | --------------- | ------------- |
| TypeScript                 |                                      | 30.15 / 33.10  | 98.90 / 165.40  | 98.90 / 165.40  |               |
| `-O` baseline              | 110420                               | 6.50 / 14.40   | 96.45 / 124.60  | 201.15 / 245.00 | Pass          |
| `-O3`                      | 110348                               | 6.25 / 16.40   | 96.25 / 132.80  | 207.60 / 241.20 | Pass          |
| No optimization            | 140145                               | 6.70 / 9.50    | 96.40 / 115.10  | 210.00 / 233.20 | Pass          |
| Inline on a copy           | 116506                               | 6.70 / 30.10   | 97.20 / 129.20  | 207.80 / 250.20 | Pass          |
| `wasm-opt -O3` on a copy   | 110287                               | 7.25 / 33.20   | 112.60 / 180.80 | 266.15 / 411.70 | Fail          |
| Lower memory copy and fill | 110489                               | 8.05 / 45.10   | 111.20 / 157.70 | 235.15 / 342.20 | Fail          |
| TypeScript, rotate control |                                      | 56.45 / 104.20 | 181.80 / 289.30 | 181.80 / 289.30 |               |
| `-O`, rotate control       | 110420                               | 53.25 / 64.50  | 189.25 / 245.30 | 416.70 / 524.20 | Pass          |
| Two word rotate            | 110257                               | 47.35 / 134.70 | 160.15 / 444.90 | 376.60 / 707.90 | Pass          |

All timed variants replayed all 11 vector sets on both desktop Hermes versions. The existing
translation also passed Bun conformance in JavaScript and Wasm modes. Canopy.js passed
`check:wasm`, `check:core-layout` and 359 JavaScript core tests each on Bun and Node 26.

Canonical EJSON exceeded the 3× gate in every variant. The matching changes varied by
scenario and runtime, and the Wasm input was already above the requested cap. The split
build kept its existing translation pipeline and no artifacts were synced.
