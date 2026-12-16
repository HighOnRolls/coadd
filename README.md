# Coadd

**Run AI models bigger than one PC's RAM by splitting them across the ordinary PCs you and your friends already have.**

Coadd is a free, open-source (MPL-2.0) Windows app. One person creates a private network, invites a few PCs with a code, and Coadd splits the model's layers between them and coordinates them as one machine — over the LAN or over the internet. The engine is [llama.cpp](https://github.com/ggml-org/llama.cpp) (ggml); networking is [rust-libp2p](https://github.com/libp2p/rust-libp2p).

- 🪟 **Microsoft Store:** https://apps.microsoft.com/detail/9NB1GWBR9MHW
- 🔒 **Privacy policy:** https://highonrolls.github.io/coadd/
- 🇪🇸 Coadd está hecho en español; la interfaz es en español por ahora.

## What we measured (CPU only, consumer hardware)

| Setup | Model | Speed |
|---|---|---|
| 2 PCs on a home network | Qwen3-30B-A3B Q6 | 7.13 tok/s (1.34x the best single PC) |
| 3 machines (2 PCs + a rented server) | gpt-oss-120b | 2.74 tok/s (1.40x the best single machine) |
| 2 PCs over the internet, one on a phone hotspot, through a relay | Qwen3-30B-A3B Q4 | works (stable) |
| Split vs. single process, greedy | Qwen3-0.6B | 0 token differences |

Numbers are from our own runs on old/cheap hardware; your results will differ. Splitting is **slower** than one PC that can hold the whole model — the point is running models that **don't fit** in any single PC you have.

Full technical report, including what did not work: [docs/informe-tecnico.md](docs/informe-tecnico.md) ([web](https://highonrolls.github.io/coadd/informe.html)).

## How it works

- The model (GGUF) is cut into **blocks of layers**; each PC holds the block that fits its RAM limit. A manifest with hashes lets every member verify what it downloads.
- Activations travel between PCs over libp2p. Networks are **private**: invitation code + pre-shared key; members prove they hold the key (HMAC challenge) before anything is exchanged.
- When peers can't connect directly, traffic goes through a shared **relay** (we run one in Germany). The relay sees IP addresses and traffic sizes, not content.
- If the whole model fits on the host, the network still works: members stay connected "on standby" and can chat.
- A tiny local assistant model (Qwen3-0.6B) answers basic questions and summarizes chats in the background. Conversations stay on your PC.
- The protocol is documented in [`docs/PROTOCOLO.md`](docs/PROTOCOLO.md) so other implementations can join the same networks.

## Limitations (today)

- Windows only (Linux and Android planned). UI in Spanish.
- Invitation-only networks. Public networks / "join automatically" are planned for 0.2, with sampling-based verification of untrusted nodes.
- CPU inference; speed is bounded by the slowest PC and the network.
- No hot re-planning: if more RAM joins later, the host restarts the network.

## Build from source

Rust (stable, edition 2024) + the vendored llama.cpp. See [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md). `cargo test --workspace` runs the test suite; tests that need a real model are `#[ignore]` and read `DEI_MODELO_PRUEBA`.

## Contributing

Issues and PRs welcome. Every commit needs a DCO sign-off (`git commit -s`). Code and docs are written in Spanish.

## Credits

Built by Mateo, with heavy help from AI coding agents (Claude). Third-party code and ideas are listed in [`THIRD_PARTY.md`](THIRD_PARTY.md).
