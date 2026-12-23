-- A board as the last schema-6 build (d6a9a74) wrote it, when every template was one of keelboard's own
-- (ADR-0017): dumped from a real database, never edited. The create statements must stay byte for
-- byte what migrations 1 to 6 leave: an import compares them.
CREATE TABLE events(
  seq integer primary key autoincrement,
  at text not null,
  actor text not null,
  kind text not null,
  subject text,
  role text,
  payload text not null
);
INSERT INTO events VALUES(1,'2026-12-23T10:00:00.000Z','engineering','ask.pushed','open','engineering','{"version":1}');
INSERT INTO events VALUES(2,'2026-12-23T10:00:01.000Z','engineering','ask.pushed','answered','engineering','{"version":1}');
INSERT INTO events VALUES(3,'2026-12-23T10:00:02.000Z','engineering','ask.pushed','seats','engineering','{"version":1}');
INSERT INTO events VALUES(4,'2026-12-23T10:00:03.000Z','engineering','draft.pushed','draft','engineering','{"version":1}');
INSERT INTO events VALUES(5,'2026-12-23T10:00:04.000Z','owner','ask.answered','answered','engineering','{"version":1}');
INSERT INTO events VALUES(6,'2026-12-23T10:00:05.000Z','owner','ask.problem','open','engineering','{"version":1}');
CREATE TABLE asks(
  id text primary key,
  role text not null,
  status text not null,
  version integer not null,
  doc text not null
);
INSERT INTO asks VALUES('open','engineering','open',1,'{"createdAt":"2026-12-23T09:00:00Z","data":{"head":["Who pays","Left"],"options":["a","b"],"rows":[["The customer","86"],["Магазин","78"]]},"options":[{"key":"a","label":"The customer"},{"key":"b","label":"The shop"}],"question":"Who pays?","role":"engineering","status":"open","template":"table","title":"open"}');
INSERT INTO asks VALUES('answered','engineering','open',1,'{"createdAt":"2026-12-23T09:00:00Z","data":{"head":["Who pays","Left"],"options":["a","b"],"rows":[["The customer","86"],["Магазин","78"]]},"options":[{"key":"a","label":"The customer"},{"key":"b","label":"The shop"}],"question":"Who pays?","role":"engineering","status":"open","template":"table","title":"answered"}');
INSERT INTO asks VALUES('seats','engineering','open',1,'{"createdAt":"2026-12-23T09:00:00Z","options":[{"key":"a","label":"The customer"},{"key":"b","label":"The shop"}],"question":"Who pays?","role":"engineering","status":"open","title":"seats"}');
INSERT INTO asks VALUES('draft','engineering','draft',1,'{"createdAt":"2026-12-23T09:00:00Z","data":{"head":["Who pays","Left"],"options":["a","b"],"rows":[["The customer","86"],["Магазин","78"]]},"options":[{"key":"a","label":"The customer"},{"key":"b","label":"The shop"}],"question":"Who pays?","role":"engineering","status":"draft","template":"table","title":"draft"}');
CREATE TABLE answers(
  id text primary key,
  version integer not null,
  doc text not null
);
INSERT INTO answers VALUES('answered',1,'{"askVersion":1,"at":"2026-12-23T10:00:04.000Z","choice":"a","data":{"winter":true},"for":"2026-12-23T09:00:00Z","note":"","template":{"name":"table"},"words":"Only in winter.","wordsFor":"a"}');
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
INSERT INTO problems VALUES('open',1,'[{"line":4,"what":"x is not a function","when":"while loading"}]');
CREATE INDEX events_subject on events(subject);
PRAGMA user_version = 6;
