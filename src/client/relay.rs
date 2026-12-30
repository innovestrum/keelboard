//! What the owner said elsewhere (ADR-0021).

use serde_json::Value;

use super::{Client, Result};
use crate::model::Relayed;

impl Client {
    /// Puts it on the board and settles the ask with it, unless they have only put it off. An answer that is sent again after a lost reply it is refused as
    /// `already_settled`; only a `record` tells the caller then that the first one was its own.
    pub fn relay(&self, relayed: &Relayed) -> Result<Value> {
        let id = self.checked(&relayed.id)?;
        // With a "later" nothing is decided yet, and the board refuses a record. Some agents send one all the same.
        let record = relayed.record.clone().filter(|_| !relayed.later);
        let call = Relayed {
            record,
            ..relayed.clone()
        };
        let call = serde_json::to_value(call).expect("texts and a number are JSON");
        let mut reply = self.post("relay", &call)?;
        if relayed.later {
            // The session has just said so itself, and a hook is to wait for the answer from now on.
            if let Err(e) = self.identity.notes_put_off(id) {
                (self.notice)(&format!("no hook may wait for the answer to this ask: {e}"));
            } else if self.is_waited_for() {
                reply["wakes"] = true.into();
            }
        }
        Ok(reply)
    }
}
