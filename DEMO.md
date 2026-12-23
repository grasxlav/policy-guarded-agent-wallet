# Demo: the agent asks the policy before paying

Read-only demo against the live Stellar testnet contract. No secret key,
no transaction is signed or submitted — each check is a Soroban RPC
simulation of `check_payment`, and every decision is appended to
`decision-log.jsonl`.

- Contract: `CDLEJJY4NLQMXC47VREJFPRP3FV5FTKIFIOOZSODNZGMJ52KYGRGI6P5`
- Policy on the live (v1) contract: 10 XLM cap per transaction, recipient
  allowlist, zero/invalid recipient rejected, owner pause/kill switch.
- Allowlisted demo recipient:
  `GBGTE3WHNSDZ6VJZLDJLW5LWLSL7KSUZRQNJD55OT7G3KW4B7OYTZZGI`

## Setup

```sh
pip install stellar-sdk
```

## 1. Approved: allowlisted recipient, within cap

```sh
python agent_client.py check GBGTE3WHNSDZ6VJZLDJLW5LWLSL7KSUZRQNJD55OT7G3KW4B7OYTZZGI 5
# APPROVED by policy: 5.0 XLM -> GBGT...ZZGI   (exit code 0)
```

On-chain evidence of the same approval path (5 XLM authorized):
`74299942315396f52e9adeb79a7474699093884d0039c81cee46c85223298c81`

## 2. Rejected: over the per-transaction cap

```sh
python agent_client.py check GBGTE3WHNSDZ6VJZLDJLW5LWLSL7KSUZRQNJD55OT7G3KW4B7OYTZZGI 50
# REJECTED by policy: 50.0 XLM -> GBGT...ZZGI  (exit code 2)
```

## 3. Rejected: recipient not on the allowlist

```sh
python agent_client.py check GCNSD4IRKPA2ZB52YN5TNSCC3O3CCN4GZLK7EQ26LD3I6PRC5ZN6A6XZ 5
# REJECTED by policy: 5.0 XLM -> GCNS...A6XZ   (exit code 2)
```

(The owner account above is deliberately not allowlisted as a recipient.)

## Decision log

```sh
cat decision-log.jsonl
```

One JSON line per check: timestamp, contract, recipient, amount, and the
approved/rejected decision — the audit trail an owner reviews after the
agent has been paying on its own.

## Daily cap (v2, local)

The cumulative daily cap (`set_daily_cap`, `OverDailyCap`, reset per UTC
day) is implemented and unit-tested (`cargo test`, 8/8) but not yet
deployed; the live contract above is still v1. After the v2 redeploy this
demo gains a fourth step: approve 5 + 5 XLM against a 15 XLM daily cap,
then watch the next 6 XLM rejected by `OverDailyCap`.
