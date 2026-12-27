//! Makes a board of today one from before each project had its own set of templates (schema 10), as SQL.

/// The tables stand as the migrations of that build wrote them: an import compares their text.
pub const BEFORE_SETS: &str = "
drop table proposals; drop table rules;
drop table templates;
create table templates(
  name text not null,
  version integer not null,
  is_current integer not null,
  html text not null,
  primary key(name, version)
);
create unique index templates_current on templates(name) where is_current;
";
