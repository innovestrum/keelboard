"use strict";

// What the page tells the owner by itself: a sign-in they haven't seen, and backups that have stopped.

const TRIED_AGAIN = "The board tries again every hour, and at once after a restart. With Docker: `docker restart keelboard`.";
/** Why no backup can be made and what to do about it, by the board's `why`. Commands stand in backticks. */
const BACKUPS = {
  missing: ["The backup folder isn't there.", "With Docker, the container was started without it: replace the container with one that has the folder's `-v` line, as in \"Back up and restore\" in the README. Without Docker, make the folder, or connect the disk it is on. The board tries again every hour."],
  notWritable: ["The board can't write to the backup folder.", `With Docker on Linux, give your folder to the board: \`sudo chown 10001 ~/keelboard-backups\`. Otherwise check that neither the folder nor its disk is read-only. ${TRIED_AGAIN}`],
  full: ["The disk with the backup folder is full.", `Make some room there. ${TRIED_AGAIN}`],
  stuck: ["One has been running for over two hours.", "Check that the disk it goes to still answers, then restart the board. With Docker: `docker restart keelboard`."],
  failed: ["The board couldn't make one.", `The board's log says why. With Docker: \`docker logs keelboard\`. ${TRIED_AGAIN}`],
};
/** The default place, which the owner never chose. */
const OWN_DISK = {
  notWritable: ["The board can't write to `backups` in its data directory.", `With Docker, give it back to the board: \`docker exec -u 0 keelboard chown -R 10001 /data/backups\`. Otherwise check that neither it nor its disk is read-only. ${TRIED_AGAIN}`],
  full: ["The board's own disk is full.", `Make some room there, or the board soon can't save your answers either. The README says under "Back up and restore" how to keep the backups in a folder of your computer. ${TRIED_AGAIN}`],
};
/** How many sign-ins the board had when this page last read it. */
let signInsMade = null;

// ---- a sign-in the owner hasn't seen ----

function showNews({ made, unseen, lastMade }) {
  const news = byId("news");
  const isNew = unseen > 0 && (news.hidden || made > signInsMade);
  signInsMade = made;
  const text = unseen > 1
    ? `${unseen} new sign-ins on other browsers, the last one ${ago(lastMade)}`
    : `New sign-in on another browser, ${ago(lastMade)}`;
  if (!unseen && news.contains(document.activeElement)) byId("name").focus();
  inPlace(() => {
    if (byId("news-title").textContent !== text) byId("news-title").textContent = text;
    news.hidden = !unseen;
  });
  showNewsBar();
  if (unseen) document.title = `New sign-in · ${document.title}`;
  if (isNew) byId("alarm").textContent = `${text}. What to do is at the top of the page.`;
}

/** Points to the notice while that is scrolled out of view. */
function showNewsBar() {
  const { top, bottom } = byId("news").getBoundingClientRect();
  const inView = bottom > 60 && top < innerHeight - 60;
  byId("news-bar").hidden = byId("news").hidden || inView;
}

/** Says which sign-ins the owner has seen: one that came in since then stays to be told of. */
async function seen() {
  const problem = byId("news-problem");
  problem.textContent = "";
  const { status, data } = await request("sign-ins/seen", SEND_LIMIT, post({ made: signInsMade })).catch(() => ({}));
  if (status === 204) readAgain();
  else if (signIn) problem.textContent = `Not saved. ${whyNotSignedIn(status, data?.code)}`;
}

// ---- backups that have stopped ----

/** What the notice was made from; empty while there is none. */
let backupsShown = "";

/** Silent while they work. A board that has just started doesn't know yet: what the page says then stays. */
function showBackups(health) {
  if (!health || health.state === "unknown") return;
  const stopped = health.state === "stopped";
  const shown = stopped ? JSON.stringify(health) : "";
  if (shown === backupsShown) return;
  backupsShown = shown;
  const { title, what, todo } = stopped ? backupWords(health) : { title: "", what: "", todo: "" };
  inPlace(() => {
    byId("backups-title").textContent = title;
    byId("backups-what").replaceChildren(...withCommands(what));
    byId("backups-do").replaceChildren(...withCommands(todo));
    byId("backups").hidden = !stopped;
  });
  byId("backups-spoken").textContent = stopped ? `${title}. What to do is at the top of the page.` : "";
}

function backupWords({ why, newestDamaged, ownDisk, lastGood }) {
  const words = ownDisk && Object.hasOwn(OWN_DISK, why) ? OWN_DISK : BACKUPS;
  const [cause, todo] = Object.hasOwn(words, why) ? words[why] : BACKUPS.failed;
  return {
    title: newestDamaged ? "The newest backup can't be restored" : "Backups have stopped",
    what: [newestDamaged && "No new one could be made.", cause, lastGoodBackup(lastGood)].filter(Boolean).join(" "),
    todo: `${todo} This notice goes away when a backup has worked.`,
  };
}

function lastGoodBackup(last) {
  if (last === "none") return "There is no good backup of this board.";
  // `"unknown"` is a string, and every string has a method `at`.
  if (typeof last?.at !== "string") return "The board can't tell when the last good backup was made.";
  const at = new Date(last.at).toLocaleString("en-GB", { dateStyle: "long", timeStyle: "short" });
  return `The last good backup is from ${at}. Nothing newer is backed up.`;
}

const withCommands = (text) => text.split("`").map((part, i) => (i % 2 ? el("code", { textContent: part }) : part));

byId("news-seen").addEventListener("click", seen);
byId("news-sign-out").addEventListener("click", () => signOut(true, byId("news-problem")));
byId("news-bar").addEventListener("click", () => {
  byId("news").scrollIntoView({ block: "center" });
  byId("news-title").focus({ preventScroll: true });
});
new IntersectionObserver(showNewsBar, { threshold: [0, 0.25, 0.5, 0.75] }).observe(byId("news"));
