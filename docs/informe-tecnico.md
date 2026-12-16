# Coadd: running mixture-of-experts models larger than any single PC's RAM, on CPU only — a technical report

*Status: engineering report, not a paper. Everything below is measured on a very small testbed (two home PCs and one rented server), and says so. Every number cites the repository report or ADR it comes from (`docs/reportes/<id>.md`, `docs/decisiones/<n>-*.md`); reports are written in Spanish. Date of this edition: 2026-12-16.*

*Code: <https://github.com/HighOnRolls/coadd> · License: MPL-2.0 · Contact: coadd.fastersing@gmail.com*

## 1. What it is and the research question

**Coadd** is a Windows app (editor: Fastersing) built on **DEI** (Distributed Expert Inference), a runtime that splits one model across ordinary machines and makes them behave as one, on a LAN or over the internet. DEI is the internal name of the engine and of the protocol; Coadd is the product.

The question (ADR-0021, "Rumbo y foco"): **can a group of ordinary PCs, CPU only, run a mixture-of-experts (MoE) model that is bigger than the RAM of any one of them — or bigger than all of their RAM added up — fast enough to be useful, and is splitting it actually better than the best single machine?**

Principles that constrain the design: open (any machine that can hold a block of layers contributes), honest (published numbers are measured, with ranges), self-organising (the user does not configure the split), and based on hardware people already own.

What we are *not* claiming: GPU performance, a general-purpose cluster scheduler, or a trustless public network. A competing project (mesh-llm, Apache-2.0) is GPU-oriented; in our testbed it did not split Qwen3-30B in any of 4 combinations, because its planner requires the weights to fit in 0.75× of RAM and reported 0 GB of capacity for CPU-only nodes (`T1.29`, `E3d`; ADR-0021). That is a statement about that version on this hardware, not about the project.

## 2. Design

**Unit of distribution: blocks of contiguous layers** (ADR-0015). A rejected alternative was splitting experts across nodes: it needs at least one round trip per MoE layer per token — with Qwen3-30B-A3B (48 layers) and the 5 ms Wi-Fi RTT measured in the first session, at least 240 ms per token for the network alone, against one round trip per token in a 2-node pipeline. Activations are small (`hidden_size × 4 B` = 8 KiB per token for Qwen3-30B-A3B); weights are what is expensive to move.

**Pipeline.** One activation vector per token and per hop. The first node holds the embedding; the last holds the final norm, the output head and the sampler, and returns only the token id (4 B), never the logits (600 KB for Qwen3-30B-A3B). A single request is not accelerated by parallelism (each node waits for the previous one); the gain comes from the model fitting in the *sum* of RAM instead of being paged from disk, and from several requests filling the pipeline (ADR-0015).

**Blocks are cut from the GGUF without requantizing.** Each node loads a block (a contiguous layer range, with or without the output head) cut from the original GGUF; a manifest carries a sha256 per chunk, and the node downloads and verifies its own block (`T1.11`, `T3.2`, `T3.10`). Bit-exactness of splitting was checked by running a model in two blocks versus whole (`T1.1b`; also the `#[ignore]` tests listed in section 7). Engine: llama.cpp through a patched Rust binding (ADR-0012, ADR-0013, ADR-0016); one extra patch turns off weight repacking (`--sin-repack`, ADR-0019), which is mandatory for any model larger than RAM, because repack copies weights into anonymous memory and defeats mmap (`T1.30`: `failed to allocate CPU_REPACK buffer of size 60914073600`).

**Network.** rust-libp2p: circuit relay v2 for NAT traversal, DCUtR for hole punching, identify and AutoNAT v2 (`T1.10`), a pre-shared network key (pnet) for membership, and LAN-direct connections preferred over relay (`T3.18`). Streams already running over a relay survive the appearance of a direct path (`T3.21`: a patched copy of `libp2p-stream` prefers non-relay connections for *new* streams, and the relay connection is closed only after the old streams finish plus 1 s grace).

**Membership** (ADR-0024). Because pnet does not apply to relayed circuits (section 5), a connection that did not go through pnet must complete a mutual HMAC-SHA256 challenge, protocol `/dei/miembro/1`, over both nonces and both PeerIds, with a 5 s deadline, before any DEI protocol (`/dei/pipeline/0`, `/dei/pedido-usuario/1`) is accepted. Open relays (no pnet) are exempt because they only forward.

**Shared relay.** Because almost nobody opens router ports, the default is a shared relay on a rented VPS that runs `dei relay` without a network key (ADR-0024). It sees IP addresses and the sizes and timing of encrypted traffic, not the content. It is a single point of failure for availability, and a stranger can still open a circuit to a node and occupy it for ~5 s before being cut (`R1`, "Dudas").

**Split policy.** An automatic planner assigns layer ranges proportional to usable RAM, with a per-owner RAM cap (`T3.3`, `T3.5`). A rough speed estimator (`dei estimar`) is accurate in steady state but does not rank distant splits correctly, and was not extended further (ADR-0022, item 6; `T1.19`).

## 3. Measured results

**Testbed.** *PC A*: Intel Core i5-6500 (4 cores), 17.04 GB RAM, HDD (`T1.12a`). *PC B*: AMD Ryzen 5 5625U (6 cores / 12 threads), 15.7 GB RAM, NVMe. *Server*: a rented 8-vCPU data-center VM with a public IP (not a home machine; RTT to each PC ≈ 64 ms, `T2.10`). PC A↔PC B over home Wi-Fi unless noted. Greedy decoding, real text prompt, warm-up tokens discarded, round-robin ordering inside one session (ADR-0020). llama.cpp: vendored through `llama-cpp-sys-2` 0.1.161 at b11886 until 2026-12-07, b13043 afterwards (`Q4.4`); ADR-0022 item 5 calls the pinned commit `d812350`. "Single" means the best of DEI-alone or llama.cpp-alone *in the same session* ("M1" in the reports).

| # | Case | Result (tok/s) | Hardware | Source (report date) |
|---|---|---|---|---|
| 1 | **Gate 1** — Qwen3-30B-A3B Q6_K (23 GB, 1.5× RAM of one PC), 2 PCs, Wi-Fi | split **6.492** vs best single (DEI on PC B alone) **4.9** → **1.336×** (range 1.214–1.396×; 5 rounds) | PC A layers 0–17 + PC B 18–47 | `T1.39` (2026-12-01) |
| 1b | same, earlier session, 3 rounds | 7.130 vs 5.333 → **1.337×** (1.29–1.38×); ADR-0020 publishes **1.34×** | same | `T1.35`, ADR-0020 |
| 2 | gpt-oss-120b MXFP4 (63 GB, 2× the *summed* RAM), 2 PCs | 1.653 vs 1.179 (llama-server alone) → **1.40×** (1.32–1.50×; 3 rounds) | PC A + PC B | `T1.36` (2026-12-01) |
| 2b | same model, 5 rounds, split 0–5 / 6–35 | 1.802 vs 1.203 → **1.498×** (1.451–1.617×); split 0–6 / 7–35: 1.929 vs 1.174 → 1.643× (3 rounds) | same | `T1.39` |
| 3 | gpt-oss-120b, **3 nodes** (PC A + PC B + server, relay) | **2.74** (2.66–2.81) = 2.16× PC B alone (1.27), **1.40×** the best single machine (the server, 1.97); 2 nodes (PC B + server): 2.46. RAM summed 47.9 GB vs model 63.4 GB. Reproduced: 2.73 (`T2.11`), 2.78 (`T2.13`) | 3 machines | `T2.10` (2026-12-03) |
| 4 | **Gate 2** — Qwen3-30B-A3B Q6_K, 3 nodes through a relay | 20/20 requests OK, identical text, median **4.73** tok/s (min 3.58 first cold request); longest silence 1.119 s. One-hour run: 64 responses, 0 errors, 4.72 mean (p5 4.66 / p95 4.80), drift +2.0 % | PC A 0–17 + PC B 18–35 + server 36–47 | `T2.9` (2026-12-03), `T2.11` |
| 5 | Node failure during a response (Qwen3-30B Q6, 3 nodes) | killed process ×3: mean pause **9.3 s** (13.9 / 1.1 / 12.9); frozen node 60 s ×3: pause **22.3 s** (22.3 / 22.0 / 22.2); the response finishes without intervention. Recovery = switch to a pre-measured fallback split and re-process the conversation from text; coordinator failure is not covered | same | `T2.9`, ADR-0023 |
| 6 | Internet through a **phone hotspot** (CGNAT) via relay, Qwen3-30B-A3B Q6_K, PC B layers 0–29 + PC A 30–47 | **4.04** median (3 runs: 4.04 / 4.02 / 4.16) vs 5.60 on cable (5.63 / 5.56 / 5.60); the extra cost is ≈ 66.7 ms per token (not TCP latency, ≈ 51 ms) | PC A, PC B | `T1.10` run summarised in `T1.17-crudos/resumen.md`, `T1.19` (2026-11-30) |
| 7 | OLMoE-1B-7B Q4_K_M (fits in RAM), **one PC**, 4 threads | DEI 25.30 vs llama-bench 25.06 (−0.9 % gap, within noise); 25.160 → 25.207 across the llama.cpp upgrade (+0.19 %) | PC A (`T1.5`); machine of the `Q4.4` run not recorded | `T1.5` (2026-11-28), `Q4.4` |
| 8 | Qwen4-35B-A3B (new architecture `qwen4exp`) | **loads and runs after the llama.cpp upgrade to b13043**; 16 greedy tokens byte-identical to the reference of the factibility step; **0.2 tok/s** with `--sin-repack` on a single short run (not a benchmark; machine not recorded in the report). Not splittable yet (cutter does not read multi-shard GGUF or hyper-connections) | one lab PC | `Q4.0`, `Q4.4` (2026-12-08) |
| 9 | "Receptionist" (Qwen3-0.6B Q8_0, a local assistant that explains the app and summarises long chats) | RAM 10 → 710 MB working set with the model loaded; ≈ 2 cores busy during the first chat, 0 idle; a 3-turn summary in 7.2 s. **Debug build only; no tok/s measured** | one development PC | `K4` (2026-12-08) |

**Parity and regression.**
- *Split vs single process* (`R3`, 2026-12-14): with Qwen3-0.6B Q8_0, greedy, 64 tokens, ids compared one by one, **0 differences** between a single process and a 0–13 / 14–27 split behind a relay. A strange answer ("Madrid" for a capital-of-France prompt) was first suspected to be the split and turned out to be the 0.6B model itself — we now measure, not assume.
- *llama.cpp b11886 → b13043* (`Q4.4`, `M1`): speed within ±3 %; OLMoE greedy output is identical for the first 33 tokens, then differs at token 34 (`uncertain` → `insecure`) — the two outputs are each deterministic. We attribute it to numerical changes in ggml kernels (hypothesis, not verified with logits). The `#[ignore]` OLMoE golden failed with b13043 and was regenerated (`M1`); block-split parity (OLMoE with and without head, Qwen3-0.6B) passed 3/3.

**Validation hygiene.** Predictions are compared with a trivial *null model* in the same table. For instance: the gate-1 prediction of 1.33× had 0.4 % error against the measured 1.336× versus 25.1 % for the null "split = single" (`T1.39`); but the flash-attention prediction (1.00×) coincides with the null, so it does not count as a validation, and the prediction for the 0–6 split (≤ 1×) failed: 13.4 % error versus 8.9 % for the null (`T1.39`).

**Where splitting does not win.** With Qwen3-30B Q6_K, **no split configuration beat the rented server running alone** (11.33 tok/s; the split on three nodes reached 4.74 = 0.42× of the best single, the PC B + server split 6.27 = 0.55×) (`T2.10`). That server is a different class of machine (a data-center VM, `T2.10`); the claim of this project is narrower: splitting wins *against the best machine you already have*, when the model does not fit in it.

**A retracted number.** An earlier statement of 1.54× for gate 1 compared a split run against a llama-bench figure measured another day. `llama-bench` feeds random tokens to generation, which changes which experts are read from disk when a model does not fit in RAM; with gpt-oss-120b it inflates the single-machine result by +42 % (1.876 vs 1.325 with real text, `T1.33`, `T1.34`). The corrected, published number is 1.34× (ADR-0020). Between nights, speed also varies by ±7–12 % in both arms (`T1.34`, `T1.36`), the same order as the effect being measured, so ratios are only taken within one session.

## 4. What did not work

We list these with numbers because the negative results are as useful as the positive ones. All are archived or parked as separate projects (ADR-0022).

| Idea | What we measured | Why it was shelved | Source |
|---|---|---|---|
| **Prefetch of experts** over the working set (idle-time `ReadFile`, window of the last 16 tokens, `--prefetch-expertos M`) | gpt-oss-120b split, M = 0 / 8 / 16 / 32: 1.885 / 1.880 / 1.849 / 1.856 tok/s (−0.3 % / −1.9 % / −1.6 %); page faults ≈ 10.4 M in all arms (±0.8 %); `ReadFile` bytes went from 53 GB to 101–106 GB with no effect on faults. Overhead of the machinery on OLMoE: −1.05 % | No M leaves the noise (7 %); the extra reads compete with the faults they were supposed to avoid | `T1.32`, `T1.35`, ADR-0022 |
| **Batched read of the chosen experts** (`--lote-expertos`, `PrefetchVirtualMemory` from the top-k callback) | median of 3 "with" 2.203 vs 3 "without" 1.955 → **+12.7 %**, threshold was +15 %, and the difference is of the order of the noise between rounds of the same arm; 0 faults | Gate not passed | `E3c` |
| **Expert cache** (simulation on routing traces of gpt-oss-120b, 36 layers, top-4) | no policy beats LRU by more than **+1.7 %** tok/s (+3.3 % at the best point of a capacity sweep). Reads on PC B's NVMe are 49.0 KiB each (≤ 128 KiB), 2 400–5 600 reads/s, 67–124 MB of disk per token | The disk is not limited by the cache policy | `E3d`, `E3a` |
| **Parallel reads** on PC B's NVMe (mmap 8 threads, `PrefetchVirtualMemory`, `ReadFile` 4 MB) | 0.899 GB/s (1 thread, null) → 1.218 / 1.271 / 1.575 GB/s (1.36× / 1.41× / 1.75×); none reaches the 2× bar; each is far above what generation reads today (0.12–0.28 GB/s), so reading bandwidth is not the bottleneck | Gate not passed | `E3e` |
| **Base + delta compression of experts** (shared base, low-rank delta; 6 layers of OLMoE) | the delta is not low-rank: rank 64 captures 26 / 21 / 22 % of the energy (gate/up/down) against 27 / 21 / 22.5 % for the null; 90 % needs rank ≈ 620–640 of 1024; "base + deltas" takes 0.94× of the original; output relative error 0.98 at r = 64 | Almost no saving | `E1` |
| **Expert working set / locality** (OLMoE traces) | at 128 prompt tokens the working set is 87.5 % of all experts (shuffled baseline 99.6 %); 90 % coverage needs 52.5 % of experts | A private working set exists but is not small | `E2` |
| **Flash attention forced `off`** (and `on`, `auto`) | split Q6: `--flash-attn off` 6.332 vs default 6.492 tok/s → **0.975×** (0.952–1.036×), slower in 4 of 5 rounds; llama.cpp alone with FA off: 4.39 vs 5.17 | No clear win; engine keeps `auto` | `T1.39`, `T1.34`, `T1.38b` |
| **Shorter chains per conversation** | archived (no numbers in this report) | decision of ADR-0022; see that ADR | ADR-0022 |
| **Estimator extension** (`dei estimar`) | predicted 7.86 vs measured 5.59 tok/s on cable (+40.6 %) and 5.16 vs 4.07 over the internet (+26.6 %) while the null "PC B alone" (3.82) beat it on both: the error is in the compute of the block, not latency | No more constants added | `T1.19`, ADR-0022 |

One adjacent result *did* work: pre-loading the block into RAM instead of mmap removed the stalls — tokens slower than 80 ms among the first 32 fell from 18–23 to 0–2 and p95 from 219.4 ms to 47.5 ms (`T1.3c`). It applies when the block fits in RAM; for blocks that do not, mmap with `--sin-repack` is used.

## 5. Design errors found while launching

Each came from testing the real user path against real infrastructure, and each cost hours.

1. **pnet does not cover circuits.** `/p2p-circuit` connections never passed through the pre-shared network key (Noise and Yamux are mounted over the circuit), so the "network key" only protected *reaching the relay*, not what travelled through it; and a single shared relay without a key could not be reached by a node that applied pnet to every TCP socket. We discovered this on installing the shared relay, not when deciding to buy it. Fix: open relays + the `/dei/miembro/1` challenge (ADR-0024; test: a member passes, a wrong-key and a no-key intruder are cut and never reach `pipeline`) (`R1`).
2. **Relay v2 defaults.** libp2p's relay cuts a circuit by default at 128 KiB and 2 min and allows few circuits per peer (16/4 defaults, replaced in `T1.28`); `dei relay` raised and printed the effective limits: 4 GiB / 2 h (`T1.10`, `T1.28`), 32 GiB / 24 h (`T3.19`), 1 TiB / 24 h, 128 reservations, 64 circuits and 16 per peer (`T2.14`). Separately, closing the relay connection as soon as the direct one appeared killed live streams (`connection is closed` / `WriteZero`); reproduced by a test before the fix, fixed in `T3.21`.
3. **"The model fits whole" is a case.** Our test with the real path (`red crear` + `unirme` against the real shared relay) fell at 0.5 s: the host process *exited* because the whole model fit on the coordinator (`automatico::decidir` returned an error), which closed its relay connections. Nobody had tested a one-PC host with a small model — which is the *most common* situation on a 16 GB PC. Fixes: serve alone with members as standby (`R3`), and serve immediately without waiting for members if the model fits (`R4`); a "relay down at start" test retries every 2 s and logs after 60 s (`R3`). The root cause was found by reading the process exit, not the network (`R2`).
4. **A wrong first diagnosis is also a finding.** `R2` set out to find a network cause; the real cause was the application exiting. We now keep the real-path test (`scripts/prueba-hetzner.ps1`, or equivalent) as the closing step of every network change.

## 6. Limits and open questions

- **No hot re-planning.** If RAM becomes available later, or the host asks for more context, the split is not recomputed; the host must restart (`R3`, `R4`). Whether this is needed is an open design decision.
- **Untrusted nodes.** Today a node is trusted by holding the network key; a node can return wrong activations and nothing detects it. For public networks, the idea is *verification by sampling* (re-run a random fraction of the blocks on another node and compare tokens) — **not implemented, not measured**. Privacy is equally unsolved: a node sees the activations of its blocks.
- **Beyond 2–3 nodes.** We measured 2 and 3 nodes on real models and, on a cable with Qwen3-30B-A3B Q4, 4 nodes against 2 (9.01 vs 9.55 tok/s: −5.6 %, ≈ 3.0 ms per extra node per token; `T1.8`). Pipelines multiply the per-token round trips (≈ 66.7 ms extra per token over the hotspot in our measurement, `T1.19`); ADR-0022 puts the latency crossover near 89 ms RTT (an estimate, to be revised).
- **The coordinator is not replicated.** If it dies, the request dies (ADR-0023).
- **Relay.** A shared relay is a single point of failure and of trust for availability; limiting circuits per peer is pending (`R1`).
- **A single group.** All data are from three machines of one group on one home network plus a server; variation between sessions of ±7–12 % (section 3) means small effects (< 10 %) cannot be resolved with this setup.
- **Gate 3 (product) results** are not summarised here: the criteria are in ADR-0023 (join in ≤ 15 min of work from a clean machine, 20 answers by relay 3 of 3, RAM cap respected); we did not re-verify their results for this report.
- **Competing approaches.** If llama.cpp or another engine adds expert paging on CPU, the advantage narrows; the strategy is to push toward models ≥ 2× the RAM and measure before claiming (ADR-0021).

## 7. How to reproduce

Source: <https://github.com/HighOnRolls/coadd>. Requires the Rust toolchain pinned in `rust-toolchain.toml`. Models are never downloaded by the tests; they read the path from an environment variable.

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Main commands of the `dei` binary (all documented by `--help`):

- `dei bloque manifiesto --por-tensor`, `dei bloque bajar --url --desde --hasta` — cut a GGUF into blocks, write the sha256 manifest, download and verify a block.
- `dei planificar --modelo X.gguf --equipo a.json --equipo b.json [--tope-ram-gb n]` — assign layer ranges; `dei estimar` — speed estimate (see its limits in section 4).
- `dei nodo`, `dei red generar`, `dei red servir` — run a node, generate through a split, and serve an OpenAI-style API; `--sin-repack` is required for models larger than RAM; `--flash-attn <auto|on|off>`; `--tope-ram-gb`.
- `dei relay` — a relay with explicit limits (prints the effective ones).
- `dei red crear` / `dei unirme <code>` — create a network and join with an invitation; by default they use the shared open relay.

Ignored tests that exercise the claims above (set `DEI_MODELO_PLANTILLA` or `DEI_MODELO_PRUEBA` to a local model, e.g. Qwen3-0.6B-Q8_0, or OLMoE for the golden; run with `-- --ignored --nocapture`):

```text
cargo test -p dei-cli --test paridad_reparto   -- --ignored --nocapture   # split == single process (R3)
cargo test -p dei-cli --test relay_abierto     -- --ignored --nocapture   # open relay + membership challenge (R1)
cargo test -p dei-cli --test relay_reserva     -- --ignored --nocapture --test-threads=1   # whole model on the host (R3, R4)
cargo test -p dei-cli --test relay_real        -- --ignored --nocapture   # relay drop and reconnect (R2)
cargo test -p dei-cli --test usuario_local     -- --ignored --nocapture   # user + node on one network (K3a, K4)
cargo test -p dei-ggml --lib -- --ignored olmoe_en_dos_bloques olmoe_sin_cabeza qwen_en_dos_bloques --test-threads=1
cargo test -p dei-ggml olmoe_entero_da_los_tokens_del_golden -- --ignored  # OLMoE golden (Q4.4, M1)
```

Raw data (CSV/JSON as given by each tool) live in `docs/reportes/<id>-crudos/`, with the summary tables generated by code, not typed by hand. Each measurement states its own session, round count and ordering. Please read the "Dudas" line of a report before reusing a number: several of the figures above depend on one session.

The wire protocol is open and documented in `docs/PROTOCOLO.md`; engine and module layout in `docs/ARQUITECTURA.md`. Issues, corrections and replications are welcome: coadd.fastersing@gmail.com.
