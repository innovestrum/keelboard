CREATE TABLE events(
  seq integer primary key autoincrement,
  at text not null,
  actor text not null,
  kind text not null,
  subject text,
  role text,
  payload text not null
);
INSERT INTO events VALUES(1,'2026-12-26T23:20:08.844Z','garden-shop:sales','project.named',NULL,NULL,'{"project":"garden-shop"}');
INSERT INTO events VALUES(2,'2026-12-26T23:20:08.845Z','idle:sales','project.named',NULL,NULL,'{"project":"idle"}');
INSERT INTO events VALUES(3,'2026-12-26T23:20:08.846Z','engineering','template.saved',NULL,NULL,'{"template":"seats","version":1}');
INSERT INTO events VALUES(4,'2026-12-26T23:20:08.854Z','engineering','ask.pushed','q','engineering','{"template":{"name":"seats","version":1},"version":1}');
INSERT INTO events VALUES(5,'2026-12-26T23:20:08.856Z','garden-shop:sales','ask.pushed','garden-shop:q','garden-shop:sales','{"template":{"name":"seats","version":1},"version":1}');
INSERT INTO events VALUES(6,'2026-12-26T23:20:08.857Z','owner','ask.answered','garden-shop:q','garden-shop:sales','{"auth":"local","version":1,"via":{"kind":"page"}}');
INSERT INTO events VALUES(7,'2026-12-26T23:20:08.858Z','garden-shop:sales','template.saved',NULL,NULL,'{"template":"seats","version":2}');
INSERT INTO events VALUES(8,'2026-12-26T23:20:08.858Z','engineering','template.saved',NULL,NULL,'{"template":"table","version":1}');
INSERT INTO events VALUES(9,'2026-12-26T23:20:08.859Z','engineering','ask.pushed','sums','engineering','{"template":{"name":"table","version":1},"version":1}');
INSERT INTO events VALUES(10,'2026-12-26T23:20:08.860Z','engineering','template.saved',NULL,NULL,'{"template":"gone","version":1}');
INSERT INTO events VALUES(11,'2026-12-26T23:20:08.861Z','engineering','template.removed',NULL,NULL,'{"template":"gone","version":1}');
CREATE TABLE asks(
  id text primary key,
  role text not null,
  status text not null,
  version integer not null,
  doc text not null
, session text, no_role integer not null default 0, who text);
INSERT INTO asks VALUES('q','engineering','open',1,'{"createdAt":"2026-12-26T09:00:00Z","data":{"rows":[]},"options":[{"key":"a","label":"One"},{"key":"b","label":"Two"}],"question":"Which row?","role":"engineering","status":"open","template":"seats","templateVersion":1,"title":"Seats"}',NULL,0,NULL);
INSERT INTO asks VALUES('garden-shop:q','garden-shop:sales','open',1,'{"createdAt":"2026-12-26T09:00:00Z","data":{"rows":[]},"options":[{"key":"a","label":"One"},{"key":"b","label":"Two"}],"question":"Which row?","role":"sales","status":"open","template":"seats","templateVersion":1,"title":"Seats"}',NULL,0,NULL);
INSERT INTO asks VALUES('sums','engineering','open',1,'{"createdAt":"2026-12-26T09:00:00Z","data":{"rows":[]},"options":[{"key":"a","label":"One"},{"key":"b","label":"Two"}],"question":"Which row?","role":"engineering","status":"open","template":"table","templateVersion":1,"title":"Seats"}',NULL,0,NULL);
CREATE TABLE answers(
  id text primary key,
  version integer not null,
  doc text not null
);
INSERT INTO answers VALUES('garden-shop:q',1,'{"askVersion":1,"at":"2026-12-26T23:20:08.857Z","auth":"local","choice":"a","for":"2026-12-26T09:00:00Z","note":"","template":{"name":"seats","version":1},"via":{"kind":"page"},"words":"Row 1."}');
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
INSERT INTO templates VALUES('seats',1,0,unistr('<title>First</title><meta name="keelboard" content="1">\u000a<script type="application/json" id="example">{"rows":[]}</script>\u000a<p>First</p>\u000a'));
INSERT INTO templates VALUES('seats',2,1,unistr('<title>Second</title><meta name="keelboard" content="1">\u000a<script type="application/json" id="example">{"rows":[]}</script>\u000a<p>Second</p>\u000a'));
INSERT INTO templates VALUES('table',1,1,unistr('<title>Our table</title><meta name="keelboard" content="1">\u000a<script type="application/json" id="example">{"rows":[]}</script>\u000a<p>Our table</p>\u000a'));
CREATE TABLE projects(
  key text primary key,
  seen integer not null,
  letters text not null,
  name text,
  ref_links text not null default '{}'
);
INSERT INTO projects VALUES('cafe',0,'CA',NULL,'{}');
INSERT INTO projects VALUES('garden-shop',1,'GS','Garden Shop','{}');
INSERT INTO projects VALUES('idle',2,'ID','Idle','{}');
PRAGMA writable_schema=ON;
CREATE INDEX events_subject on events(subject);
CREATE UNIQUE INDEX templates_current on templates(name) where is_current;
PRAGMA writable_schema=OFF;
PRAGMA user_version = 10;
