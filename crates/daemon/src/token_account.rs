//! The GitHub account of a token, recorded in `github-identity.json` with the token's SHA-256
//! fingerprint. A token's account never changes, so the record holds while it names the token in
//! force, and a launch reads it instead of asking GitHub.

use ovenspring_integrations::github::{Account, GitRemote};
use ovenspring_store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

const FILE: &str = "github-identity.json";

/// The account GitHub answered for one token, ready to be recorded.
#[derive(Debug, Clone)]
pub struct TokenAccount {
    token_sha256: String,
    account: Account,
}

#[derive(Serialize, Deserialize)]
struct Recorded {
    token_sha256: String,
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

    /// Writes the record, atomically, in place of the one before.
    pub fn record(&self, store: &Store) -> Result<(), StoreError> {
        let recorded = Recorded {
            token_sha256: self.token_sha256.clone(),
            login: self.account.login.clone(),
            id: self.account.id,
        };
        store.write_record(FILE, &recorded)?;
        Ok(())
    }
}

/// The account recorded for `remote`'s token. A missing or unreadable record, or one for another
/// token, is `None`, so the daemon reads the account again.
pub(crate) fn recorded(store: &Store, remote: GitRemote<'_>) -> Option<Account> {
    let recorded: Recorded = store.read_record(FILE).ok().flatten()?;
    (recorded.token_sha256 == fingerprint(remote.token)).then_some(Account {
        login: recorded.login,
        id: recorded.id,
    })
}

fn fingerprint(token: &str) -> String {
    ovenspring_store::hex(&Sha256::digest(token.as_bytes()))
}
