-- A board as the last schema-2 build (02187b0) wrote it, before the ask format of ADR-0008: dumped
-- from a real database, never edited. The create statements must stay byte for byte what migrations
-- 1 and 2 say: an import compares them.
CREATE TABLE events(
  seq integer primary key autoincrement,
  at text not null,
  actor text not null,
  kind text not null,
  subject text,
  coordinator text,
  payload text not null
);
INSERT INTO events VALUES(1,'2026-12-08T10:00:05.000Z','engineering','ask.pushed','q7-2','engineering','{"version":1}');
INSERT INTO events VALUES(2,'2026-12-08T10:00:06.000Z','product','ask.pushed','q7-1','product','{"version":1}');
INSERT INTO events VALUES(3,'2026-12-08T10:00:07.000Z','engineering','ask.pushed','q8-1','engineering','{"version":1}');
INSERT INTO events VALUES(4,'2026-12-08T10:00:08.000Z','engineering','ask.pushed','q8-2','engineering','{"version":1}');
INSERT INTO events VALUES(5,'2026-12-08T10:00:09.000Z','engineering','ask.pushed','q8-3','engineering','{"version":1}');
INSERT INTO events VALUES(6,'2026-12-08T10:00:10.000Z','owner','ask.answered','q7-2','engineering','{"version":1}');
INSERT INTO events VALUES(7,'2026-12-08T10:00:11.000Z','owner','ask.answered','q7-2','engineering','{"version":2}');
INSERT INTO events VALUES(8,'2026-12-08T10:00:12.000Z','owner','ask.answered','q7-1','product','{"version":1}');
INSERT INTO events VALUES(9,'2026-12-08T10:00:13.000Z','owner','ask.answered','q8-1','engineering','{"version":1}');
INSERT INTO events VALUES(10,'2026-12-08T10:00:14.000Z','owner','answers.submitted',NULL,NULL,'{"engineering":["q7-2","q8-1"],"product":["q7-1"]}');
INSERT INTO events VALUES(11,'2026-12-08T10:00:15.000Z','engineering','ask.closed','q8-1','engineering','{"version":2}');
INSERT INTO events VALUES(12,'2026-12-08T10:00:16.000Z','owner','ask.removed','q8-2','engineering','{"from":"open","version":2}');
INSERT INTO events VALUES(13,'2026-12-08T10:00:17.000Z','engineering','ask.dropped','q8-3','engineering','{}');
CREATE TABLE asks(
  id text primary key,
  coordinator text not null,
  issue integer not null,
  n integer not null,
  status text not null,
  version integer not null,
  doc text not null
);
INSERT INTO asks VALUES('q7-2','engineering',7,2,'open',1,'{"ask":"Which \"style\" ships? \u0000 \\ 🗺 так","audio":[{"after":"/_blob/6251e9b54cddae1582542279c162b99a","before":null,"listen":"the start","name":"horn"}],"context":["Two styles are ready."],"coordinator":"engineering","createdAt":"2026-12-08T09:00:00Z","from":"issue-implementer","images":[{"after":"/_blob/192a986f9cd85b45b75c5859d4fe291d","before":"/_blob/1e488061479154ab9d5affb75a507c65","look":"top left","name":"shot"}],"issue":7,"maps":[{"basemap":"/_blob/dc0149c5bd6092d459e2f85afb10d5c7","height":480,"marks":[{"id":"m1","kind":"brake","label":"Hard brake","t":3,"x":1,"y":2}],"name":"drive","t0":"2026-12-01T08:00:00+02:00","tracks":[{"name":"car","points":[[0,1.5,2.25,null,-0.125]]}],"width":640}],"options":[{"detail":"One day.","key":"a","label":"Light"},{"key":"b","label":"Dark"}],"pr":12,"recommended":"a","status":"open","title":"Pick the map style"}');
INSERT INTO asks VALUES('q7-1','product',7,1,'open',1,'{"ask":"Which name?","coordinator":"product","createdAt":"2026-12-08T09:30:00Z","issue":7,"pr":null,"recommended":null,"status":"open","title":"Name it"}');
INSERT INTO asks VALUES('q8-1','engineering',8,1,'closed',2,'{"ask":"Which?","closedAt":"2026-12-08T10:00:15.000Z","coordinator":"engineering","createdAt":"2026-12-08T09:00:00Z","issue":8,"options":[{"detail":"One day.","key":"a","label":"Light"},{"key":"b","label":"Dark"}],"status":"closed","title":"Close me"}');
INSERT INTO asks VALUES('q8-2','engineering',8,2,'removed',2,'{"ask":"Which?","coordinator":"engineering","createdAt":"2026-12-08T09:00:00Z","issue":8,"options":[{"detail":"One day.","key":"a","label":"Light"},{"key":"b","label":"Dark"}],"removedAt":"2026-12-08T10:00:16.000Z","removedFrom":"open","status":"removed","title":"Remove me"}');
CREATE TABLE answers(
  id text primary key,
  version integer not null,
  doc text not null
);
INSERT INTO answers VALUES('q7-2',2,'{"at":"2026-12-08T10:00:11.000Z","choice":"b","for":"2026-12-08T09:00:00Z","marks":{"m1":{"choice":"a","note":"too hard"}},"note":"so said the owner"}');
INSERT INTO answers VALUES('q7-1',1,'{"at":"2026-12-08T10:00:12.000Z","choice":null,"for":"2026-12-08T09:30:00Z","note":"neither"}');
INSERT INTO answers VALUES('q8-1',1,'{"at":"2026-12-08T10:00:13.000Z","choice":"a","for":"2026-12-08T09:00:00Z","note":""}');
CREATE TABLE blobs(
  id text primary key,
  content_type text not null,
  size integer not null,
  stored_at text not null
);
INSERT INTO blobs VALUES('1e488061479154ab9d5affb75a507c65','image/png',6,'2026-12-08T10:00:00.000Z');
INSERT INTO blobs VALUES('192a986f9cd85b45b75c5859d4fe291d','image/png',5,'2026-12-08T10:00:01.000Z');
INSERT INTO blobs VALUES('6251e9b54cddae1582542279c162b99a','audio/webm',5,'2026-12-08T10:00:02.000Z');
INSERT INTO blobs VALUES('dc0149c5bd6092d459e2f85afb10d5c7','image/jpeg',3,'2026-12-08T10:00:03.000Z');
INSERT INTO blobs VALUES('7151c8869fd1c584dd8d5bc5a6d387ae','image/png',5,'2026-12-08T10:00:04.000Z');
CREATE INDEX events_subject on events(subject);
CREATE INDEX asks_issue on asks(issue);
pragma user_version = 2;
