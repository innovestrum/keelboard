//! Which project a folder belongs to, and how that one is on the board (ADR-0025). Everything about it is written
//! down in `~/.keelboard`: nothing in the folder itself can say whose asks it reads.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::{
    at, make, nearest, project_folder, read_all, root, turn, write, ConnectError, Project, Record,
};
use crate::client::text::shown;
use crate::config::{
    check_member, home_folder, switch, Settings, PROJECT_DIR, PROJECT_NAME, REF_LINKS, WAKE,
};
use crate::model::ProjectKey;

/// Beside `board.json`, which is about a board of the project's own.
const MEMBER: &str = "project.json";
const MAX_KEY: usize = 32;
/// The project of clients that run in no project's folder, such as a desktop app. The page calls it by this name.
const OTHER_APPS: &str = "Other apps";

/// How keelboard is in a folder.
#[derive(Debug)]
pub enum Place {
    /// With a board that `keelboard connect` gave its project.
    Own(Project),
    /// On the one board of this computer.
    Member(Member),
    /// Not at all: the owner has said so.
    LeftOut,
    /// Not known yet. This would be the folder of its project.
    New(PathBuf),
    /// Not at all: this is no project, but the home folder, `/` or a temporary one.
    Nowhere,
}

/// A project on the one board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    key: ProjectKey,
    /// In `~/.keelboard`, named after the key.
    dir: PathBuf,
    record: Record,
}

/// How keelboard is in `folder`. Changes nothing.
pub fn place(folder: &Path) -> Place {
    let (Some(home), Ok(folder)) = (home_folder(), fs::canonicalize(folder)) else {
        return Place::Nowhere;
    };
    let home = fs::canonicalize(&home).unwrap_or(home);
    match place_alone(&folder, &home) {
        Place::Member(member) => match whole_of(&root(&home), &member) {
            // Its folder may be gone by now, and it goes on without.
            Some(whole) => place_alone(whole.folder(), &home),
            None => Place::Member(member),
        },
        alone => alone,
    }
}

/// The project that `member` is a part of. Never one that is a part itself, see [`join_with`].
fn whole_of(root: &Path, member: &Member) -> Option<Member> {
    let key = member.record.part_of.as_deref()?;
    let mut known = members(root).0.into_iter();
    known.find(|whole| whole.key.as_str() == key && whole.record.part_of.is_none())
}

/// The same for the folder by itself, whatever it is a part of.
fn place_alone(folder: &Path, home: &Path) -> Place {
    let folder = project_folder(folder);
    let root = root(home);
    let (boards, broken) = super::all(&root);
    let (members, unread) = members(&root);
    for path in broken.iter().chain(&unread) {
        eprintln!("keelboard: {} can't be read", shown(path));
    }
    let own = nearest(&folder, boards, |board| &board.record);
    let member = nearest(&folder, members, |member| &member.record);
    let depth = |record: &Record| record.project.components().count();
    let (own_at, member_at) = (
        own.as_ref().map(|own| depth(&own.record)),
        member.as_ref().map(|member| depth(&member.record)),
    );
    match (own, member) {
        (Some(own), _) if own_at >= member_at && !own.record.off => Place::Own(own),
        // Left out as a whole, with all that is in it. One that is on the board since is a member.
        (Some(_), _) if own_at > member_at => Place::LeftOut,
        (_, Some(member)) if member.record.off => Place::LeftOut,
        // Somebody has opened a folder that holds several projects, and it isn't one of them for that.
        (_, Some(member)) => match repository(&folder, member.folder()) {
            Some(inside) => Place::New(inside),
            None => Place::Member(member),
        },
        _ => new_place(folder, home),
    }
}

fn new_place(folder: PathBuf, home: &Path) -> Place {
    let folder = match folder.starts_with(home) {
        true => repository(&folder, home).unwrap_or(folder),
        false => repository(&folder, Path::new("/")).unwrap_or(folder),
    };
    // Whatever is in the home folder would be this project too.
    match home.starts_with(&folder) || is_temporary(&folder, home) {
        true => Place::Nowhere,
        false => Place::New(folder),
    }
}

/// The top of the git repository that `folder` is in, if it lies below `above`. That there is a `.git` is all that
/// is looked at: what is in it can come with a download, and name any other repository.
fn repository(folder: &Path, above: &Path) -> Option<PathBuf> {
    let mut within = folder.ancestors().take_while(|folder| *folder != above);
    let top = within.find(|folder| folder.join(".git").exists());
    top.map(Path::to_owned)
}

/// Nobody comes back to what is in there. A home folder that is itself in one is somebody's trial.
fn is_temporary(folder: &Path, home: &Path) -> bool {
    let known = [env::temp_dir(), "/tmp".into(), "/var/tmp".into()];
    let mut known = known.into_iter().flat_map(fs::canonicalize);
    known.any(|temporary| folder.starts_with(&temporary) && !home.starts_with(&temporary))
}

fn members(root: &Path) -> (Vec<Member>, Vec<PathBuf>) {
    let (read, broken) = read_all(root, MEMBER);
    let known = read.into_iter().filter_map(|(dir, record)| {
        let key = ProjectKey::new(dir.file_name()?.to_str()?).ok()?;
        Some(Member { key, dir, record })
    });
    (known.collect(), broken)
}

/// Puts the project of `folder` on the one board, whatever it was before, with these changes to its settings. One
/// without a value is taken out. A board of its own is stopped, and what it holds stays.
pub fn join(
    folder: &Path,
    changes: &BTreeMap<String, Option<String>>,
) -> Result<Member, ConnectError> {
    let root = make_root()?;
    let _turn = turn(&root)?;
    let here = place(folder);
    let mut new = match &here {
        Place::Member(member) => member.clone(),
        Place::New(folder) => member_at(&root, folder.clone())?,
        Place::Own(project) => member_at(&root, project.folder().to_owned())?,
        Place::LeftOut | Place::Nowhere => member_at(&root, left_out(&root, folder)?)?,
    };
    new.record.off = false;
    for (name, value) in changes {
        match value {
            Some(value) => new.record.settings.insert(name.clone(), value.clone()),
            None => new.record.settings.remove(name),
        };
    }
    check_member(&new.record.settings)?;
    if let Place::Own(project) = here {
        project.disconnect()?;
    }
    new.write()?;
    Ok(new)
}

/// What a folder was before it became a part of another project, if anything was known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Was {
    New,
    /// On the one board. What it has asked stays there under its name.
    Member,
    /// A part of another project already, of this name. What it has asked as that stays there.
    Part(String),
    /// With a board of its own, which keeps what is on it. One that is started from here is stopped.
    Own,
}

/// Makes `folder` one project with the one in `other`: its sessions ask under that project's name and rule. Returns
/// that one, and the part with what it was until now.
pub fn join_with(folder: &Path, other: &Path) -> Result<(Member, Member, Was), ConnectError> {
    let root = make_root()?;
    let _turn = turn(&root)?;
    let whole = match place(other) {
        Place::Member(member) => member,
        Place::New(folder) => member_at(&root, folder)?,
        Place::Own(project) => member_at(&root, project.folder().to_owned())?,
        Place::LeftOut | Place::Nowhere => return Err(ConnectError::NoWhole(shown(other))),
    };
    let here = alone(folder)?;
    let folder = match &here {
        Place::Member(member) => member.folder().to_owned(),
        Place::New(folder) => folder.clone(),
        Place::Own(project) => project.folder().to_owned(),
        Place::LeftOut | Place::Nowhere => known_above(&root, folder)?.project,
    };
    if folder == whole.folder() {
        return Err(ConnectError::OneProject(whole.name()));
    }
    // First, or two new folders of one name would get one key.
    whole.write()?;
    let mut part = member_at(&root, folder)?;
    if part.record.part_of.as_deref() == Some(whole.key.as_str()) {
        return Err(ConnectError::OneProject(whole.name()));
    }
    let was = match here {
        Place::Own(project) => {
            project.disconnect()?;
            Was::Own
        }
        _ => match whole_of(&root, &part) {
            Some(before) => Was::Part(before.name()),
            None if part.is_written() => Was::Member,
            None => Was::New,
        },
    };
    // Whatever was a part of this one goes along, so that no part has parts.
    for mut follower in members(&root).0 {
        if follower.record.part_of.as_deref() == Some(part.key.as_str()) {
            follower.record.part_of = Some(whole.key.to_string());
            follower.write()?;
        }
    }
    part.record.part_of = Some(whole.key.to_string());
    part.record.off = false;
    part.write()?;
    Ok((whole, part, was))
}

/// Makes `folder` a project of its own again, with all that it has asked before.
pub fn part(folder: &Path) -> Result<Member, ConnectError> {
    let root = make_root()?;
    let _turn = turn(&root)?;
    match alone(folder)? {
        Place::Member(mut member) if member.record.part_of.is_some() => {
            member.record.part_of = None;
            member.write()?;
            Ok(member)
        }
        _ => Err(ConnectError::NoPart(shown(folder))),
    }
}

fn alone(folder: &Path) -> Result<Place, ConnectError> {
    let home = home_folder().ok_or(ConnectError::NoHome)?;
    let home = fs::canonicalize(&home).map_err(at(&home))?;
    let folder = fs::canonicalize(folder).map_err(at(folder))?;
    Ok(place_alone(&folder, &home))
}

/// Writes down a project that nobody has said anything about yet, and says how keelboard is in it now.
pub(crate) fn enter(folder: &Path) -> Result<Place, ConnectError> {
    let root = make_root()?;
    let _turn = turn(&root)?;
    // Another session may have been faster.
    if let Place::New(folder) = place(folder) {
        member_at(&root, folder)?.write()?;
    }
    Ok(place(folder))
}

/// The folder of the project for all clients that run in none. It is in `~/.keelboard` and like any other, so it can be
/// left out or have a rule too.
pub(crate) fn other_apps() -> Result<PathBuf, ConnectError> {
    let folder = make_root()?.join(OTHER_APPS);
    make(&folder)?;
    Ok(folder)
}

/// The project that `folder` would be, for somebody who only looks. Another one may be faster and get the key.
pub(crate) fn would_be(folder: PathBuf) -> Result<Member, ConnectError> {
    let home = home_folder().ok_or(ConnectError::NoHome)?;
    member_at(&root(&fs::canonicalize(&home).map_err(at(&home))?), folder)
}

/// The folder of the project that `folder` belongs to, whatever is known of it.
pub(super) fn folder_of(root: &Path, folder: &Path) -> Result<PathBuf, ConnectError> {
    let given = project_folder(&fs::canonicalize(folder).map_err(at(folder))?);
    Ok(match place(folder) {
        Place::Own(project) => project.record.project,
        Place::Member(member) => member.record.project,
        Place::New(folder) => folder,
        Place::LeftOut | Place::Nowhere => left_out(root, folder).unwrap_or(given),
    })
}

/// Where in `~/.keelboard` the project in `folder` has its place, or would have it.
pub(super) fn dir_of(root: &Path, folder: &Path) -> Result<PathBuf, ConnectError> {
    Ok(member_at(root, folder.to_owned())?.dir)
}

/// The folder of the project that was left out, and that `folder` belongs to. Refused if there is none, and it is no
/// project.
fn left_out(root: &Path, folder: &Path) -> Result<PathBuf, ConnectError> {
    let record = known_above(root, folder)?;
    let known = members(root).0.into_iter();
    let member = known.into_iter().find(|member| member.record == record);
    let whole = member.and_then(|member| whole_of(root, &member));
    Ok(whole.map_or(record, |whole| whole.record).project)
}

/// The nearest folder that something is written down about, as it is written.
fn known_above(root: &Path, folder: &Path) -> Result<Record, ConnectError> {
    let folder = project_folder(&fs::canonicalize(folder).map_err(at(folder))?);
    let boards = super::all(root).0.into_iter().map(|board| board.record);
    let members = members(root).0.into_iter().map(|member| member.record);
    let known = nearest(&folder, boards.chain(members).collect(), |record| record);
    known.ok_or_else(|| ConnectError::NoProject(shown(&folder)))
}

/// The project in `folder` as it is written down, or as it would be.
fn member_at(root: &Path, folder: PathBuf) -> Result<Member, ConnectError> {
    let (known, unread) = members(root);
    if let Some(known) = known.into_iter().find(|member| member.folder() == folder) {
        return Ok(known);
    }
    let (boards, broken) = super::all(root);
    // It could be this very project, and one that was left out.
    if let Some(path) = unread.iter().chain(&broken).next() {
        return Err(ConnectError::Broken(shown(path)));
    }
    let own = boards
        .into_iter()
        .filter(|board| board.record.project == folder);
    let dir = own.map(|board| board.dir).next();
    let (key, dir) = match dir.and_then(|dir| Some((key_of(&dir)?, dir))) {
        Some(known) => known,
        None => free_key(root, &folder),
    };
    let record = Record::new(folder);
    Ok(Member { key, dir, record })
}

fn key_of(dir: &Path) -> Option<ProjectKey> {
    ProjectKey::new(dir.file_name()?.to_str()?).ok()
}

/// `shop`, or for another folder of that name `shop-2`.
fn free_key(root: &Path, folder: &Path) -> (ProjectKey, PathBuf) {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let name = ProjectKey::of_name(&name).to_string();
    let numbered = (2..).map(|n| {
        let number = format!("-{n}");
        let short = &name[..name.len().min(MAX_KEY - number.len())];
        format!("{}{number}", short.trim_end_matches('-'))
    });
    let mut names = std::iter::once(name.clone()).chain(numbered);
    let free = names.find(|name| !root.join(name).exists());
    let free = free.expect("there is always another number");
    let dir = root.join(&free);
    let key = ProjectKey::new(free).expect("a slug with a number is well-formed");
    (key, dir)
}

/// From now on keelboard isn't in the project of `folder`. A board of its own is stopped. All asks are kept.
/// Returns the project's folder.
pub fn leave_out(folder: &Path) -> Result<PathBuf, ConnectError> {
    let root = make_root()?;
    let _turn = turn(&root)?;
    let mut member = match place(folder) {
        Place::Own(project) => {
            let folder = project.folder().to_owned();
            project.disconnect()?;
            let known = members(&root).0.into_iter();
            let mut known = known.filter(|member| member.folder() == folder);
            match known.next() {
                Some(member) => member,
                None => return Ok(folder),
            }
        }
        Place::Member(member) => member,
        Place::New(folder) => member_at(&root, folder)?,
        Place::LeftOut | Place::Nowhere => return left_out(&root, folder),
    };
    member.record.off = true;
    member.write()?;
    Ok(member.record.project)
}

fn make_root() -> Result<PathBuf, ConnectError> {
    let home = home_folder().ok_or(ConnectError::NoHome)?;
    let root = root(&fs::canonicalize(&home).map_err(at(&home))?);
    make(&root)?;
    Ok(root)
}

impl Member {
    pub fn key(&self) -> &ProjectKey {
        &self.key
    }

    pub fn folder(&self) -> &Path {
        &self.record.project
    }

    /// What the page calls it: as its folder, `shop`, or `b/shop` if there is another `shop`.
    pub fn name(&self) -> String {
        if let Some(given) = self.record.settings.get(PROJECT_NAME) {
            return given.clone();
        }
        let of = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
        let name = of(self.folder().file_name());
        let others = self.dir.parent().map(|root| members(root).0);
        // The name of one that is a part shows nowhere.
        let others = others.into_iter().flatten();
        let mut others = others.filter(|other| other != self && other.record.part_of.is_none());
        let is_twin = others.any(|other| other.folder().file_name() == self.folder().file_name());
        match self.folder().parent().filter(|_| is_twin) {
            Some(above) => format!("{}/{name}", of(above.file_name())),
            None => name,
        }
    }

    /// The other folders that are one project with this one.
    pub fn parts(&self) -> Vec<PathBuf> {
        let known = self.dir.parent().map(|root| members(root).0);
        let known = known.into_iter().flatten();
        let parts =
            known.filter(|other| other.record.part_of.as_deref() == Some(self.key.as_str()));
        parts.map(|part| part.record.project).collect()
    }

    fn is_written(&self) -> bool {
        self.dir.join(MEMBER).exists()
    }

    /// As in `KEELBOARD_REF_LINKS`.
    pub fn ref_links(&self) -> &str {
        let links = self.record.settings.get(REF_LINKS);
        links.map_or("", String::as_str)
    }

    /// Whether an answer wakes its closed sessions, if anybody has said so for it alone.
    pub(crate) fn wakes(&self) -> Option<bool> {
        switch(self.record.settings.get(WAKE)?)
    }

    /// What a caller goes by who is in this project.
    pub fn for_a_caller(&self) -> Settings {
        let mut settings = self.record.settings.clone();
        let folder = self.folder().to_string_lossy().into_owned();
        settings.insert(PROJECT_DIR.into(), folder);
        settings
    }

    fn write(&self) -> Result<(), ConnectError> {
        make(&self.dir)?;
        write(&self.dir, MEMBER, &self.record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_folder_of_one_name_has_a_key_of_its_own_also_a_long_one() {
        let root = env::temp_dir().join(format!("keelboard-keys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let long = "a-very-long-name-of-a-folder-that-goes-on";
        for (folder, key) in [
            ("/w/Garden Shop", "garden-shop"),
            ("/x/garden-shop", "garden-shop-2"),
            ("/y/garden_shop", "garden-shop-3"),
            (long, "a-very-long-name-of-a-folder-tha"),
            (long, "a-very-long-name-of-a-folder-t-2"),
            ("/w/магазин", "project-8a1e7483"),
            ("/x/магазин", "project-8a1e7483-2"),
            ("/x/2024", "project-6557739a"),
        ] {
            let (free, dir) = free_key(&root, Path::new(folder));
            assert_eq!(free.as_str(), key, "{folder}");
            fs::create_dir_all(dir).unwrap();
        }
        fs::remove_dir_all(&root).unwrap();
    }
}
