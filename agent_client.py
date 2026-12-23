"""Agent client for the policy-guarded wallet (Stellar testnet).

The agent never pays blind. Before any payment it asks the on-chain policy
contract (`check_payment`) via a read-only Soroban RPC simulation — no
signing, no transaction submission, no secret key needed — and appends the
decision to a JSONL decision log. Only an APPROVED decision may proceed to
an actual payment (authorize_payment + transfer), which is a separate,
explicitly-approved step and intentionally not done here.

Usage:
    pip install stellar-sdk
    python agent_client.py check <recipient G...> <amount_xlm>
    python agent_client.py check <recipient> 5 --log decisions.jsonl

Exit code: 0 = approved by policy, 2 = rejected by policy, 1 = error.
"""
import argparse
import json
import sys
from datetime import datetime, timezone
from decimal import Decimal, InvalidOperation
from pathlib import Path

from stellar_sdk import Network, SorobanServer, TransactionBuilder, scval
from stellar_sdk import xdr as stellar_xdr

RPC_URL = "https://soroban-testnet.stellar.org"
CONTRACT_ID = "CBOYNKVPCLWUZLHHKOTLROOSG57JH63JM2FZB4HSMSMYYH3WNFQ6BFVJ"
# Public owner account, used only as the simulation source account.
# Simulation never signs or submits, so no secret is involved.
SIM_SOURCE = "GCNSD4IRKPA2ZB52YN5TNSCC3O3CCN4GZLK7EQ26LD3I6PRC5ZN6A6XZ"
STROOPS_PER_XLM = 10_000_000


def xlm_to_stroops(amount_xlm: str) -> int:
    try:
        stroops = Decimal(amount_xlm) * STROOPS_PER_XLM
    except InvalidOperation:
        raise ValueError(f"amount is not a number: {amount_xlm!r}")
    if stroops != stroops.to_integral_value():
        raise ValueError("amount has more than 7 decimal places (below 1 stroop)")
    return int(stroops)


def check_payment(recipient: str, amount_stroops: int,
                  contract_id: str = CONTRACT_ID,
                  rpc_url: str = RPC_URL,
                  source: str = SIM_SOURCE) -> bool:
    """Ask the policy contract, read-only. True only if it would approve now."""
    server = SorobanServer(rpc_url)
    account = server.load_account(source)
    tx = (
        TransactionBuilder(account, Network.TESTNET_NETWORK_PASSPHRASE, base_fee=100)
        .set_timeout(300)
        .append_invoke_contract_function_op(
            contract_id,
            "check_payment",
            [scval.to_address(recipient), scval.to_int128(amount_stroops)],
        )
        .build()
    )
    sim = server.simulate_transaction(tx)
    if sim.error:
        raise RuntimeError(f"simulation error: {sim.error}")
    if not sim.results:
        raise RuntimeError("simulation returned no result")
    result_xdr = stellar_xdr.SCVal.from_xdr(sim.results[0].xdr)
    return bool(scval.from_bool(result_xdr))


def log_decision(log_path: Path, recipient: str, amount_stroops: int,
                 approved: bool, contract_id: str = CONTRACT_ID) -> dict:
    entry = {
        "ts_utc": datetime.now(timezone.utc).isoformat(),
        "contract_id": contract_id,
        "recipient": recipient,
        "amount_stroops": amount_stroops,
        "amount_xlm": amount_stroops / STROOPS_PER_XLM,
        "decision": "approved" if approved else "rejected",
        "source": "check_payment simulation (read-only, no tx submitted)",
    }
    with log_path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(entry) + "\n")
    return entry


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)
    p_check = sub.add_parser("check", help="ask the policy before paying")
    p_check.add_argument("recipient", help="recipient account (G...)")
    p_check.add_argument("amount_xlm", help="amount in XLM, e.g. 5 or 0.5")
    p_check.add_argument("--contract", default=CONTRACT_ID)
    p_check.add_argument("--rpc", default=RPC_URL)
    p_check.add_argument("--log", default="decision-log.jsonl",
                         help="JSONL decision log to append to")
    args = parser.parse_args(argv)

    try:
        amount_stroops = xlm_to_stroops(args.amount_xlm)
        approved = check_payment(args.recipient, amount_stroops,
                                 contract_id=args.contract, rpc_url=args.rpc)
    except Exception as e:  # noqa: BLE001 - CLI boundary, report plainly
        print(f"ERROR: {e}", file=sys.stderr)
        return 1

    entry = log_decision(Path(args.log), args.recipient, amount_stroops,
                         approved, contract_id=args.contract)
    verdict = "APPROVED" if approved else "REJECTED"
    print(f"{verdict} by policy: {entry['amount_xlm']} XLM -> {args.recipient}")
    print(f"decision logged to {args.log}")
    return 0 if approved else 2


if __name__ == "__main__":
    raise SystemExit(main())
