-- A board as the last schema-5 build (8641e7d) wrote it, when an ask and an answer still had `project`
-- (ADR-0017): dumped from a real database, never edited. The create statements must stay byte for
-- byte what migrations 1 to 5 leave: an import compares them.
CREATE TABLE events(
  seq integer primary key autoincrement,
  at text not null,
  actor text not null,
  kind text not null,
  subject text,
  role text,
  payload text not null
);
INSERT INTO events VALUES(1,'2026-12-23T10:00:02.000Z','engineering','ask.pushed','open','engineering','{"version":1}');
INSERT INTO events VALUES(2,'2026-12-23T10:00:03.000Z','engineering','ask.pushed','answered','engineering','{"version":1}');
INSERT INTO events VALUES(3,'2026-12-23T10:00:04.000Z','engineering','ask.pushed','later','engineering','{"version":1}');
INSERT INTO events VALUES(4,'2026-12-23T10:00:05.000Z','engineering','ask.pushed','settled','engineering','{"version":1}');
INSERT INTO events VALUES(5,'2026-12-23T10:00:06.000Z','engineering','ask.pushed','reopened','engineering','{"version":1}');
INSERT INTO events VALUES(6,'2026-12-23T10:00:07.000Z','engineering','ask.pushed','withdrawn','engineering','{"version":1}');
INSERT INTO events VALUES(7,'2026-12-23T10:00:08.000Z','engineering','ask.pushed','removed','engineering','{"version":1}');
INSERT INTO events VALUES(8,'2026-12-23T10:00:09.000Z','engineering','draft.pushed','draft','engineering','{"version":1}');
INSERT INTO events VALUES(9,'2026-12-23T10:00:10.000Z','engineering','ask.pushed','plain','engineering','{"version":1}');
INSERT INTO events VALUES(10,'2026-12-23T10:00:11.000Z','owner','ask.answered','answered','engineering','{"auth":"owner-key","version":1}');
INSERT INTO events VALUES(11,'2026-12-23T10:00:12.000Z','owner','ask.answered','later','engineering','{"auth":"owner-key","version":1}');
INSERT INTO events VALUES(12,'2026-12-23T10:00:13.000Z','owner','ask.answered','settled','engineering','{"auth":"owner-key","version":1}');
INSERT INTO events VALUES(13,'2026-12-23T10:00:14.000Z','engineering','ask.settled','settled','engineering','{"answer":1,"version":2}');
INSERT INTO events VALUES(14,'2026-12-23T10:00:15.000Z','owner','ask.answered','reopened','engineering','{"auth":"owner-key","version":1}');
INSERT INTO events VALUES(15,'2026-12-23T10:00:16.000Z','engineering','ask.settled','reopened','engineering','{"answer":1,"version":2}');
INSERT INTO events VALUES(16,'2026-12-23T10:00:17.000Z','owner','ask.reopened','reopened','engineering','{"version":3}');
INSERT INTO events VALUES(17,'2026-12-23T10:00:18.000Z','engineering','ask.withdrawn','withdrawn','engineering','{"version":2}');
INSERT INTO events VALUES(18,'2026-12-23T10:00:19.000Z','owner','ask.removed','removed','engineering','{"version":2}');
INSERT INTO events VALUES(19,'2026-12-23T10:00:20.000Z','owner','ask.answered','plain','engineering','{"auth":"owner-key","version":1}');
CREATE TABLE asks(
  id text primary key,
  role text not null,
  status text not null,
  version integer not null,
  doc text not null
);
INSERT INTO asks VALUES('open','engineering','open',1,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"project":{"beds":7,"data":{"project":1},"map":"/_blob/20c26b8524df19b6022bfeffea1b42e3","none":null,"ratio":0.1,"text":"\u0000 \\ \"так\" 🗺","whole":2.0},"question":"Which bulbs go in?","role":"engineering","status":"open","title":"Spring beds"}');
INSERT INTO asks VALUES('answered','engineering','open',1,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"project":{"beds":7,"data":{"project":1},"map":"/_blob/20c26b8524df19b6022bfeffea1b42e3","none":null,"ratio":0.1,"text":"\u0000 \\ \"так\" 🗺","whole":2.0},"question":"Which bulbs go in?","role":"engineering","status":"open","title":"Spring beds"}');
INSERT INTO asks VALUES('later','engineering','open',1,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"project":{"beds":7,"data":{"project":1},"map":"/_blob/20c26b8524df19b6022bfeffea1b42e3","none":null,"ratio":0.1,"text":"\u0000 \\ \"так\" 🗺","whole":2.0},"question":"Which bulbs go in?","role":"engineering","status":"open","title":"Spring beds"}');
INSERT INTO asks VALUES('settled','engineering','settled',2,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"project":{"beds":7,"data":{"project":1},"map":"/_blob/20c26b8524df19b6022bfeffea1b42e3","none":null,"ratio":0.1,"text":"\u0000 \\ \"так\" 🗺","whole":2.0},"question":"Which bulbs go in?","role":"engineering","settledAt":"2026-12-23T10:00:14.000Z","status":"settled","title":"Spring beds"}');
INSERT INTO asks VALUES('reopened','engineering','open',3,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"project":{"beds":7,"data":{"project":1},"map":"/_blob/20c26b8524df19b6022bfeffea1b42e3","none":null,"ratio":0.1,"text":"\u0000 \\ \"так\" 🗺","whole":2.0},"question":"Which bulbs go in?","role":"engineering","status":"open","title":"Spring beds"}');
INSERT INTO asks VALUES('withdrawn','engineering','withdrawn',2,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"project":{"beds":7,"data":{"project":1},"map":"/_blob/20c26b8524df19b6022bfeffea1b42e3","none":null,"ratio":0.1,"text":"\u0000 \\ \"так\" 🗺","whole":2.0},"question":"Which bulbs go in?","role":"engineering","status":"withdrawn","title":"Spring beds","withdrawReason":"moot","withdrawnAt":"2026-12-23T10:00:18.000Z"}');
INSERT INTO asks VALUES('removed','engineering','removed',2,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"project":{"beds":7,"data":{"project":1},"map":"/_blob/20c26b8524df19b6022bfeffea1b42e3","none":null,"ratio":0.1,"text":"\u0000 \\ \"так\" 🗺","whole":2.0},"question":"Which bulbs go in?","removedAt":"2026-12-23T10:00:19.000Z","role":"engineering","status":"removed","title":"Spring beds"}');
INSERT INTO asks VALUES('draft','engineering','draft',1,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"project":{"beds":7,"data":{"project":1},"map":"/_blob/20c26b8524df19b6022bfeffea1b42e3","none":null,"ratio":0.1,"text":"\u0000 \\ \"так\" 🗺","whole":2.0},"question":"Which bulbs go in?","role":"engineering","status":"draft","title":"Spring beds"}');
INSERT INTO asks VALUES('plain','engineering','open',1,'{"createdAt":"2026-12-23T09:00:00Z","files":[{"name":"The garden","url":"/_blob/5a537d2c4eeec46ea2cb9d937f870336"}],"options":[{"key":"a","label":"Tulips"},{"key":"b","label":"Daffodils"}],"question":"Which bulbs go in?","refs":{"project":"garden"},"role":"engineering","status":"open","title":"Spring beds"}');
CREATE TABLE answers(
  id text primary key,
  version integer not null,
  doc text not null
);
INSERT INTO answers VALUES('answered',1,'{"askVersion":1,"at":"2026-12-23T10:00:11.000Z","auth":"owner-key","choice":null,"for":"2026-12-23T09:00:00Z","note":"","project":{"marks":{"m1":{"choice":"a","note":"too близько"}},"project":2}}');
INSERT INTO answers VALUES('later',1,'{"askVersion":1,"at":"2026-12-23T10:00:12.000Z","auth":"owner-key","choice":"later","for":"2026-12-23T09:00:00Z","note":"","project":{"marks":{"m1":{"choice":"a","note":"too близько"}},"project":2}}');
INSERT INTO answers VALUES('settled',1,'{"askVersion":1,"at":"2026-12-23T10:00:13.000Z","auth":"owner-key","choice":"a","for":"2026-12-23T09:00:00Z","note":"","project":{"marks":{"m1":{"choice":"a","note":"too близько"}},"project":2},"record":"docs/12.md"}');
INSERT INTO answers VALUES('reopened',1,'{"askVersion":1,"at":"2026-12-23T10:00:15.000Z","auth":"owner-key","choice":"b","for":"2026-12-23T09:00:00Z","note":"","project":{"marks":{"m1":{"choice":"a","note":"too близько"}},"project":2},"reopened":true}');
INSERT INTO answers VALUES('plain',1,'{"askVersion":1,"at":"2026-12-23T10:00:20.000Z","auth":"owner-key","choice":"a","for":"2026-12-23T09:00:00Z","note":""}');
CREATE TABLE blobs(
  id text primary key,
  content_type text not null,
  size integer not null,
  stored_at text not null
);
INSERT INTO blobs VALUES('5a537d2c4eeec46ea2cb9d937f870336','image/png',4,'2026-12-23T10:00:00.000Z');
INSERT INTO blobs VALUES('20c26b8524df19b6022bfeffea1b42e3','image/png',3,'2026-12-23T10:00:01.000Z');
CREATE INDEX events_subject on events(subject);
pragma user_version = 5;
