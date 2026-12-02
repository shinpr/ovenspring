//! The factory's own rules, role files, step files and skills, embedded in the binary. Prompts
//! are assembled from the embedded text; the skills are written into each
//! working directory a launch runs in, where each CLI loads them as skills.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

// `FACTORY`: every file under `factory/`, by its path relative to it (written by build.rs).
include!(concat!(env!("OUT_DIR"), "/factory.rs"));

/// Every factory skill's directory and `name` start with this, so it never takes the place of a
/// repository skill of the same name.
pub const SKILL_PREFIX: &str = "ovenspring-";

/// Where the factory writes its skills: Codex and OpenCode read the first, Claude Code the second.
pub const SKILL_ROOTS: [&str; 2] = [".agents/skills", ".claude/skills"];

/// Keeps a skill directory, this file included, out of every commit without touching the
/// repository's own ignore files.
const IGNORE_ALL: &[u8] = b"*\n";

/// The embedded file at `path` (relative to `factory/`), if any.
pub fn embedded(path: &str) -> Option<&'static str> {
    FACTORY
        .iter()
        .find(|(p, _)| *p == path)
        .and_then(|(_, contents)| std::str::from_utf8(contents).ok())
}

/// Each factory skill's name with its files, by their paths inside the skill's directory.
fn skills() -> BTreeMap<&'static str, Vec<(&'static str, &'static [u8])>> {
    let mut skills: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (path, contents) in FACTORY {
        if let Some((name, file)) = path.strip_prefix("skills/").and_then(|p| p.split_once('/')) {
            skills.entry(name).or_default().push((file, *contents));
        }
    }
    skills
}

/// Writes every factory skill into `dir` under each of [`SKILL_ROOTS`], each skill directory
/// holding a `.gitignore` of `*`. Files already current are left alone, so a launch already
/// reading them is not disturbed; factory skills and files this binary no longer has are removed.
pub fn install_skills(dir: &Path) -> io::Result<()> {
    let skills = skills();
    if skills.is_empty() {
        return Err(io::Error::other("the binary holds no factory skills"));
    }
    for root in SKILL_ROOTS {
        let root = dir.join(root);
        fs::create_dir_all(&root)?;
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(SKILL_PREFIX) && !skills.contains_key(name.as_str()) {
                fs::remove_dir_all(entry.path())?;
            }
        }
        for (name, files) in &skills {
            install_skill(files, &root.join(name))?;
        }
    }
    Ok(())
}

/// A repository skill a launch switches off: its file (Codex switches skills off by path) and
/// the names it goes by, its directory's and its `name` (Claude Code switches them off by name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoSkill {
    pub file: PathBuf,
    pub names: Vec<String>,
}

/// The repository's own skills under `dir` that `selected` does not name, factory skills aside.
pub fn unselected_skills(dir: &Path, selected: &[String]) -> io::Result<Vec<RepoSkill>> {
    let mut out = Vec::new();
    for root in SKILL_ROOTS {
        let root = dir.join(root);
        if !root.is_dir() {
            continue;
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(&root)?
            .map(|e| e.map(|e| e.path()))
            .collect::<io::Result<_>>()?;
        entries.sort();
        for path in entries {
            let name = base_name(&path);
            let file = path.join("SKILL.md");
            if name.starts_with(SKILL_PREFIX) || selected.contains(&name) || !file.is_file() {
                continue;
            }
            let mut names = vec![name];
            let declared = fs::read_to_string(&file)?
                .lines()
                .find_map(|l| l.strip_prefix("name:"))
                .map(|n| n.trim().trim_matches('"').to_owned());
            if let Some(n) = declared.filter(|n| !n.is_empty() && !names.contains(n)) {
                names.push(n);
            }
            out.push(RepoSkill {
                file: fs::canonicalize(&file)?,
                names,
            });
        }
    }
    Ok(out)
}

/// The skills the repository's own `.agents/skills.json` in `dir` adds to an Antigravity CLI
/// launch from folders other than `.agents/skills`, which a role cannot select. Each one's path
/// is spelled as agy resolves it: an entry's `path` absolute as written, `~/` from the home
/// directory, otherwise under `dir`, with `.` and `..` removed and symbolic links kept; then
/// every directory one level below that holds a `SKILL.md`. Inherited manifests are followed,
/// each once. An entry naming `.agents/skills` itself adds nothing, since the role's selection
/// governs those skills; a missing, unreadable or invalid manifest adds nothing either.
pub fn manifest_skills(dir: &Path) -> Vec<RepoSkill> {
    let own = fs::canonicalize(dir.join(SKILL_ROOTS[0])).ok();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let resolve = |written: &str| -> PathBuf {
        let path = match (written.strip_prefix("~/"), &home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => dir.join(written),
        };
        lexical(&path)
    };
    let mut manifests = std::collections::VecDeque::from([dir.join(".agents/skills.json")]);
    let mut read = BTreeSet::new();
    let mut out: Vec<RepoSkill> = Vec::new();
    while let Some(manifest) = manifests.pop_front() {
        if !read.insert(manifest.clone()) {
            continue;
        }
        let Some(config) = fs::read_to_string(&manifest)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        else {
            continue;
        };
        let entries = |key: &str| -> Vec<(PathBuf, &serde_json::Value)> {
            config
                .get(key)
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|e| Some((resolve(e.get("path")?.as_str()?), e)))
                .collect()
        };
        manifests.extend(entries("inherits").into_iter().map(|(path, _)| path));
        for (entry, declared) in entries("entries") {
            if own.is_some() && fs::canonicalize(&entry).ok() == own {
                continue;
            }
            // agy scans an entry one level deep and also loads each nested item its
            // `include_only` names by a path below the entry.
            let nested = declared
                .get("include_only")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .filter(|item| item.contains('/'))
                .map(|item| lexical(&entry.join(item)))
                .filter(|skill| skill.join("SKILL.md").is_file());
            for skill in skill_dirs_in(&entry).into_iter().chain(nested) {
                let file = skill.join("SKILL.md");
                if !out.iter().any(|s| s.file == file) {
                    out.push(RepoSkill {
                        file,
                        names: vec![base_name(&skill)],
                    });
                }
            }
        }
    }
    out
}

/// Whether the repository's own `.agents/skills.json` in `dir` removes the skill `name` of
/// `.agents/skills` from every Antigravity CLI session, through a top-level `exclude` naming its
/// directory name, its path from `dir`, or its absolute path. A role cannot load such a skill on
/// agy, so it is not offered there.
pub fn manifest_excludes(dir: &Path, name: &str) -> bool {
    let Some(config) = fs::read_to_string(dir.join(".agents/skills.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return false;
    };
    let relative = Path::new(SKILL_ROOTS[0]).join(name);
    let absolute = lexical(&dir.join(&relative));
    config
        .get("exclude")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .any(|excluded| {
            excluded == name
                || Path::new(excluded) == relative
                || lexical(Path::new(excluded)) == absolute
        })
}

/// `path` with `.` and `..` components removed without consulting the file system.
fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                out.push(component);
            }
        }
    }
    out
}

/// The directories directly in `dir` that hold a `SKILL.md`, in name order.
fn skill_dirs_in(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("SKILL.md").is_file())
        .collect();
    found.sort();
    found
}

/// A repository skill the owner can give a role, as its `SKILL.md` describes it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
}

/// The repository's own skills under `roots` of `dir`, factory skills aside, each name once.
pub fn repo_skills(dir: &Path, roots: &[&str]) -> io::Result<Vec<SkillInfo>> {
    let mut out: Vec<SkillInfo> = Vec::new();
    for root in roots {
        let root = dir.join(root);
        if !root.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&root)? {
            let path = entry?.path();
            let name = base_name(&path);
            let file = path.join("SKILL.md");
            if name.starts_with(SKILL_PREFIX)
                || !file.is_file()
                || out.iter().any(|s| s.name == name)
            {
                continue;
            }
            let description = description_of(&fs::read_to_string(&file)?);
            out.push(SkillInfo { name, description });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// The frontmatter's `description`, on its line or folded over the indented lines after it.
fn description_of(skill: &str) -> String {
    let mut lines = skill.lines().skip_while(|l| !l.starts_with("description:"));
    let Some(first) = lines.next().and_then(|l| l.strip_prefix("description:")) else {
        return String::new();
    };
    let first = first.trim();
    if !matches!(first, "" | "|" | ">" | "|-" | ">-") {
        return first.trim_matches('"').to_owned();
    }
    lines
        .take_while(|l| l.starts_with(' ') || l.starts_with('\t'))
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
}

fn install_skill(files: &[(&str, &'static [u8])], target: &Path) -> io::Result<()> {
    let mut wanted = vec![(PathBuf::from(".gitignore"), IGNORE_ALL)];
    wanted.extend(files.iter().map(|(p, c)| (PathBuf::from(p), *c)));
    for (relative, contents) in &wanted {
        let path = target.join(relative);
        if fs::read(&path).ok().as_deref() != Some(*contents) {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, contents)?;
        }
    }
    let kept: BTreeSet<&PathBuf> = wanted.iter().map(|(p, _)| p).collect();
    for path in files_under(target)? {
        let relative = path.strip_prefix(target).map_err(io::Error::other)?;
        if !kept.contains(&relative.to_path_buf()) {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

fn files_under(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            out.extend(files_under(&path)?);
        } else {
            out.push(path);
        }
    }
    Ok(out)
}

fn base_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_is_read_on_its_line_or_folded_below_it() {
        let cases = [
            (
                "---\nname: a\ndescription: Payment states and refunds\n---\n",
                "Payment states and refunds",
            ),
            (
                "---\ndescription: \"REST conventions\"\n---\n",
                "REST conventions",
            ),
            (
                "---\ndescription: >\n  Writing reversible\n  migrations\nname: m\n---\n",
                "Writing reversible migrations",
            ),
            ("---\nname: none\n---\n", ""),
        ];
        for (skill, expected) in cases {
            assert_eq!(description_of(skill), expected, "{skill}");
        }
    }
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    #[test]
    fn skills_written_into_a_worktree_are_loadable_and_never_committed() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        git(dir, &["init", "-q", "-b", "main"]);
        let own = dir.join(".agents/skills/payments-domain");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("SKILL.md"), "---\nname: payments-domain\n---\n").unwrap();
        let stale = dir.join(".claude/skills/ovenspring-retired");
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join("SKILL.md"), "old").unwrap();

        install_skills(dir).unwrap();

        for root in SKILL_ROOTS {
            let skill = dir.join(root).join("ovenspring-coding-principles/SKILL.md");
            assert_eq!(
                fs::read_to_string(&skill).unwrap(),
                embedded("skills/ovenspring-coding-principles/SKILL.md").unwrap()
            );
        }
        assert!(
            !stale.exists(),
            "a skill the binary no longer has is removed"
        );
        git(dir, &["add", "-A"]);
        assert_eq!(
            git(dir, &["diff", "--cached", "--name-only"]).trim(),
            ".agents/skills/payments-domain/SKILL.md",
            "only the repository's own skill is staged"
        );
    }

    #[test]
    fn a_changed_or_extra_file_in_a_factory_skill_is_put_back() {
        let dir = tempfile::tempdir().unwrap();
        install_skills(dir.path()).unwrap();
        let skill = dir
            .path()
            .join(".agents/skills/ovenspring-testing-principles");
        fs::write(skill.join("SKILL.md"), "tampered").unwrap();
        fs::write(skill.join("notes.md"), "left by an agent").unwrap();

        install_skills(dir.path()).unwrap();

        assert_eq!(
            fs::read_to_string(skill.join("SKILL.md")).unwrap(),
            embedded("skills/ovenspring-testing-principles/SKILL.md").unwrap()
        );
        assert!(!skill.join("notes.md").exists());
    }

    #[test]
    fn repository_skills_the_role_does_not_select_are_listed_by_file_and_names() {
        let dir = tempfile::tempdir().unwrap();
        let skill = |root: &str, name: &str, declared: &str| {
            let d = dir.path().join(root).join(name);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("SKILL.md"), format!("---\nname: {declared}\n---\n")).unwrap();
        };
        skill(".agents/skills", "payments-domain", "payments-domain");
        skill(".agents/skills", "release", "release");
        skill(".claude/skills", "deploy", "ship-it");
        install_skills(dir.path()).unwrap();

        let off = unselected_skills(dir.path(), &["payments-domain".into()]).unwrap();

        let real = fs::canonicalize(dir.path()).unwrap();
        assert_eq!(
            off,
            [
                RepoSkill {
                    file: real.join(".agents/skills/release/SKILL.md"),
                    names: vec!["release".into()],
                },
                RepoSkill {
                    file: real.join(".claude/skills/deploy/SKILL.md"),
                    names: vec!["deploy".into(), "ship-it".into()],
                },
            ]
        );
    }

    fn write_skill(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("SKILL.md"), "---\nname: x\n---\n").unwrap();
    }

    #[test]
    fn skills_a_repository_manifest_adds_are_named_by_their_own_directory() {
        let repo = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let dir = repo.path();
        write_skill(&dir.join(".agents/skills/alpha"));
        install_skills(dir).unwrap();
        for skill in [
            "tools/skills/alpha",
            "tools/skills/gamma",
            "team/skills/delta",
            "shared/skills/beta",
        ] {
            write_skill(&dir.join(skill));
        }
        write_skill(&elsewhere.path().join("epsilon"));
        fs::create_dir_all(dir.join("tools/skills/not-a-skill")).unwrap();
        fs::write(
            dir.join(".agents/skills.json"),
            serde_json::json!({
                "entries": [
                    {"path": "tools/skills", "exclude": ["gamma"]},
                    {"path": "./team/../team/skills"},
                    {"path": elsewhere.path()},
                    {"path": ".agents/skills"},
                ],
                "inherits": [{"path": "shared/skills.json"}, {"path": ".agents/skills.json"}],
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            dir.join("shared/skills.json"),
            r#"{"entries": [{"path": "shared/skills"}], "inherits": [{"path": ".agents/skills.json"}]}"#,
        )
        .unwrap();

        let files: Vec<PathBuf> = manifest_skills(dir).into_iter().map(|s| s.file).collect();

        assert_eq!(
            files,
            [
                dir.join("tools/skills/alpha/SKILL.md"),
                dir.join("tools/skills/gamma/SKILL.md"),
                dir.join("team/skills/delta/SKILL.md"),
                elsewhere.path().join("epsilon/SKILL.md"),
                dir.join("shared/skills/beta/SKILL.md"),
            ],
            "every added skill once, by the path agy resolves, none from .agents/skills"
        );
    }

    #[test]
    fn a_nested_skill_an_entry_includes_by_path_is_added() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        write_skill(&dir.join("shared/category/deep"));
        write_skill(&dir.join("shared/top"));
        fs::create_dir_all(dir.join(".agents")).unwrap();
        fs::write(
            dir.join(".agents/skills.json"),
            r#"{"entries": [{"path": "shared", "include_only": ["category/deep", "top", "category/missing"]}]}"#,
        )
        .unwrap();

        let files: Vec<PathBuf> = manifest_skills(dir).into_iter().map(|s| s.file).collect();

        assert_eq!(
            files,
            [
                dir.join("shared/top/SKILL.md"),
                dir.join("shared/category/deep/SKILL.md"),
            ]
        );
    }

    #[test]
    fn a_skill_the_manifest_excludes_at_its_top_level_is_excluded_by_name_or_path() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        fs::create_dir_all(dir.join(".agents")).unwrap();
        let absolute = dir.join(".agents/skills/gamma").display().to_string();
        fs::write(
            dir.join(".agents/skills.json"),
            serde_json::json!({
                "exclude": ["alpha", ".agents/skills/beta", absolute],
                "entries": [{"path": "tools", "exclude": ["delta"]}],
            })
            .to_string(),
        )
        .unwrap();

        for name in ["alpha", "beta", "gamma"] {
            assert!(manifest_excludes(dir, name), "{name}");
        }
        assert!(
            !manifest_excludes(dir, "delta"),
            "an entry's own exclude scans only its path"
        );
        assert!(!manifest_excludes(dir, "alph"));
        assert!(!manifest_excludes(&dir.join("none"), "alpha"));
    }

    #[test]
    fn a_missing_or_invalid_manifest_adds_no_skill() {
        let repo = tempfile::tempdir().unwrap();
        write_skill(&repo.path().join("tools/skills/alpha"));
        assert_eq!(manifest_skills(repo.path()), []);
        fs::create_dir_all(repo.path().join(".agents")).unwrap();
        fs::write(repo.path().join(".agents/skills.json"), "{ not json").unwrap();
        assert_eq!(manifest_skills(repo.path()), []);
    }

    #[test]
    fn every_factory_skill_is_named_as_its_directory() {
        let skills = skills();
        assert!(!skills.is_empty());
        for dir in skills.keys() {
            assert!(dir.starts_with(SKILL_PREFIX), "{dir}");
            let text = embedded(&format!("skills/{dir}/SKILL.md")).unwrap();
            assert!(text.contains(&format!("\nname: {dir}\n")), "{dir}");
        }
    }
}
