//! The GitHub account each token belongs to, recorded under the token's SHA-256 fingerprint in
//! `github-identity/<fingerprint>.json`. A token's account never changes, so a record never goes
//! stale and none is removed; writing one token's record leaves every other token's untouched.
//! A launch reads the record of the token in force, so starting one makes no GitHub request.

use ovenspring_integrations::github::{Account, GitRemote};
use ovenspring_store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

/// The account GitHub answered for one token, ready to be recorded under its fingerprint.
#[derive(Debug, Clone)]
pub struct TokenAccount {
    token_sha256: String,
    account: Account,
}

/// The stored shape of a record.
#[derive(Serialize, Deserialize)]
struct Recorded {
    login: String,
    id: u64,
}

impl TokenAccount {
    /// The account `account` read with `remote`'s token.
    pub fn new(remote: GitRemote<'_>, account: &Account) -> Self {
        Self {
            token_sha256: fingerprint(remote.token),
            account: account.clone(),
        }
    }

    /// Writes this token's record, atomically.
    pub fn record(&self, store: &Store) -> Result<(), StoreError> {
        let recorded = Recorded {
            login: self.account.login.clone(),
            id: self.account.id,
        };
        store.write_record(&record_path(&self.token_sha256), &recorded)?;
        Ok(())
    }
}

/// The account recorded for `remote`'s token. A missing or unreadable record is `None`, so the
/// daemon reads the account again.
pub(crate) fn recorded(store: &Store, remote: GitRemote<'_>) -> Option<Account> {
    let path = record_path(&fingerprint(remote.token));
    let recorded: Recorded = store.read_record(&path).ok().flatten()?;
    Some(Account {
        login: recorded.login,
        id: recorded.id,
    })
}

fn fingerprint(token: &str) -> String {
    ovenspring_store::hex(&Sha256::digest(token.as_bytes()))
}

fn record_path(token_sha256: &str) -> String {
    format!("github-identity/{token_sha256}.json")
}
