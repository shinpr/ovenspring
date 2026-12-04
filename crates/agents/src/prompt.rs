//! The exact text each launch receives, in this order: rules, role, step (whose required skills the step file names, followed by the role's selected
//! repository skills), working agreements, context, the role's additional instructions. Skills
//! themselves are not in the prompt: each CLI loads them.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use ovenspring_core::config::Role;
use ovenspring_core::output::AgreementName;
use ovenspring_core::step::Step;

use crate::assets;

#[derive(Debug, Clone)]
pub struct PromptContext<'a> {
    pub role: Role,
    pub step: Step,
    /// The preparation turn of a design-phase launch.
    pub prepare: bool,
    pub item: &'a Path,
    pub worktree: &'a Path,
    pub issue: Option<&'a str>,
    pub product_goal: &'a str,
    pub sprint_purpose: Option<&'a str>,
    pub now: &'a str,
    pub agreements: Agreements,
    /// The repository's own skills the role selects.
    pub repo_skills: &'a [String],
    pub append: &'a str,
    /// The kinds of change a person reviews before they merge, by the owner's name and words;
    /// the steps that judge which a change falls under receive them.
    pub person_reviews: &'a std::collections::BTreeMap<String, String>,
    pub kept: &'a Kept<'a>,
}

/// Where a launch finds the working agreements and knowledge: the one value its agreements are
/// read through and its Context names.
#[derive(Debug, Clone)]
pub enum Kept<'a> {
    /// Folders relative to the repository root; the agreements are read from `origin/<base>`.
    Repository {
        agreements: &'a str,
        knowledge: &'a str,
    },
    /// Only on this machine: the approved agreements the daemon reads, and the launch's own copies
    /// of both folders, which the agent is named.
    Machine {
        approved: PathBuf,
        agreements: PathBuf,
        knowledge: PathBuf,
    },
}

/// Working agreements as they stand where they are kept: merged on the base branch, or applied on
/// this machine.
#[derive(Debug, Clone, Default)]
pub struct Agreements {
    pub common: Option<String>,
    pub role: Option<String>,
}

impl Agreements {
    /// Whether there are no working agreements where they are kept.
    pub fn none(&self) -> bool {
        self.common.is_none() && self.role.is_none()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PromptError {
    #[error("the binary holds no factory file {0}")]
    Missing(String),
    #[error("reading working agreements: git {0}")]
    Git(String),
    #[error("reading working agreements: {0}")]
    Read(String),
}

/// Reads `<folder>/<file>` from `origin/<base>`, never from the working tree: agents work by the
/// agreements the owner approved and merged. `None` when the base has no such file.
fn read_agreement(
    repo: &Path,
    base: &str,
    folder: &str,
    file: &str,
) -> Result<Option<String>, PromptError> {
    let path = format!("{folder}/{file}");
    let listed = git(
        repo,
        &[
            "ls-tree",
            "--name-only",
            &format!("origin/{base}"),
            "--",
            &path,
        ],
    )?;
    if listed.trim().is_empty() {
        return Ok(None);
    }
    git(repo, &["show", &format!("origin/{base}:{path}")]).map(Some)
}

fn git(repo: &Path, args: &[&str]) -> Result<String, PromptError> {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .map_err(|e| PromptError::Git(format!("{}: {e}", args.join(" "))))?;
    if !out.status.success() {
        return Err(PromptError::Git(format!(
            "{}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Reads an approved agreement kept on this machine. `None` when there is no such file.
fn read_applied(folder: &Path, file: &str) -> Result<Option<String>, PromptError> {
    let path = folder.join(file);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(PromptError::Read(format!("{}: {e}", path.display()))),
    }
}

pub fn read_agreements(
    repo: &Path,
    base: &str,
    kept: &Kept<'_>,
    role: Role,
) -> Result<Agreements, PromptError> {
    let read = |file: &str| match kept {
        Kept::Repository { agreements, .. } => read_agreement(repo, base, agreements, file),
        Kept::Machine { approved, .. } => read_applied(approved, file),
    };
    Ok(Agreements {
        common: read(AgreementName::Common.as_str())?,
        role: read(AgreementName::of(role).as_str())?,
    })
}

/// Whether a step takes its role's prompt: only a step with no source agent's definition of its
/// own does. Every other step is its source agent's definition, which is the role it plays; a role
/// prompt beside it would be a second, differing instruction for the same work.
fn takes_role_prompt(step: Step) -> bool {
    match step {
        Step::Requirements
        | Step::ScopeCheck
        | Step::Prototype
        | Step::RerunCheck
        | Step::Exception
        | Step::SprintPlan
        | Step::SprintReview
        | Step::Conversation
        | Step::RunCommands => true,
        Step::Facts
        | Step::AgreementsCheck
        | Step::Prd
        | Step::PrdReview
        | Step::CodebaseAnalysis
        | Step::UiAnalysis
        | Step::UiSpec
        | Step::UiSpecReview
        | Step::Adr
        | Step::AdrReview
        | Step::Design
        | Step::DesignVerify
        | Step::DesignReview
        | Step::DesignSync
        | Step::TestDesign
        | Step::WorkPlan
        | Step::PlanReview
        | Step::Decompose
        | Step::Implement
        | Step::TestReview
        | Step::Quality
        | Step::CodeReview
        | Step::SecurityReview
        | Step::ReviewResponse
        | Step::FixCi
        | Step::MergeBase => false,
    }
}

pub fn assemble(ctx: &PromptContext<'_>) -> Result<String, PromptError> {
    let read = |path: String| assets::embedded(&path).ok_or(PromptError::Missing(path));
    let rules = read("rules.md".into())?;
    let role = if takes_role_prompt(ctx.step) {
        read(format!("roles/{}.md", ctx.role.as_str()))?
    } else {
        ""
    };
    let step = read(format!("steps/{}.md", ctx.step.text_file()))?;

    let mut out = String::new();
    for part in [rules.trim(), role.trim(), step.trim()] {
        if !part.is_empty() {
            out.push_str(part);
            out.push_str("\n\n");
        }
    }
    if !ctx.repo_skills.is_empty() {
        let skills: Vec<String> = ctx.repo_skills.iter().map(|s| format!("`{s}`")).collect();
        let _ = writeln!(
            out,
            "Also load and read each of the repository's skills your role selects completely before acting on your item: {}.\n",
            skills.join(", ")
        );
    }

    push_agreements(&mut out, &ctx.agreements, ctx.kept);
    push_context(&mut out, ctx);

    if matches!(ctx.step, Step::Design | Step::CodeReview) && !ctx.person_reviews.is_empty() {
        out.push_str(
            "# Changes a person reviews

The owner names these kinds of change; a person reviews a change of one of them before it merges.

",
        );
        for (name, words) in ctx.person_reviews {
            let _ = writeln!(out, "- `{name}`: {}", one_line(words));
        }
        out.push('\n');
    }

    if !ctx.append.trim().is_empty() {
        out.push_str("# Additional instructions\n\n");
        out.push_str(ctx.append.trim());
        out.push('\n');
    }
    Ok(out)
}

fn push_context(out: &mut String, ctx: &PromptContext<'_>) {
    out.push_str("# Context\n\n");
    let _ = writeln!(out, "- Product goal: {}", one_line(ctx.product_goal));
    if let Some(p) = ctx.sprint_purpose {
        let _ = writeln!(out, "- Sprint purpose: {}", one_line(p));
    }
    let _ = writeln!(out, "- Your role: {}", ctx.role.as_str());
    let _ = writeln!(out, "- Your item: {}", ctx.item.display());
    if ctx.prepare {
        out.push_str("- Your turn: prepare (Factory Rules, Talking with the owner)\n");
    }
    let _ = writeln!(out, "- Worktree: {}", ctx.worktree.display());
    push_folders(out, ctx.kept, ctx.step);
    if let Some(issue) = ctx.issue {
        let _ = writeln!(out, "- Issue: {issue}");
    }
    let _ = writeln!(out, "- Current time: {}", ctx.now);
    out.push('\n');
}

/// The working agreements' section, when there are any where they are kept.
fn push_agreements(out: &mut String, agreements: &Agreements, kept: &Kept<'_>) {
    if agreements.none() {
        return;
    }
    let source = match kept {
        Kept::Repository { .. } => "as merged on the base branch",
        Kept::Machine { .. } => "as applied on this machine",
    };
    let _ = write!(
        out,
        "# Working agreements\n\nWhat the team learned about its own work, {source}.\n\n"
    );
    for text in [&agreements.common, &agreements.role].into_iter().flatten() {
        out.push_str(text.trim());
        out.push_str("\n\n");
    }
}

/// The Context lines naming the folders a `step` launch reads.
fn push_folders(out: &mut String, kept: &Kept<'_>, step: Step) {
    // Every launch receives its agreements in its prompt; only the steps that judge them all read
    // the folder.
    if matches!(
        step,
        Step::Facts | Step::SprintReview | Step::AgreementsCheck
    ) {
        let _ = writeln!(
            out,
            "- Working agreements: {}",
            folder(kept, Folder::Agreements)
        );
    }
    let _ = writeln!(out, "- Knowledge: {}", folder(kept, Folder::Knowledge));
}

#[derive(Clone, Copy)]
enum Folder {
    Agreements,
    Knowledge,
}

/// How a Context line names a folder: inside the worktree, or the launch's own copy by its
/// absolute path.
fn folder(kept: &Kept<'_>, which: Folder) -> String {
    match (kept, which) {
        (Kept::Repository { agreements, .. }, Folder::Agreements) => {
            format!("`{agreements}` in the worktree")
        }
        (Kept::Repository { knowledge, .. }, Folder::Knowledge) => {
            format!("`{knowledge}` in the worktree")
        }
        (Kept::Machine { agreements, .. }, Folder::Agreements) => {
            format!("`{}`", agreements.display())
        }
        (Kept::Machine { knowledge, .. }, Folder::Knowledge) => {
            format!("`{}`", knowledge.display())
        }
    }
}

/// The next turn of a resumed session: the work turn's item, which the session reads again, and
/// the working agreements and knowledge where they are kept now, which replace what the session
/// read before, so a switch of where they are kept reaches the turn. With no agreements kept there,
/// the turn is told so: none from earlier in the session apply.
pub fn continuation(item: &Path, agreements: &Agreements, kept: &Kept<'_>, step: Step) -> String {
    let mut out = format!(
        "# Your work turn\n\nThis session continues with the work. Read your item again: its request, its refs (the owner's answers among them) and its `out` are this turn's. Carry out your item as your step file describes.\n\n- Your item: {}\n",
        item.display()
    );
    push_folders(&mut out, kept, step);
    out.push('\n');
    push_agreements(&mut out, agreements, kept);
    out.push_str(if agreements.none() {
        "No working agreements are in force for this turn, so none from earlier in this session apply. The knowledge in force for this turn is above; where it differs from earlier in this session, it governs.\n"
    } else {
        "The working agreements and knowledge in force for this turn are above; where they differ from earlier in this session, these govern.\n"
    });
    out
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context<'a>(
        worktree: &'a Path,
        agreements: Agreements,
        repo_skills: &'a [String],
        append: &'a str,
    ) -> PromptContext<'a> {
        PromptContext {
            role: Role::Executor,
            step: Step::Implement,
            prepare: false,
            item: Path::new("/s/board/active/20261121-120400-implement-ACME-142.md"),
            worktree,
            issue: Some("ACME-142"),
            product_goal: "Shop customers manage their own orders\nwithout contacting support.",
            sprint_purpose: Some("Customers can export their order history"),
            now: "2026-11-21 12:04",
            agreements,
            repo_skills,
            append,
            person_reviews: &NO_PERSON_REVIEWS,
            kept: &IN_THE_REPOSITORY,
        }
    }

    static IN_THE_REPOSITORY: Kept<'static> = Kept::Repository {
        agreements: ".ovenspring/agreements",
        knowledge: ".ovenspring/knowledge",
    };

    static NO_PERSON_REVIEWS: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();

    #[test]
    fn the_parts_come_in_order_with_the_owners_instructions_last() {
        let agreements = Agreements {
            common: Some("# Working agreements\n- Name the precedent.".into()),
            role: None,
        };
        let skills = vec!["payments-domain".to_string()];
        let text = assemble(&context(
            Path::new("/w/ACME-142"),
            agreements,
            &skills,
            "Run the app with make dev.",
        ))
        .unwrap();

        let at = |needle: &str| {
            text.find(needle)
                .unwrap_or_else(|| panic!("missing {needle:?}"))
        };
        let order = [
            at("# Factory Rules"),
            at("# Step: implement"),
            at(
                "Load and read each skill completely before acting on your item: `ovenspring-coding-principles`",
            ),
            at(
                "Also load and read each of the repository's skills your role selects completely before acting on your item: `payments-domain`.",
            ),
            at("Name the precedent."),
            at(
                "- Product goal: Shop customers manage their own orders without contacting support.",
            ),
            at("- Sprint purpose: Customers can export their order history"),
            at("- Knowledge: `.ovenspring/knowledge` in the worktree"),
            at("Run the app with make dev."),
        ];
        assert!(
            order.windows(2).all(|w| w[0] < w[1]),
            "out of order: {order:?}"
        );
        assert!(text.trim_end().ends_with("Run the app with make dev."));
        assert!(!text.contains("SKILL.md"), "no paths to skill files");
        assert!(
            !text.contains("# Executor"),
            "a step with its source agent's definition carries no role prompt"
        );
    }

    #[test]
    fn a_step_without_a_source_definition_takes_its_roles_prompt() {
        let mut ctx = context(Path::new("/w/ACME-142"), Agreements::default(), &[], "");
        ctx.role = Role::Lead;
        ctx.step = Step::RerunCheck;
        let text = assemble(&ctx).unwrap();
        assert!(text.find("# Lead").unwrap() < text.find("# Step: rerun-check").unwrap());
    }

    #[test]
    fn only_the_steps_that_judge_the_agreements_are_told_their_folder() {
        let line = "- Working agreements: `.ovenspring/agreements` in the worktree";
        for (step, told) in [
            (Step::Facts, true),
            (Step::SprintReview, true),
            (Step::AgreementsCheck, true),
            (Step::Implement, false),
        ] {
            let mut ctx = context(Path::new("/w"), Agreements::default(), &[], "");
            ctx.step = step;
            ctx.role = step.role();
            assert_eq!(assemble(&ctx).unwrap().contains(line), told, "{step}");
        }
    }

    #[test]
    fn agreements_kept_on_this_machine_are_read_there_and_the_launch_is_named_its_copies() {
        let dir = tempfile::tempdir().unwrap();
        let approved = dir.path().join("isolated/agreements");
        std::fs::create_dir_all(&approved).unwrap();
        std::fs::write(approved.join("common.md"), "- Name the precedent.\n").unwrap();
        let launch = dir.path().join("launches/sprint-review.1");
        let kept = Kept::Machine {
            approved,
            agreements: launch.join("agreements"),
            knowledge: launch.join("knowledge"),
        };

        // No git repository is read: the repository and base given are never touched.
        let agreements =
            read_agreements(Path::new("/nonexistent"), "main", &kept, Role::Lead).unwrap();
        assert_eq!(
            agreements.common.as_deref(),
            Some("- Name the precedent.\n")
        );
        assert_eq!(agreements.role, None, "an absent file is no agreement");

        let mut ctx = context(Path::new("/w"), agreements, &[], "");
        ctx.kept = &kept;
        ctx.step = Step::SprintReview;
        ctx.role = Role::Lead;
        let text = assemble(&ctx).unwrap();
        assert!(text.contains(
            "# Working agreements\n\nWhat the team learned about its own work, as applied on this machine.\n\n- Name the precedent."
        ), "{text}");
        assert!(
            text.contains(&format!(
                "- Working agreements: `{}`\n",
                launch.join("agreements").display()
            )),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "- Knowledge: `{}`\n",
                launch.join("knowledge").display()
            )),
            "{text}"
        );
        assert!(!text.contains("` in the worktree"), "{text}");
        assert!(!text.contains("as merged on the base branch"), "{text}");
    }

    const GOVERNS: &str = "The working agreements and knowledge in force for this turn are above; where they differ from earlier in this session, these govern.\n";
    const NONE_IN_FORCE: &str = "No working agreements are in force for this turn, so none from earlier in this session apply. The knowledge in force for this turn is above; where it differs from earlier in this session, it governs.\n";

    #[test]
    fn a_resumed_turn_reads_the_agreements_and_knowledge_kept_in_the_repository() {
        let item = Path::new("/s/board/active/20261121-120400-requirements-ACME-142.md");
        let agreements = Agreements {
            common: Some("- Name the precedent.\n".into()),
            role: None,
        };

        let text = continuation(item, &agreements, &IN_THE_REPOSITORY, Step::Requirements);

        assert!(text.starts_with("# Your work turn\n\n"), "{text}");
        assert!(
            text.contains(&format!(
                "- Your item: {}\n- Knowledge: `.ovenspring/knowledge` in the worktree\n\n# Working agreements\n\nWhat the team learned about its own work, as merged on the base branch.\n\n- Name the precedent.\n\n{GOVERNS}",
                item.display()
            )),
            "{text}"
        );
        assert!(!text.contains("- Working agreements:"), "{text}");
    }

    #[test]
    fn a_resumed_turn_reads_the_agreements_and_knowledge_kept_on_this_machine() {
        let launch = Path::new("/s/launches/sprint-review.2");
        let kept = Kept::Machine {
            approved: PathBuf::from("/i/agreements"),
            agreements: launch.join("agreements"),
            knowledge: launch.join("knowledge"),
        };
        let item = Path::new("/s/board/active/20261121-120400-sprint-review.md");

        let without = continuation(item, &Agreements::default(), &kept, Step::SprintReview);
        let with = continuation(
            item,
            &Agreements {
                common: None,
                role: Some("- Plan the smallest sprint.\n".into()),
            },
            &kept,
            Step::SprintReview,
        );

        assert!(
            without.ends_with(&format!(
                "- Your item: {}\n- Working agreements: `/s/launches/sprint-review.2/agreements`\n- Knowledge: `/s/launches/sprint-review.2/knowledge`\n\n{NONE_IN_FORCE}",
                item.display()
            )),
            "{without}"
        );
        assert!(
            with.ends_with(&format!(
                "# Working agreements\n\nWhat the team learned about its own work, as applied on this machine.\n\n- Plan the smallest sprint.\n\n{GOVERNS}"
            )),
            "{with}"
        );
    }
}
