# Demo: the agent asks the policy before paying

Read-only demo against the live Stellar testnet contract (v2, with the
cumulative daily cap). No secret key, no transaction is signed or
submitted — each check is a Soroban RPC simulation of `check_payment`,
and every decision is appended to `decision-log.jsonl`.

- Contract (v2): `CBOYNKVPCLWUZLHHKOTLROOSG57JH63JM2FZB4HSMSMYYH3WNFQ6BFVJ`
- Policy on the live contract: 10 XLM cap per transaction, 15 XLM
  cumulative cap per UTC day, recipient allowlist, zero/invalid recipient
  rejected, owner pause/kill switch.
- Allowlisted demo recipient:
  `GBGTE3WHNSDZ6VJZLDJLW5LWLSL7KSUZRQNJD55OT7G3KW4B7OYTZZGI`

## Setup

```sh
pip install stellar-sdk
```

## 1. Approved: allowlisted recipient, within caps

```sh
python agent_client.py check GBGTE3WHNSDZ6VJZLDJLW5LWLSL7KSUZRQNJD55OT7G3KW4B7OYTZZGI 5
# APPROVED by policy: 5.0 XLM -> GBGT...ZZGI   (exit code 0)
```

On-chain evidence of the same approval path (5 XLM + 5 XLM authorized
against the 15 XLM daily cap, 23 Dec 2026):
`b80c558f69359365e653a233af67385026bcf86f1df15b8ff897ee078113d7fc`,
`84b726a72f51324fb320fc3b0a90f3202c32f0a1ff6d172835117814dd84ad01`

## 2. Rejected: over the daily cap

After the two 5 XLM approvals above, 10 of the 15 XLM daily cap for
23 Dec 2026 (UTC) is used, so the next 6 XLM is rejected with
`OverDailyCap` even though it is under the per-transaction cap:

```sh
python agent_client.py check GBGTE3WHNSDZ6VJZLDJLW5LWLSL7KSUZRQNJD55OT7G3KW4B7OYTZZGI 6
# REJECTED by policy: 6.0 XLM -> GBGT...ZZGI  (exit code 2, on 23 Dec 2026 UTC)
```

The daily counter resets automatically the next UTC day.

## 3. Rejected: over the per-transaction cap

```sh
python agent_client.py check GBGTE3WHNSDZ6VJZLDJLW5LWLSL7KSUZRQNJD55OT7G3KW4B7OYTZZGI 50
# REJECTED by policy: 50.0 XLM -> GBGT...ZZGI  (exit code 2)
```

## 4. Rejected: recipient not on the allowlist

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
