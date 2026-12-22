-- A board as the last schema-3 build (9d8a3ec) wrote it, when an ask was still closed and dropped
-- (ADR-0012): dumped from a real database, never edited. The create statements must stay byte for
-- byte what migrations 1 to 3 leave: an import compares them.
CREATE TABLE events(
  seq integer primary key autoincrement,
  at text not null,
  actor text not null,
  kind text not null,
  subject text,
  role text,
  payload text not null
);
INSERT INTO events VALUES(1,'2026-12-08T10:00:02.000Z','engineering','ask.pushed','open','engineering','{"version":1}');
INSERT INTO events VALUES(2,'2026-12-08T10:00:03.000Z','engineering','ask.pushed','closed','engineering','{"version":1}');
INSERT INTO events VALUES(3,'2026-12-08T10:00:04.000Z','engineering','ask.pushed','moot','engineering','{"version":1}');
INSERT INTO events VALUES(4,'2026-12-08T10:00:05.000Z','engineering','ask.pushed','removed','engineering','{"version":1}');
INSERT INTO events VALUES(5,'2026-12-08T10:00:06.000Z','engineering','ask.pushed','frozen','engineering','{"version":1}');
INSERT INTO events VALUES(6,'2026-12-08T10:00:07.000Z','engineering','ask.pushed','dropped','engineering','{"version":1}');
INSERT INTO events VALUES(7,'2026-12-08T10:00:08.000Z','engineering','ask.pushed','again','engineering','{"version":1}');
INSERT INTO events VALUES(8,'2026-12-08T10:00:09.000Z','owner','ask.answered','open','engineering','{"version":1}');
INSERT INTO events VALUES(9,'2026-12-08T10:00:10.000Z','owner','ask.answered','closed','engineering','{"version":1}');
INSERT INTO events VALUES(10,'2026-12-08T10:00:11.000Z','engineering','ask.closed','closed','engineering','{"version":2}');
INSERT INTO events VALUES(11,'2026-12-08T10:00:12.000Z','engineering','ask.closed','moot','engineering','{"version":2}');
INSERT INTO events VALUES(12,'2026-12-08T10:00:13.000Z','owner','ask.removed','removed','engineering','{"from":"open","version":2}');
INSERT INTO events VALUES(13,'2026-12-08T10:00:14.000Z','engineering','ask.closed','frozen','engineering','{"version":2}');
INSERT INTO events VALUES(14,'2026-12-08T10:00:15.000Z','owner','ask.removed','frozen','engineering','{"from":"closed","version":3}');
INSERT INTO events VALUES(15,'2026-12-08T10:00:16.000Z','engineering','ask.dropped','dropped','engineering','{}');
INSERT INTO events VALUES(16,'2026-12-08T10:00:17.000Z','engineering','ask.dropped','again','engineering','{}');
INSERT INTO events VALUES(17,'2026-12-08T10:00:18.000Z','product','ask.pushed','again','product','{"version":1}');
CREATE TABLE asks(
  id text primary key,
  role text not null,
  status text not null,
  version integer not null,
  doc text not null
);
INSERT INTO asks VALUES('open','engineering','open',1,'{"createdAt":"2026-12-08T09:00:00Z","files":[{"name":"shot","url":"/_blob/8491353ba872b089a378f45665c6088c"}],"options":[{"key":"a","label":"Light"},{"key":"b","label":"Dark"}],"project":{"issue":7,"ratio":0.1},"question":"Which \"style\" ships? \u0000 \\ 🗺 так","recommended":null,"role":"engineering","status":"open","title":"Open and answered"}');
INSERT INTO asks VALUES('closed','engineering','closed',2,'{"closedAt":"2026-12-08T10:00:11.000Z","createdAt":"2026-12-08T09:00:00Z","files":[{"name":"shot","url":"/_blob/921c1ebebf8d0e081a421a6fef26c0a2"}],"options":[{"key":"a","label":"Light"},{"key":"b","label":"Dark"}],"project":{"issue":7,"ratio":0.1},"question":"Which \"style\" ships? \u0000 \\ 🗺 так","recommended":null,"role":"engineering","status":"closed","title":"Closed with an answer"}');
INSERT INTO asks VALUES('moot','engineering','closed',2,'{"closedAt":"2026-12-08T10:00:12.000Z","createdAt":"2026-12-08T09:00:00Z","options":[{"key":"a","label":"Light"},{"key":"b","label":"Dark"}],"project":{"issue":7,"ratio":0.1},"question":"Which \"style\" ships? \u0000 \\ 🗺 так","recommended":null,"role":"engineering","status":"closed","title":"moot"}');
INSERT INTO asks VALUES('removed','engineering','removed',2,'{"createdAt":"2026-12-08T09:00:00Z","options":[{"key":"a","label":"Light"},{"key":"b","label":"Dark"}],"project":{"issue":7,"ratio":0.1},"question":"Which \"style\" ships? \u0000 \\ 🗺 так","recommended":null,"removedAt":"2026-12-08T10:00:13.000Z","removedFrom":"open","role":"engineering","status":"removed","title":"removed"}');
INSERT INTO asks VALUES('frozen','engineering','removed',3,'{"closedAt":"2026-12-08T10:00:14.000Z","createdAt":"2026-12-08T09:00:00Z","options":[{"key":"a","label":"Light"},{"key":"b","label":"Dark"}],"project":{"issue":7,"ratio":0.1},"question":"Which \"style\" ships? \u0000 \\ 🗺 так","recommended":null,"removedAt":"2026-12-08T10:00:15.000Z","removedFrom":"closed","role":"engineering","status":"removed","title":"frozen"}');
INSERT INTO asks VALUES('again','product','open',1,'{"createdAt":"2026-12-08T09:00:00Z","options":[{"key":"a","label":"Light"},{"key":"b","label":"Dark"}],"project":{"issue":7,"ratio":0.1},"question":"Which \"style\" ships? \u0000 \\ 🗺 так","recommended":null,"role":"product","status":"open","title":"A second ask under one id"}');
CREATE TABLE answers(
  id text primary key,
  version integer not null,
  doc text not null
);
INSERT INTO answers VALUES('open',1,'{"at":"2026-12-08T10:00:09.000Z","choice":"a","for":"2026-12-08T09:00:00Z","note":"so said the owner"}');
INSERT INTO answers VALUES('closed',1,'{"at":"2026-12-08T10:00:10.000Z","choice":"b","for":"2026-12-08T09:00:00Z","note":"so said the owner"}');
CREATE TABLE blobs(
  id text primary key,
  content_type text not null,
  size integer not null,
  stored_at text not null
);
INSERT INTO blobs VALUES('8491353ba872b089a378f45665c6088c','image/png',5,'2026-12-08T10:00:00.000Z');
INSERT INTO blobs VALUES('921c1ebebf8d0e081a421a6fef26c0a2','image/png',6,'2026-12-08T10:00:01.000Z');
CREATE INDEX events_subject on events(subject);
pragma user_version = 3;
