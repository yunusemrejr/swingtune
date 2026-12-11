## Changes in 0.2.0

Tune compression for selected tags and reject misspelled selections.

Limit the run to the tags under review. An unknown name stops the run. Omit `--tag` to compare the entire recording. The retained point count is a proxy for storage, and actual disk use depends on the historian.

Reports now include section links and a responsive layout. The installers recognise Apple Silicon under Rosetta and Windows on ARM under emulation.

## Download

| System | File |
| --- | --- |
| Windows (Intel/AMD) | `swingtune-windows-x64.exe` |
| Windows (ARM) | `swingtune-windows-arm64.exe` |
| macOS (Apple Silicon) | `swingtune-macos-arm64.tar.gz` |
| macOS (Intel) | `swingtune-macos-x64.tar.gz` |
| Linux (Intel/AMD, any distribution) | `swingtune-linux-x64.tar.gz` |
| Linux (ARM 64-bit, any distribution) | `swingtune-linux-arm64.tar.gz` |
| Linux (ARM 32-bit, e.g. older Raspberry Pi and gateways) | `swingtune-linux-armv7.tar.gz` |

`SHA256SUMS` lists the checksum of every file. Each file also carries a build
provenance attestation: `gh attestation verify <file> --repo yunusemrejr/swingtune`.

Install and first steps: see the [README](https://github.com/yunusemrejr/swingtune#readme).
