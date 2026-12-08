# ricohlm

**A tiny open-weight transformer for the NES, implemented on-cart in 6502 assembly.** The NES generates text from the `stories260K` checkpoint, converted to int8. The model weights live on the cartridge; there is no cloud service or modern coprocessor.

**Current status:** preset-driven text generation and the Model Inspector run in the emulator baseline. Both mapper builds pass the project's headless parity tests. Independent MesenCE has a short SXROM token check; MMC5 is not yet independently qualified. Physical console testing is pending and does not block emulator development. [Verification receipts](docs/verification.md) · [Roadmap](ROADMAP.md)

## Try the current emulator build

1. Use a pinned cc65 toolchain with `ca65`, `ld65`, and `sim65` on your PATH. See the [CI toolchain pin](.github/workflows/ci.yml).
2. The working **legacy host build** still uses Python with NumPy. From the repo root run:

   ```sh
   python tools/build.py all
   ```

   The legacy tool fetches the pinned model and tokenizer if absent and checks their SHA-256 hashes. For the full command list and exact checks, see [verification](docs/verification.md).
3. Open `build/ricohlm_sxrom.nes` in MesenCE (NTSC) as the first target. It boots into a preset. Select toggles the Model Inspector. The two ROM files are generated locally, not bundled. The planned Rust-only utility is [#15](https://github.com/pueo-labs/ricohlm/issues/15), not a shipped command.

The foreground project is **Midnight Signal**, a short controller-first adventure with an original radio host. The reusable 6502 runtime and game harness are built out after the first scene proves the integration. See [roadmap](ROADMAP.md). Real emulator screenshots and evaluation links are tracked in [#17](https://github.com/pueo-labs/ricohlm/issues/17); no mockups are presented as gameplay.

## What runs where

- **Cartridge:** original ca65 assembly and model data. The period SXROM (MMC1) profile uses banked PRG-ROM and RAM. EWROM (MMC5) uses the mapper's original multiplier and has separate compatibility evidence. No C, Rust, Python, libraries, networking or external compute on the cartridge. [Architecture and maps](docs/architecture.md) · [Quantization and timing](docs/math.md)
- **Host:** The target is Rust-only maintained build, conversion, inspection and host verification. The Python/NumPy command above describes the current checkout only. Once the Rust path passes parity, remove the legacy scripts and CI wiring; no Python fallback. ca65/ld65 still assemble and link the cartridge. The simulator, emulator, and reference runs are independent checks. [Research](docs/research.md) · [Prior art](docs/prior-art.md) · [Principles](PRINCIPLES.md)

## Independent homebrew and distribution

Ricohlm is an independent homebrew project, not affiliated with, sponsored by, endorsed by, or licensed by Nintendo. NES and Famicom name compatibility targets only. Ricohlm uses its own identity and does not use commercial game ROMs, Nintendo firmware, logos, or official-looking packaging.

You can build the ROM locally for an emulator or a documented compatible personal test cartridge. That is separate from redistributing a ROM or physical cart. The repository ships source and build instructions, not generated ROMs or weights. See the [homebrew release policy and artifact checklist](docs/homebrew-release-policy.md) for the gate before any public binary or cartridge run.

## License

Ricohlm project code is licensed under Apache 2.0. See [LICENSE](LICENSE). Model and tokenizer files are separate upstream inputs; the [stories260K listing](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) is labeled MIT. Upstream assets are not relicensed or redistributed by this repository.
