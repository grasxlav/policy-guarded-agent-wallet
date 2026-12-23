#![no_std]

//! Policy-guarded agent wallet (Soroban, Stellar testnet).
//!
//! An AI agent may pay automatically, but every payment must first pass this
//! policy contract:
//! - per-transaction spending cap,
//! - recipient allowlist,
//! - rejection of the zero / invalid recipient address (the recipient-zero
//!   bug class: output silently burned to address(0)),
//! - owner pause / kill switch,
//! - an optional daily cap on cumulative approved amount (UTC day),
//! - a decision event on approval, so judges can verify from the tx hash.

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, symbol_short, Address, Env, String,
    Symbol,
};

/// Strkey of the all-zero Stellar account. Paying it burns the funds.
const ZERO_ADDRESS_STRKEY: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    Paused = 3,
    InvalidAmount = 4,
    ZeroRecipient = 5,
    OverCap = 6,
    NotAllowlisted = 7,
    OverDailyCap = 8,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Owner,
    CapPerTx,
    Paused,
    Allowlisted(Address),
    /// Optional cumulative cap per UTC day, in stroops. 0 / absent = off.
    DailyCap,
    /// UTC day index (ledger timestamp / 86_400) the spent total belongs to.
    SpentDay,
    /// Cumulative approved amount for `SpentDay`, in stroops.
    SpentToday,
}

#[contract]
pub struct PolicyWallet;

#[contractimpl]
impl PolicyWallet {
    /// One-time setup. `cap_per_tx` is in stroops (1 XLM = 10_000_000).
    pub fn initialize(env: Env, owner: Address, cap_per_tx: i128) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Owner) {
            return Err(Error::AlreadyInitialized);
        }
        if cap_per_tx <= 0 {
            return Err(Error::InvalidAmount);
        }
        owner.require_auth();
        env.storage().instance().set(&DataKey::Owner, &owner);
        env.storage()
            .instance()
            .set(&DataKey::CapPerTx, &cap_per_tx);
        env.storage().instance().set(&DataKey::Paused, &false);
        Ok(())
    }

    pub fn owner(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Owner)
            .ok_or(Error::NotInitialized)
    }

    pub fn cap_per_tx(env: Env) -> Result<i128, Error> {
        env.storage()
            .instance()
            .get(&DataKey::CapPerTx)
            .ok_or(Error::NotInitialized)
    }

    pub fn is_paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    /// Daily cap in stroops; 0 means the daily cap is disabled.
    pub fn daily_cap(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::DailyCap)
            .unwrap_or(0)
    }

    /// Cumulative approved amount for the current UTC day, in stroops.
    pub fn spent_today(env: Env) -> i128 {
        Self::spent_for_today(&env)
    }

    pub fn is_allowlisted(env: Env, recipient: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Allowlisted(recipient))
            .unwrap_or(false)
    }

    // --- owner-only administration ---

    pub fn set_cap(env: Env, cap_per_tx: i128) -> Result<(), Error> {
        Self::require_owner(&env)?;
        if cap_per_tx <= 0 {
            return Err(Error::InvalidAmount);
        }
        env.storage()
            .instance()
            .set(&DataKey::CapPerTx, &cap_per_tx);
        Ok(())
    }

    /// Set (or, with 0, disable) the cumulative daily cap. Owner only.
    /// Kept separate from `initialize` so the deployed interface stays
    /// compatible: initialize first, then opt in to a daily cap.
    pub fn set_daily_cap(env: Env, daily_cap: i128) -> Result<(), Error> {
        Self::require_owner(&env)?;
        if daily_cap < 0 {
            return Err(Error::InvalidAmount);
        }
        env.storage()
            .instance()
            .set(&DataKey::DailyCap, &daily_cap);
        Ok(())
    }

    pub fn add_allowlist(env: Env, recipient: Address) -> Result<(), Error> {
        Self::require_owner(&env)?;
        if Self::is_zero_address(&env, &recipient) {
            return Err(Error::ZeroRecipient);
        }
        env.storage()
            .persistent()
            .set(&DataKey::Allowlisted(recipient), &true);
        Ok(())
    }

    pub fn remove_allowlist(env: Env, recipient: Address) -> Result<(), Error> {
        Self::require_owner(&env)?;
        env.storage()
            .persistent()
            .remove(&DataKey::Allowlisted(recipient));
        Ok(())
    }

    /// Kill switch: while paused, every payment authorization is rejected.
    pub fn set_paused(env: Env, paused: bool) -> Result<(), Error> {
        Self::require_owner(&env)?;
        env.storage().instance().set(&DataKey::Paused, &paused);
        env.events()
            .publish((symbol_short!("paused"),), paused);
        Ok(())
    }

    // --- the policy gate ---

    /// Read-only pre-check for the agent client. Returns true only if
    /// `authorize_payment` would approve right now.
    pub fn check_payment(env: Env, recipient: Address, amount: i128) -> bool {
        Self::evaluate(&env, &recipient, amount).is_ok()
    }

    /// Authorize one payment. On approval, emits a `decision` event
    /// (recipient, amount) that is verifiable from the transaction hash.
    /// On rejection the invocation fails with a typed error, so the failed
    /// transaction itself is the on-chain proof of the rejection.
    pub fn authorize_payment(
        env: Env,
        recipient: Address,
        amount: i128,
    ) -> Result<Symbol, Error> {
        Self::evaluate(&env, &recipient, amount)?;
        // Record the approval against today's cumulative total before
        // emitting the decision event, so the daily cap counts it.
        env.storage()
            .instance()
            .set(&DataKey::SpentDay, &Self::today(&env));
        env.storage().instance().set(
            &DataKey::SpentToday,
            &(Self::spent_for_today(&env) + amount),
        );
        env.events().publish(
            (symbol_short!("decision"), recipient),
            (symbol_short!("approved"), amount),
        );
        Ok(symbol_short!("approved"))
    }

    fn evaluate(env: &Env, recipient: &Address, amount: i128) -> Result<(), Error> {
        let cap: i128 = env
            .storage()
            .instance()
            .get(&DataKey::CapPerTx)
            .ok_or(Error::NotInitialized)?;
        if Self::is_paused(env.clone()) {
            return Err(Error::Paused);
        }
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if Self::is_zero_address(env, recipient) {
            return Err(Error::ZeroRecipient);
        }
        if amount > cap {
            return Err(Error::OverCap);
        }
        let daily_cap: i128 = env
            .storage()
            .instance()
            .get(&DataKey::DailyCap)
            .unwrap_or(0);
        if daily_cap > 0 && Self::spent_for_today(env) + amount > daily_cap {
            return Err(Error::OverDailyCap);
        }
        if !Self::is_allowlisted(env.clone(), recipient.clone()) {
            return Err(Error::NotAllowlisted);
        }
        Ok(())
    }

    fn today(env: &Env) -> u64 {
        env.ledger().timestamp() / 86_400
    }

    fn spent_for_today(env: &Env) -> i128 {
        let spent_day: u64 = env
            .storage()
            .instance()
            .get(&DataKey::SpentDay)
            .unwrap_or(0);
        if spent_day != Self::today(env) {
            return 0;
        }
        env.storage()
            .instance()
            .get(&DataKey::SpentToday)
            .unwrap_or(0)
    }

    fn require_owner(env: &Env) -> Result<Address, Error> {
        let owner: Address = env
            .storage()
            .instance()
            .get(&DataKey::Owner)
            .ok_or(Error::NotInitialized)?;
        owner.require_auth();
        Ok(owner)
    }

    fn is_zero_address(env: &Env, recipient: &Address) -> bool {
        recipient.to_string() == String::from_str(env, ZERO_ADDRESS_STRKEY)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Ledger as _};

    fn setup() -> (Env, PolicyWalletClient<'static>, Address, Address) {
        let env = Env::default();
        env.mock_all_auths();
        let contract_id = env.register(PolicyWallet, ());
        let client = PolicyWalletClient::new(&env, &contract_id);
        let owner = Address::generate(&env);
        let recipient = Address::generate(&env);
        client.initialize(&owner, &100_000_000); // cap: 10 XLM in stroops
        (env, client, owner, recipient)
    }

    #[test]
    fn approves_allowlisted_within_cap() {
        let (_env, client, _owner, recipient) = setup();
        client.add_allowlist(&recipient);
        assert!(client.check_payment(&recipient, &50_000_000));
        assert_eq!(
            client.authorize_payment(&recipient, &50_000_000),
            symbol_short!("approved")
        );
    }

    #[test]
    fn rejects_over_cap() {
        let (_env, client, _owner, recipient) = setup();
        client.add_allowlist(&recipient);
        assert!(!client.check_payment(&recipient, &100_000_001));
        assert_eq!(
            client.try_authorize_payment(&recipient, &100_000_001),
            Err(Ok(Error::OverCap))
        );
    }

    #[test]
    fn rejects_not_allowlisted() {
        let (_env, client, _owner, recipient) = setup();
        assert!(!client.check_payment(&recipient, &1_000_000));
        assert_eq!(
            client.try_authorize_payment(&recipient, &1_000_000),
            Err(Ok(Error::NotAllowlisted))
        );
    }

    #[test]
    fn rejects_zero_recipient() {
        let (env, client, _owner, _recipient) = setup();
        let zero = Address::from_string(&String::from_str(&env, ZERO_ADDRESS_STRKEY));
        assert!(!client.check_payment(&zero, &1_000_000));
        assert_eq!(
            client.try_authorize_payment(&zero, &1_000_000),
            Err(Ok(Error::ZeroRecipient))
        );
        assert_eq!(
            client.try_add_allowlist(&zero),
            Err(Ok(Error::ZeroRecipient))
        );
    }

    #[test]
    fn daily_cap_blocks_cumulative_overage() {
        let (_env, client, _owner, recipient) = setup();
        client.add_allowlist(&recipient);
        client.set_daily_cap(&120_000_000); // 12 XLM/day, per-tx cap is 10
        assert_eq!(client.daily_cap(), 120_000_000);
        // First 10 XLM fits both caps.
        assert_eq!(
            client.authorize_payment(&recipient, &100_000_000),
            symbol_short!("approved")
        );
        assert_eq!(client.spent_today(), 100_000_000);
        // Another 5 XLM is within the per-tx cap but over the daily cap.
        assert!(!client.check_payment(&recipient, &50_000_000));
        assert_eq!(
            client.try_authorize_payment(&recipient, &50_000_000),
            Err(Ok(Error::OverDailyCap))
        );
        // Exactly the remaining 2 XLM still fits.
        assert!(client.check_payment(&recipient, &20_000_000));
    }

    #[test]
    fn daily_cap_resets_next_utc_day() {
        let (env, client, _owner, recipient) = setup();
        client.add_allowlist(&recipient);
        client.set_daily_cap(&100_000_000);
        env.ledger().set_timestamp(86_400 * 100);
        client.authorize_payment(&recipient, &100_000_000);
        assert!(!client.check_payment(&recipient, &1_000_000));
        env.ledger().set_timestamp(86_400 * 101);
        assert_eq!(client.spent_today(), 0);
        assert!(client.check_payment(&recipient, &100_000_000));
    }

    #[test]
    fn daily_cap_disabled_by_default() {
        let (_env, client, _owner, recipient) = setup();
        client.add_allowlist(&recipient);
        assert_eq!(client.daily_cap(), 0);
        client.authorize_payment(&recipient, &100_000_000);
        client.authorize_payment(&recipient, &100_000_000);
        assert_eq!(client.spent_today(), 200_000_000);
    }

    #[test]
    fn pause_blocks_everything() {
        let (_env, client, _owner, recipient) = setup();
        client.add_allowlist(&recipient);
        client.set_paused(&true);
        assert_eq!(
            client.try_authorize_payment(&recipient, &1_000_000),
            Err(Ok(Error::Paused))
        );
        client.set_paused(&false);
        assert!(client.check_payment(&recipient, &1_000_000));
    }
}
