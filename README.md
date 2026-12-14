# nonce-gap-tracker

A small Rust command line tool for checking account nonces in a JSONL transaction log. It is aimed at debugging stuck transactions and spotting gaps before they turn into support tickets.

## What it does
- Reads one JSON object per line.
- Uses the `address` string and `nonce` number fields.
- Compares the requested address case-insensitively.
- Sorts nonces and reports gaps from zero to the highest seen value.
- Lists duplicate nonces once so noisy logs stay readable.
- Skips blank lines and exits with code 2 on bad arguments.

## Example log
```jsonl
{"address":"0xabc","nonce":0}
{"address":"0xabc","nonce":1}
{"address":"0xabc","nonce":3}
{"address":"0xdef","nonce":9}
```

## Run
```sh
git clone https://github.com/byf96l/nonce-gap-tracker
cd nonce-gap-tracker
cargo run -- txs.jsonl --address 0xabc
```

Output for the sample above:
```text
address: 0xabc
observed nonces: 3
duplicates: none
gap: 2
```

## Edge cases
- A first nonce above zero is reported as a leading gap.
- Duplicate entries do not create extra gap ranges.
- Missing `address` or `nonce` fields stop the run with the line number.
- Only non-negative integer nonces are accepted.
- An address with no matching records prints a short notice.

## Tests
```sh
cargo test
```

## Limits
The parser is deliberately small. It expects flat JSON objects and does not handle escaped quotes or nested fields.
