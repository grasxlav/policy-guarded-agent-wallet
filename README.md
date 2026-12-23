# Policy-Guarded Agent Wallet (Stellar testnet)

An AI agent may pay automatically — but every payment first passes a Soroban
policy contract: per-transaction spending cap, recipient allowlist, rejection
of the zero/invalid recipient address, and an owner pause/kill switch.
Approvals emit a `decision` event verifiable from the transaction hash;
rejections fail the invocation with a typed error, so the failed transaction
is itself the on-chain proof.

Built for **Stellar Hacks: Full Orbit** (DoraHacks), 14–23 Dec 2026.
Live on Stellar testnet; see the contract IDs and transaction evidence
below, and `DEMO.md` for the read-only approve/reject demo.

## Status

- [x] Soroban policy contract: cap per tx, daily cap, allowlist,
  zero-address rejection, pause
- [x] Unit tests for approve / over-cap / over-daily-cap / not-allowlisted /
  zero / paused (8/8)
- [x] Deployed to Stellar testnet — v1, per-tx cap only (15 Dec 2026):
  - Contract ID: `CDLEJJY4NLQMXC47VREJFPRP3FV5FTKIFIOOZSODNZGMJ52KYGRGI6P5`
  - WASM hash: `d65ec7d0c7dfcba2155282cbff76812c8a12686063faadd1d5a9ecd8fee826fa`
  - Initialize tx: `eab478f9c763446d00d2acb3e8b406dcf330f51cc721214b104d10ef005635d7`
  - Approve evidence (5 XLM, allowlisted, within 10 XLM cap):
    `74299942315396f52e9adeb79a7474699093884d0039c81cee46c85223298c81`
- [x] Deployed to Stellar testnet — v2, with daily cap (23 Dec 2026):
  - Contract ID: `CBOYNKVPCLWUZLHHKOTLROOSG57JH63JM2FZB4HSMSMYYH3WNFQ6BFVJ`
  - WASM hash: `35107a5f693d7a1113ab8350cd24637f661294baec6754d9cdcb72a33325ca99`
  - Initialize tx (cap 10 XLM/tx):
    `c4b2e824e98af25c02fddd1636a4ff90b78d4352a640c227c5817696fd005e7e`
  - Set daily cap tx (15 XLM/UTC day):
    `6e6ab4d3c1aeaa7f29fb26bf0dc146237575aceb36702f5e810c6b8c21a3aad7`
  - Approve evidence (5 XLM + 5 XLM, allowlisted, within caps):
    `b80c558f69359365e653a233af67385026bcf86f1df15b8ff897ee078113d7fc`,
    `84b726a72f51324fb320fc3b0a90f3202c32f0a1ff6d172835117814dd84ad01`
  - The next 6 XLM authorization (10 + 6 > 15 XLM daily cap) is rejected
    with `OverDailyCap` even though it is under the per-tx cap; over-cap,
    zero-recipient and not-allowlisted authorizations are likewise rejected
    (verified by RPC simulation against the live contract)
- [x] Agent client (`agent_client.py`): asks `check_payment` via read-only
  RPC simulation before paying and appends each decision to a JSONL log;
  offline checks pass, live simulation still to be re-run from a normal
  session
- [x] Demo script with tx-hash evidence (`DEMO.md`: approve / over-cap /
  not-allowlisted checks against the live contract, decision log)
- [x] Pushed to GitHub (23 Dec 2026):
  https://github.com/grasxlav/policy-guarded-agent-wallet

## Build & test

```sh
cargo test
stellar contract build
```

Requires Rust (stable, `wasm32v1-none` target) and the Stellar CLI.
Testnet only; no mainnet funds involved.
