//! An answer that the owner gave elsewhere (ADR-0021).

use serde_json::Value;

use super::{checked, Client, Result};
use crate::model::Relayed;

impl Client {
    /// Puts it on the board and settles the ask with it. Sent again after a lost reply it is refused as
    /// `already_settled`; only a `record` tells the caller then that the first one was its own.
    pub fn relay(&self, relayed: &Relayed) -> Result<Value> {
        checked(&relayed.id)?;
        let call = serde_json::to_value(relayed).expect("texts and a number are JSON");
        self.post("relay", &call)
    }
}
