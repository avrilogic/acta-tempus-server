//! What a call needs. Every area names its calls in a table (`ACCESS`), the
//! server puts them together; a call that no table names is refused, so a
//! forgotten line shows as a call that does not work, never as one that works
//! for everybody.

use acta_rules::permissions::Ability;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Also without a session (sign-in, sign-up, an invitation's page).
    Public,
    /// Any signed-in account.
    SignedIn,
    Can(Ability),
}

/// `("acta.accounts.v1.AccountService/Memberships", Need::SignedIn)`
pub type Access = [(&'static str, Need)];
