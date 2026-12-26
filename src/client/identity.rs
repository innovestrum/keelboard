//! Who a call says it is from (ADR-0026). What was set comes first: a token, or a role's name. Only where nothing is
//! set does the agent's own word count, and the session it is at.

use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value};

use super::token::Caller;
use super::{ClientError, Result};
use crate::asker::{Origin, Said};
use crate::model::ProjectKey;
use crate::session::{self, Claude, Session};

/// What is known of the caller before a call.
pub(super) struct Known {
    caller: Caller,
    is_open: bool,
    claude: Option<Claude>,
    /// The session of a hook. The one that its Claude Code is at may be another by now.
    session: Option<String>,
    said: Mutex<Option<Said>>,
}

/// The headers of one call.
pub(super) struct Identity {
    pub caller: Caller,
    pub from: Option<Origin>,
}

impl Known {
    pub fn new(caller: Caller, is_open: bool) -> Self {
        Known {
            caller,
            is_open,
            claude: None,
            session: None,
            said: Mutex::default(),
        }
    }

    pub fn at(&mut self, claude: Option<Claude>, session: Option<&str>) {
        self.claude = claude;
        self.session = session.map(Into::into);
    }

    pub fn project(&self) -> Option<&ProjectKey> {
        self.caller.project()
    }

    fn said(&self) -> Option<Said> {
        self.said
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn say(&self, text: &str) -> Result<()> {
        let said = Said::parse(text).map_err(|e| ClientError::Ask(e.to_string()))?;
        match &self.caller {
            Caller::Role(role) if !self.is_open && role.as_str() != said.role.as_str() => {
                return Err(ClientError::Ask(format!(
                    "KEELBOARD_ROLE_NAME says that the role is {role}: leave yours out"
                )));
            }
            _ => {}
        }
        if let Some(claude) = self.claude.filter(|_| self.is_open) {
            // Without it the next call has to say it again.
            let _ = claude.says(&said);
        }
        *self.said.lock().unwrap_or_else(PoisonError::into_inner) = Some(said);
        Ok(())
    }

    /// The `role` of an ask is said for the call. Where something is set, the board compares the two.
    pub fn take_role(&self, ask: &mut Map<String, Value>) -> Result<()> {
        let in_ask = ask.get("role").and_then(Value::as_str);
        if !self.is_open {
            // Only the board knows whose a token is, and it refuses an ask of another role.
            let said = in_ask.map_or_else(|| self.said(), |text| Said::parse(text).ok());
            if let Some(said) = said {
                ask.insert("role".into(), said.role.as_str().into());
            }
            return Ok(());
        }
        let Some(text) = in_ask else {
            return Ok(());
        };
        let said = Said::parse(text).map_err(|e| ClientError::Ask(e.to_string()))?;
        if self.said().is_some_and(|other| other.role != said.role) {
            return Err(ClientError::Ask(
                "the ask has another role than the call".into(),
            ));
        }
        self.say(text)?;
        ask.insert("role".into(), said.role.as_str().into());
        Ok(())
    }

    /// Asked for each call: a wait of hours goes on while sessions come and go.
    pub fn now(&self) -> Identity {
        if !self.is_open {
            return Identity {
                caller: self.caller.clone(),
                from: None,
            };
        }
        let known = self.claude.and_then(Claude::session);
        let session = match &self.session {
            Some(id) => known
                .filter(|known| known.id == *id)
                .or_else(|| Some(Session::of(id))),
            None => known,
        };
        let (id, name, role) = session.map_or((None, None, None), |s| (Some(s.id), s.name, s.role));
        let said = self.said().or(role);
        let caller = match (&self.caller, &said) {
            (Caller::Role(called), Some(said)) => {
                Caller::Role(said.role.clone().of(called.project().cloned()))
            }
            (caller, _) => caller.clone(),
        };
        let from = Origin {
            there: id.as_ref().map_or_else(Vec::new, |_| session::there()),
            session: id,
            no_role: said.is_none(),
            name: said.map(|said| said.name).or(name),
        };
        Identity {
            caller,
            from: Some(from),
        }
    }
}
