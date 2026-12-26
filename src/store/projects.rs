//! What the page calls each project, and where the refs of its asks lead (ADR-0025). An ask doesn't need it: a
//! project without a name goes by its key.

use std::collections::BTreeMap;

use rusqlite::{params, OptionalExtension};
use serde_json::json;

use super::{append, Store};
use crate::error::{Error, Result};
use crate::model::{Actor, ProjectInfo, ProjectKey, Role};

/// The page has it on each ask of a list, in one line.
pub const MAX_PROJECT_NAME_CHARS: usize = 80;
/// As JSON. A project has a handful of links.
const MAX_LINKS_BYTES: usize = 4 * 1024;

impl Store {
    /// Notes how `role`'s project is called and where its refs lead. The board's own project has both from the
    /// board's settings, and for it nothing changes.
    pub fn name_project(
        &mut self,
        role: &Role,
        name: &str,
        ref_links: &BTreeMap<String, String>,
    ) -> Result<()> {
        let Some(key) = role.project() else {
            return Ok(());
        };
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_PROJECT_NAME_CHARS {
            return Err(Error::Invalid(format!(
                "a project's name is 1 to {MAX_PROJECT_NAME_CHARS} characters"
            )));
        }
        let links = json!(ref_links).to_string();
        if links.len() > MAX_LINKS_BYTES {
            return Err(Error::Invalid(format!(
                "the links of a project take up to {MAX_LINKS_BYTES} bytes"
            )));
        }
        let now = self.now();
        let tx = self.conn.transaction()?;
        let sql = "select name, ref_links from projects where key = ?1";
        let known = tx.query_row(sql, [key.as_str()], |r| Ok((r.get(0)?, r.get(1)?)));
        // Each session says it again.
        if known.optional()? == Some((name.to_owned(), links.clone())) {
            return Ok(());
        }
        tx.execute(
            "insert into projects(key, name, ref_links) values(?1, ?2, ?3)
             on conflict(key) do update set name = ?2, ref_links = ?3",
            params![key.as_str(), name, links],
        )?;
        let payload = json!({ "project": key.as_str() });
        append(&tx, &now, Actor::Role(role), "project.named", None, payload)?;
        Ok(tx.commit()?)
    }

    /// Whether an ask with `project` in front of its id waits for anybody: for the owner, or as a draft or an answer
    /// for its agents.
    pub fn has_open_asks(&self, project: &ProjectKey) -> Result<bool> {
        let sql =
            "select exists(select 1 from asks where id glob ?1 and status in ('open', 'draft'))";
        let ids = format!("{project}:*");
        Ok(self.conn.query_row(sql, [ids], |r| r.get(0))?)
    }

    /// Every project that has said its name.
    pub fn projects(&self) -> Result<Vec<ProjectInfo>> {
        let mut stmt = self
            .conn
            .prepare("select key, name, ref_links from projects order by key")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (key, name, ref_links) = row?;
            Ok(ProjectInfo {
                key: ProjectKey::new(key)?,
                name,
                ref_links: serde_json::from_str(&ref_links)?,
            })
        })
        .collect()
    }
}
