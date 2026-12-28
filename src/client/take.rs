//! A session that goes on in the place of another one (ADR-0026).

use serde_json::{json, Value};

use super::{Client, Result};

impl Client {
    /// Has the ask `id` be the calling session's from now on, or all of its role that aren't settled. `yours` in the
    /// reply has those that are, also after a lost reply.
    pub fn take(&self, id: Option<&str>) -> Result<Value> {
        let mut call = json!({});
        if let Some(id) = id {
            call["id"] = self.checked(id)?.into();
        }
        let mut reply = self.post("take", &call)?;
        let yours = reply["yours"].as_array().into_iter().flatten();
        let ids = |state: &'static str| {
            let of_state = yours.clone().filter(move |ask| ask["state"] == state);
            of_state.filter_map(|ask| ask["id"].as_str())
        };
        for id in ids("later") {
            // The reply says so. Without the note a hook would wake the session to say it once more.
            let _ = self.identity.notes_put_off(id);
        }
        let waits = ["open", "later", "reopened"].map(|state| ids(state).count());
        if waits.iter().any(|count| *count > 0) && self.is_waited_for() {
            reply["wakes"] = true.into();
        }
        Ok(reply)
    }
}
