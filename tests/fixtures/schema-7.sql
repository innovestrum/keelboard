CREATE TABLE events(
  seq integer primary key autoincrement,
  at text not null,
  actor text not null,
  kind text not null,
  subject text,
  role text,
  payload text not null
);
INSERT INTO events VALUES(1,'2026-12-25T17:05:24.607Z','engineering','ask.pushed','open','engineering','{"version":1}');
INSERT INTO events VALUES(2,'2026-12-25T17:05:24.607Z','engineering','ask.pushed','answered','engineering','{"version":1}');
INSERT INTO events VALUES(3,'2026-12-25T17:05:24.608Z','owner','ask.answered','answered','engineering','{"auth":"owner-key","version":1}');
INSERT INTO events VALUES(4,'2026-12-25T17:05:24.608Z','engineering','ask.pushed','settled','engineering','{"version":1}');
INSERT INTO events VALUES(5,'2026-12-25T17:05:24.608Z','owner','ask.answered','settled','engineering','{"auth":"owner-key","version":1}');
INSERT INTO events VALUES(6,'2026-12-25T17:05:24.608Z','engineering','ask.pushed','later','engineering','{"version":1}');
INSERT INTO events VALUES(7,'2026-12-25T17:05:24.609Z','owner','ask.answered','later','engineering','{"auth":"owner-key","version":1}');
INSERT INTO events VALUES(8,'2026-12-25T17:05:24.609Z','engineering','ask.settled','settled','engineering','{"answer":1,"version":2}');
CREATE TABLE asks(
  id text primary key,
  role text not null,
  status text not null,
  version integer not null,
  doc text not null
);
INSERT INTO asks VALUES('open','engineering','open',1,'{"createdAt":"2026-12-25T08:00:00Z","options":[{"key":"a","label":"The customer"},{"key":"b","label":"The shop"}],"question":"Who pays?","role":"engineering","status":"open","title":"open"}');
INSERT INTO asks VALUES('answered','engineering','open',1,'{"createdAt":"2026-12-25T08:00:00Z","options":[{"key":"a","label":"The customer"},{"key":"b","label":"The shop"}],"question":"Who pays?","role":"engineering","status":"open","title":"answered"}');
INSERT INTO asks VALUES('settled','engineering','settled',2,'{"createdAt":"2026-12-25T08:00:00Z","options":[{"key":"a","label":"The customer"},{"key":"b","label":"The shop"}],"question":"Who pays?","role":"engineering","settledAt":"2026-12-25T17:05:24.609Z","status":"settled","title":"settled"}');
INSERT INTO asks VALUES('later','engineering','open',1,'{"createdAt":"2026-12-25T08:00:00Z","options":[{"key":"a","label":"The customer"},{"key":"b","label":"The shop"}],"question":"Who pays?","role":"engineering","status":"open","title":"later"}');
CREATE TABLE answers(
  id text primary key,
  version integer not null,
  doc text not null
);
INSERT INTO answers VALUES('answered',1,'{"askVersion":1,"at":"2026-12-25T17:05:24.608Z","auth":"owner-key","choice":"a","for":"2026-12-25T08:00:00Z","note":""}');
INSERT INTO answers VALUES('settled',1,'{"askVersion":1,"at":"2026-12-25T17:05:24.608Z","auth":"owner-key","choice":"a","for":"2026-12-25T08:00:00Z","note":"","record":"docs/12.md"}');
INSERT INTO answers VALUES('later',1,'{"askVersion":1,"at":"2026-12-25T17:05:24.609Z","auth":"owner-key","choice":"later","for":"2026-12-25T08:00:00Z","note":""}');
CREATE TABLE blobs(
  id text primary key,
  content_type text not null,
  size integer not null,
  stored_at text not null
);
CREATE TABLE problems(
  id text primary key,
  version integer not null,
  seen text not null
);
CREATE TABLE templates(
  name text not null,
  version integer not null,
  is_current integer not null,
  html text not null,
  primary key(name, version)
);
PRAGMA writable_schema=ON;
CREATE INDEX events_subject on events(subject);
CREATE UNIQUE INDEX templates_current on templates(name) where is_current;
PRAGMA writable_schema=OFF;
PRAGMA user_version = 7;
