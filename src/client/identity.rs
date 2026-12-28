//! Who a call says it is from (ADR-0026). What was set comes first: a token, or a role's name. Only where nothing is
//! set does the agent's own word count, and the session it is at.

use std::fs::File;
use std::io;
use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value};

use super::token::Caller;
use super::{ClientError, Result};
use crate::asker::{Origin, Said};
use crate::model::ProjectKey;
use crate::session::{self, Claude, Session, Stays};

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

    /// The `role` of a new ask is said for the call. Where something is set, the board compares the two. In a
    /// correction it is as a rule what the board has written there itself, so nobody has said it.
    pub fn take_role(&self, ask: &mut Map<String, Value>, is_correction: bool) -> Result<()> {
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
        if is_correction {
            // The board knows the role, and only has to know whose call it is.
            ask.remove("role");
            if self.said().or_else(|| self.session()?.role).is_none() {
                *self.said.lock().unwrap_or_else(PoisonError::into_inner) = Some(said);
            }
            return Ok(());
        }
        if self.said().is_some_and(|other| other.role != said.role) {
            return Err(ClientError::Ask(
                "the ask has another role than the call".into(),
            ));
        }
        self.say(text)?;
        ask.insert("role".into(), said.role.as_str().into());
        Ok(())
    }

    fn session(&self) -> Option<Session> {
        let known = self.claude.and_then(Claude::session);
        match &self.session {
            Some(id) => known
                .filter(|known| known.id == *id)
                .or_else(|| Some(Session::of(id))),
            None => known,
        }
    }

    /// The sessions that run at this moment, if the caller is one.
    pub fn there(&self) -> Vec<String> {
        self.is_session().then(session::there).unwrap_or_default()
    }

    /// Kept while an agent at a session waits, so that the hook doesn't wake it with the same answer. Without the
    /// lock it may.
    pub fn waits(&self) -> Option<File> {
        let claude = self.claude.filter(|_| self.is_session());
        claude.and_then(|claude| claude.waits().ok())
    }

    /// The agent has put the ask off for the owner. Without a session there is nobody to be woken.
    pub fn notes_put_off(&self, ask: &str) -> io::Result<()> {
        match self.session().filter(|_| self.is_open) {
            Some(session) => Stays::PutOff.note(&session.id, ask),
            None => Ok(()),
        }
    }

    /// Whether a hook waits for the answers to what the session asks.
    pub fn is_waited_for(&self) -> bool {
        self.is_open && self.session().is_some_and(|session| session.waits)
    }

    pub fn is_session(&self) -> bool {
        self.is_open && self.session().is_some()
    }

    /// Asked for each call: a wait of hours goes on while sessions come and go.
    pub fn now(&self) -> Identity {
        if !self.is_open {
            return Identity {
                caller: self.caller.clone(),
                from: None,
            };
        }
        let (id, name, role) = self
            .session()
            .map_or((None, None, None), |s| (Some(s.id), s.name, s.role));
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
