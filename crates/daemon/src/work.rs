//! The work behind an issue as the dashboard compares it: what its launches cost, how long its
//! current phase and its current run have taken, how often a check and its corrections repeated in
//! that phase, and in the owner's or the lead's words why it ended without merging.

use std::collections::BTreeSet;

use ovenspring_core::flow::calls_for;
use ovenspring_core::item::{Item, Status};
use ovenspring_core::output::{Decision, ExceptionAction, StepOutput};
use ovenspring_core::phase::Phase;
use ovenspring_core::step::Step;
use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::history::{Installed, Launch, Placement, raw_of};
use crate::issues::IssueRecord;
use crate::overview::{Ending, Position, Section, ending};

/// What a scope's launches cost. Known zero and unknown prices stay apart: a launch with no price
/// counts as pending while it runs and as uncosted once it ended.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Spend {
    #[ts(type = "number")]
    pub launches: usize,
    /// The sum of the reported prices, in USD.
    pub cost_usd: f64,
    /// Running launches with no price yet.
    #[ts(type = "number")]
    pub pending: usize,
    /// Ended launches whose CLI reported no price.
    #[ts(type = "number")]
    pub uncosted: usize,
}

impl Spend {
    pub(crate) fn of<'a>(launches: impl IntoIterator<Item = &'a Launch>) -> Spend {
        let mut spend = Spend {
            launches: 0,
            cost_usd: 0.0,
            pending: 0,
            uncosted: 0,
        };
        for l in launches {
            spend.launches += 1;
            match (l.cost_usd, &l.ended_at) {
                (Some(cost), _) => spend.cost_usd += cost,
                (None, None) => spend.pending += 1,
                (None, Some(_)) => spend.uncosted += 1,
            }
        }
        spend
    }
}

/// One check repeated in the issue's current phase: its latest round, and how many corrections
/// answered its findings with applied changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Repetition {
    /// The check: `code-review` for a review round after the build, whichever reviews ran in it
    /// (`security-review` when only that one did).
    pub step: Step,
    /// The task of the run's current list a test review checks, when it is known.
    #[ts(type = "number | null")]
    pub task: Option<usize>,
    /// A test review of work done under a plan a later one replaced.
    pub earlier_plan: bool,
    /// The round of the latest check in the series, as the check was filed.
    pub round: Option<u32>,
    /// Completed corrections that applied findings of this series, one per correction however
    /// many findings it applied; `null` when a correction cannot be traced to its check.
    #[ts(type = "number | null")]
    pub corrections: Option<usize>,
}

/// A series of one check's rounds while they are read.
struct Series {
    /// The review round after the build, or another check by its step.
    group: Step,
    /// For a test review, the implementation it checks; `None` for other checks and before any.
    unit: Option<Unit>,
    step: Step,
    round: Option<u32>,
    /// The outputs of the checks in the series: what a correction's answers point to.
    outputs: BTreeSet<String>,
    corrections: usize,
}

/// The implementation a test review checks, told apart by its request, which names the task
/// file it carried out. A replan can reuse that file, so only work launched under the current
/// list takes the number of a task; earlier work is kept per replaced plan, so two plans' uses of
/// one file stay two series.
#[derive(Clone, PartialEq, Eq)]
enum Unit {
    /// A task of the run's current list.
    Task(usize),
    /// Work under the plan replaced at this time.
    Earlier(jiff::Timestamp, String),
    /// Work whose plan or task cannot be established.
    Unmatched(String),
}

impl Unit {
    /// The implementation `item`, launched where `placement` says.
    fn of(record: &IssueRecord, item: &Item, placement: Placement) -> Unit {
        let request = || item.body.clone();
        match placement {
            Placement::Earlier(replaced) => Unit::Earlier(replaced, request()),
            Placement::Current => {
                task_of(record, item).map_or_else(|| Unit::Unmatched(request()), Unit::Task)
            }
            Placement::Indeterminate => Unit::Unmatched(request()),
        }
    }

    fn task(&self) -> Option<usize> {
        match self {
            Unit::Task(n) => Some(*n),
            Unit::Earlier(..) | Unit::Unmatched(_) => None,
        }
    }

    fn earlier_plan(&self) -> bool {
        match self {
            Unit::Earlier(..) => true,
            Unit::Task(_) | Unit::Unmatched(_) => false,
        }
    }
}

/// The group a check's rounds are counted in: code and security reviews of one round run side by
/// side and count as one round.
fn group_of(step: Step) -> Step {
    if step == Step::SecurityReview {
        Step::CodeReview
    } else {
        step
    }
}

/// The checks of the issue's current phase and the corrections of their findings, from the run's
/// `launches` in that phase (its own, oldest first) and their `items` (in launch order). A check's
/// retries, preparation turns and the reviews running beside it in a round count once; a series
/// begins again when a check starts over at a lower round. A test review names its task only when
/// its implementation launched after the run's current task list was `installed`, as Run history
/// reads it, and is marked earlier when it launched under a plan a later one replaced.
pub(crate) fn repetition(
    record: &IssueRecord,
    launches: &[&Launch],
    items: &[(String, Item)],
    installed: &Installed,
) -> Vec<Repetition> {
    let in_phase: BTreeSet<&str> = launches
        .iter()
        .filter(|l| !l.prepare)
        .map(|l| l.item.as_str())
        .collect();
    let mut series: Vec<Series> = Vec::new();
    let mut untraced = false;
    // The latest implementation, as its item names the task file.
    let mut implemented: Option<Unit> = None;
    for (name, item) in items {
        if !in_phase.contains(name.as_str()) || item.front.prepare {
            continue;
        }
        let step = item.front.step;
        if step == Step::Implement {
            let placement = launches
                .iter()
                .find(|l| l.item == *name)
                .map_or(Placement::Indeterminate, |l| installed.place(l));
            implemented = Some(Unit::of(record, item, placement));
        }
        if step.is_check() {
            let group = group_of(step);
            let unit = implemented.clone().filter(|_| step == Step::TestReview);
            let round = item.front.round;
            let ours = |s: &Series| s.group == group && s.unit == unit;
            let fresh = series
                .iter()
                .rfind(|s| ours(s))
                .is_none_or(|s| matches!((s.round, round), (Some(last), Some(now)) if now < last));
            if fresh {
                series.retain(|s| !ours(s));
                series.push(Series {
                    group,
                    unit: unit.clone(),
                    step,
                    round,
                    outputs: BTreeSet::new(),
                    corrections: 0,
                });
            }
            if let Some(s) = series.iter_mut().rfind(|s| ours(s)) {
                s.round = s.round.max(round);
                if step == Step::CodeReview {
                    s.step = Step::CodeReview;
                }
                s.outputs.insert(item.front.out.clone());
            }
            continue;
        }
        if item.front.status != Status::Done || !applied(item) {
            continue;
        }
        let Some(sources) = record.answered.get(&item.front.out) else {
            untraced = true;
            continue;
        };
        for s in &mut series {
            if sources
                .iter()
                .flatten()
                .any(|source| s.outputs.contains(source))
            {
                s.corrections += 1;
            }
        }
    }
    series
        .into_iter()
        .map(|s| Repetition {
            step: s.step,
            task: s.unit.as_ref().and_then(Unit::task),
            earlier_plan: s.unit.as_ref().is_some_and(Unit::earlier_plan),
            round: s.round,
            corrections: (!untraced).then_some(s.corrections),
        })
        .collect()
}

/// The task (from 1) of the record's current plan an implementation item carried out: the one
/// whose file its request names. `None` for an implementation of no task.
fn task_of(record: &IssueRecord, item: &Item) -> Option<usize> {
    record
        .flow
        .tasks
        .iter()
        .position(|t| item.body.contains(&crate::issues::task_request(&t.path)))
        .map(|i| i + 1)
}

/// Whether a judgment item applied at least one finding.
fn applied(item: &Item) -> bool {
    raw_of(item)
        .and_then(|raw| raw.get("dispositions").cloned())
        .and_then(|d| d.as_array().cloned())
        .is_some_and(|d| {
            d.iter()
                .any(|d| d.get("disposition").and_then(Value::as_str) == Some("apply"))
        })
}

/// When the first of `launches` in `phase` started.
pub(crate) fn phase_started<'a>(
    launches: impl IntoIterator<Item = &'a Launch>,
    phase: Phase,
) -> Option<String> {
    launches
        .into_iter()
        .filter(|l| l.phase == Some(phase))
        .map(|l| l.started_at.clone())
        .min()
}

/// When the one launch doing what the issue is doing now started: only for work under way and
/// not on hold, whose state calls for one item and which has exactly one open launch of it.
pub(crate) fn running_since(
    record: &IssueRecord,
    now: &Position,
    launches: &[&Launch],
) -> Option<String> {
    if now.section != Section::InProgress || now.on_hold {
        return None;
    }
    let calls = calls_for(&record.flow);
    let [call] = calls.as_slice() else {
        return None;
    };
    let mut open = launches.iter().filter(|l| {
        l.ended_at.is_none() && l.step == call.step && (l.phase.is_none() || l.phase == now.phase)
    });
    let one = open.next()?;
    open.next().is_none().then(|| one.started_at.clone())
}

/// Why the run ended without merging, in the owner's or the lead's recorded words: the owner's
/// cancellation reason, the lead's evidence for closing it, or the lead's note when dropping it.
pub(crate) fn ending_reason(record: &IssueRecord) -> Option<String> {
    let words = match ending(record)? {
        Ending::Canceled => record.canceled.clone(),
        Ending::Closed => match record.output(Step::Requirements) {
            Some(StepOutput::Requirements(r)) if r.decision == Decision::Close => r.evidence,
            _ => None,
        },
        Ending::Dropped => match record.output(Step::Exception) {
            Some(StepOutput::Exception(e)) if e.action == ExceptionAction::Drop => Some(e.note),
            _ => None,
        },
        Ending::Merged | Ending::Held => None,
    };
    words.filter(|w| !w.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovenspring_core::config::{Cli, Role};

    fn launch(item: &str, phase: Phase, cost: Option<f64>, ended: bool) -> Launch {
        Launch {
            item: item.to_owned(),
            attempt: 1,
            step: Step::CodeReview,
            phase: Some(phase),
            role: Role::Reviewer,
            issue: Some("GH-208".to_owned()),
            sprint: Some("s".to_owned()),
            cli: Cli::Claude,
            model: None,
            effort: None,
            started_at: "2026-12-12T10:00:00Z".to_owned(),
            ended_at: ended.then(|| "2026-12-12T10:05:00Z".to_owned()),
            failure: None,
            cost_usd: cost,
            prepare: false,
        }
    }

    #[test]
    fn spend_keeps_a_real_zero_apart_from_pending_and_unreported_prices() {
        let launches = [
            launch("a", Phase::Review, Some(0.0), true),
            launch("b", Phase::Review, Some(1.25), true),
            launch("c", Phase::Review, None, false),
            launch("d", Phase::Review, None, true),
        ];

        assert_eq!(
            Spend::of(&launches),
            Spend {
                launches: 4,
                cost_usd: 1.25,
                pending: 1,
                uncosted: 1
            }
        );
        assert_eq!(
            Spend::of(&launches[..1]),
            Spend {
                launches: 1,
                cost_usd: 0.0,
                pending: 0,
                uncosted: 0
            }
        );
    }

    /// An item of `step` in round `round`, written with `output` as its result.
    fn item(dir: &std::path::Path, name: &str, (step, round): (Step, u32), output: &Value) -> Item {
        let out = dir.join(format!("{name}.json"));
        std::fs::write(&out, output.to_string()).unwrap();
        Item::parse(&format!(
            "---\nstep: {}\nto: {}\nstatus: done\nissue: GH-208\nround: {round}\nout: {}\n---\n",
            step.as_str(),
            step.role().as_str(),
            out.display()
        ))
        .unwrap()
    }

    /// A launch of GH-208's review phase: its item's name, step and round, and for a review
    /// response whether it applied the findings and the check outputs it answered.
    type Entry<'a> = (&'a str, Step, u32, Option<(bool, &'a [&'a str])>);

    /// GH-208 in its review phase: `checks` code and security reviews (name, step, round) and the
    /// review responses (name, applied, answering) between them, in launch order.
    fn repeated(entries: &[Entry<'_>]) -> (IssueRecord, Vec<Launch>, Vec<(String, Item)>) {
        let dir = tempfile::tempdir().unwrap();
        let mut record = IssueRecord::new("GH-208", "Tax rates", vec![], "s");
        let mut items = Vec::new();
        let mut launches = Vec::new();
        for (name, step, round, answer) in entries {
            let output = match answer {
                Some((applied, _)) => serde_json::json!({"dispositions": [
                    {"id": "F1", "disposition": if *applied { "apply" } else { "decline" }},
                    {"id": "F2", "disposition": if *applied { "apply" } else { "decline" }}
                ]}),
                None => serde_json::json!({"result": "fail", "findings": [{"id": "F1"}]}),
            };
            let it = item(dir.path(), name, (*step, *round), &output);
            if let Some((_, sources)) = answer {
                let outs = sources
                    .iter()
                    .map(|s| Some(dir.path().join(format!("{s}.json")).display().to_string()))
                    .collect();
                record.answered.insert(it.front.out.clone(), outs);
            }
            launches.push(Launch {
                step: *step,
                ..launch(name, Phase::Review, None, true)
            });
            items.push(((*name).to_owned(), it));
        }
        // The outputs stay readable while the caller reads them.
        std::mem::forget(dir);
        (record, launches, items)
    }

    #[test]
    fn a_third_review_round_after_two_applied_corrections_reads_round_three_with_two_corrections() {
        let (record, launches, items) = repeated(&[
            ("code-1", Step::CodeReview, 1, None),
            ("security-1", Step::SecurityReview, 1, None),
            (
                "response-1",
                Step::ReviewResponse,
                1,
                Some((true, &["code-1", "security-1"])),
            ),
            ("code-2", Step::CodeReview, 2, None),
            (
                "response-2",
                Step::ReviewResponse,
                2,
                Some((true, &["code-2"])),
            ),
            (
                "declined",
                Step::ReviewResponse,
                2,
                Some((false, &["code-2"])),
            ),
            ("code-3", Step::CodeReview, 3, None),
        ]);
        let scoped: Vec<&Launch> = launches.iter().collect();

        assert_eq!(
            repetition(&record, &scoped, &items, &Installed::Unrecorded),
            [Repetition {
                step: Step::CodeReview,
                task: None,
                earlier_plan: false,
                round: Some(3),
                corrections: Some(2)
            }]
        );
    }

    #[test]
    fn a_correction_with_no_recorded_source_leaves_the_count_unknown() {
        let (mut record, launches, items) = repeated(&[
            ("code-1", Step::CodeReview, 1, None),
            (
                "response-1",
                Step::ReviewResponse,
                1,
                Some((true, &["code-1"])),
            ),
            ("code-2", Step::CodeReview, 2, None),
        ]);
        record.answered.clear();
        let scoped: Vec<&Launch> = launches.iter().collect();

        assert_eq!(
            repetition(&record, &scoped, &items, &Installed::Unrecorded)[0].corrections,
            None
        );
    }

    #[test]
    fn a_check_starting_over_at_round_one_begins_a_new_series() {
        let (record, launches, items) = repeated(&[
            ("code-1", Step::CodeReview, 1, None),
            (
                "response-1",
                Step::ReviewResponse,
                1,
                Some((true, &["code-1"])),
            ),
            ("code-2", Step::CodeReview, 2, None),
            ("code-again", Step::CodeReview, 1, None),
        ]);
        let scoped: Vec<&Launch> = launches.iter().collect();

        assert_eq!(
            repetition(&record, &scoped, &items, &Installed::Unrecorded),
            [Repetition {
                step: Step::CodeReview,
                task: None,
                earlier_plan: false,
                round: Some(1),
                corrections: Some(0)
            }]
        );
    }
    #[test]
    fn test_reviews_of_two_tasks_stay_two_series_each_with_its_own_task() {
        let (mut record, mut launches, mut items) = repeated(&[
            ("implement-1", Step::Implement, 1, None),
            ("test-1", Step::TestReview, 1, None),
            (
                "response-1",
                Step::ReviewResponse,
                1,
                Some((true, &["test-1"])),
            ),
            ("test-2", Step::TestReview, 2, None),
            ("implement-2", Step::Implement, 1, None),
            ("test-3", Step::TestReview, 1, None),
        ]);
        record.flow.tasks = [
            "plans/tasks/GH-208-task-01.md",
            "plans/tasks/GH-208-task-02.md",
        ]
        .map(|path| ovenspring_core::flow::PlannedTask { path: path.into() })
        .to_vec();
        record.flow.task = 1;
        for (name, task) in [("implement-1", 0), ("implement-2", 1)] {
            let (_, it) = items.iter_mut().find(|(n, _)| n == name).unwrap();
            it.body = crate::issues::task_request(&record.flow.tasks[task].path);
        }
        for l in &mut launches {
            l.phase = Some(Phase::Build);
        }
        let scoped: Vec<&Launch> = launches.iter().collect();

        assert_eq!(
            repetition(&record, &scoped, &items, &Installed::Unrecorded),
            [
                Repetition {
                    step: Step::TestReview,
                    task: Some(1),
                    earlier_plan: false,
                    round: Some(2),
                    corrections: Some(1)
                },
                Repetition {
                    step: Step::TestReview,
                    task: Some(2),
                    earlier_plan: false,
                    round: Some(1),
                    corrections: Some(0)
                }
            ]
        );
    }

    #[test]
    fn a_test_review_after_an_implementation_of_no_known_task_names_no_task() {
        let (mut record, mut launches, items) = repeated(&[
            ("implement-1", Step::Implement, 1, None),
            ("test-1", Step::TestReview, 1, None),
        ]);
        record.flow.tasks = vec![ovenspring_core::flow::PlannedTask {
            path: "plans/tasks/GH-208-task-01.md".into(),
        }];
        for l in &mut launches {
            l.phase = Some(Phase::Build);
        }
        let scoped: Vec<&Launch> = launches.iter().collect();

        assert_eq!(
            repetition(&record, &scoped, &items, &Installed::Unrecorded)[0].task,
            None
        );
    }

    /// A test review series as `(task, round, corrections, earlier plan)`.
    fn seen(r: &Repetition) -> (Option<usize>, Option<u32>, Option<usize>, bool) {
        (r.task, r.round, r.corrections, r.earlier_plan)
    }

    const TASK_1: &str = "plans/tasks/GH-208-task-01.md";
    const TASK_3: &str = "plans/tasks/GH-208-task-03.md";
    /// A task file no plan of the run lists.
    const UNLISTED: &str = "plans/tasks/GH-208-task-09.md";

    /// GH-208 in Build with a current list of three tasks: `entries` launched at their times
    /// (HH:MM on one day), the named implementations requesting the given task files, and a plan
    /// installed at each of `plans`.
    fn replanned(
        entries: &[(&str, Entry<'_>)],
        requests: &[(&str, &str)],
        plans: &[&str],
    ) -> Vec<Repetition> {
        use crate::records::FactEvent;
        use ovenspring_core::flow::{Fact, Stage};
        let (times, entries): (Vec<&str>, Vec<Entry<'_>>) = entries.iter().copied().unzip();
        let (mut record, mut launches, mut items) = repeated(&entries);
        record.begun_at = "2026-12-12T08:00:00Z".to_owned();
        record.flow.tasks = [1, 2, 3]
            .map(|n| ovenspring_core::flow::PlannedTask {
                path: format!("plans/tasks/GH-208-task-0{n}.md"),
            })
            .to_vec();
        for (name, it) in &mut items {
            if let Some((_, path)) = requests.iter().find(|(n, _)| n == name) {
                it.body = crate::issues::task_request(path);
            }
        }
        for (l, time) in launches.iter_mut().zip(times) {
            l.started_at = format!("2026-12-12T{time}:00Z");
            l.phase = Some(Phase::Build);
        }
        let facts: Vec<FactEvent> = plans
            .iter()
            .map(|time| FactEvent {
                issue: "GH-208".to_owned(),
                fact: Fact::PLANNED_NAME.to_owned(),
                from: Stage::Running {
                    step: Step::Decompose,
                },
                to: Stage::Running {
                    step: Step::Implement,
                },
                sprint: Some("s".to_owned()),
                at: format!("2026-12-12T{time}:00Z"),
            })
            .collect();
        let installed = Installed::of(&record, &launches, Some(&facts)).unwrap();
        let scoped: Vec<&Launch> = launches.iter().collect();
        repetition(&record, &scoped, &items, &installed)
    }

    /// Under the plan installed at 09:00, task 1 was reviewed twice and the third task's file
    /// three times; the plan installed at 11:00 reuses that file for its task 3, done at 12:xx.
    const REUSED_PATH: &[(&str, Entry<'static>)] = &[
        ("10:00", ("implement-first", Step::Implement, 1, None)),
        ("10:01", ("first-1", Step::TestReview, 1, None)),
        (
            "10:02",
            (
                "response-first",
                Step::ReviewResponse,
                1,
                Some((true, &["first-1"])),
            ),
        ),
        ("10:03", ("first-2", Step::TestReview, 2, None)),
        ("10:04", ("implement-old", Step::Implement, 1, None)),
        ("10:05", ("test-1", Step::TestReview, 1, None)),
        (
            "10:06",
            (
                "response-1",
                Step::ReviewResponse,
                1,
                Some((true, &["test-1"])),
            ),
        ),
        ("10:07", ("test-2", Step::TestReview, 2, None)),
        (
            "10:08",
            (
                "response-2",
                Step::ReviewResponse,
                2,
                Some((true, &["test-2"])),
            ),
        ),
        ("10:09", ("test-3", Step::TestReview, 3, None)),
        ("12:10", ("implement-new", Step::Implement, 1, None)),
        ("12:11", ("test-new", Step::TestReview, 1, None)),
    ];
    const REUSED_REQUESTS: &[(&str, &str)] = &[
        ("implement-first", TASK_1),
        ("implement-old", TASK_3),
        ("implement-new", TASK_3),
        ("implement-latest", TASK_3),
    ];

    #[test]
    fn a_task_file_reused_by_a_replan_keeps_the_earlier_reviews_off_the_new_task() {
        let repeated = replanned(REUSED_PATH, REUSED_REQUESTS, &["09:00", "11:00"]);

        assert_eq!(
            repeated.iter().map(seen).collect::<Vec<_>>(),
            [
                (None, Some(2), Some(1), true),
                (None, Some(3), Some(2), true),
                (Some(3), Some(1), Some(0), false),
            ]
        );
    }

    #[test]
    fn a_second_replan_keeps_both_earlier_uses_of_a_reused_task_file_apart() {
        let entries = [
            REUSED_PATH,
            &[
                ("14:12", ("implement-latest", Step::Implement, 1, None)),
                ("14:13", ("test-latest", Step::TestReview, 1, None)),
            ],
        ]
        .concat();

        let repeated = replanned(&entries, REUSED_REQUESTS, &["09:00", "11:00", "13:00"]);

        assert_eq!(
            repeated.iter().map(seen).collect::<Vec<_>>(),
            [
                (None, Some(2), Some(1), true),
                (None, Some(3), Some(2), true),
                (None, Some(1), Some(0), true),
                (Some(3), Some(1), Some(0), false),
            ]
        );
    }

    #[test]
    fn a_later_request_of_no_current_task_stays_apart_from_the_same_earlier_request() {
        let entries: &[(&str, Entry<'_>)] = &[
            ("10:00", ("implement-old", Step::Implement, 1, None)),
            ("10:01", ("old-1", Step::TestReview, 1, None)),
            (
                "10:02",
                (
                    "response-old",
                    Step::ReviewResponse,
                    1,
                    Some((true, &["old-1"])),
                ),
            ),
            ("10:03", ("old-2", Step::TestReview, 2, None)),
            ("12:00", ("implement-again", Step::Implement, 1, None)),
            ("12:01", ("again-1", Step::TestReview, 1, None)),
            (
                "12:02",
                (
                    "response-again",
                    Step::ReviewResponse,
                    1,
                    Some((true, &["again-1"])),
                ),
            ),
            ("12:03", ("again-2", Step::TestReview, 2, None)),
        ];

        let repeated = replanned(
            entries,
            &[("implement-old", UNLISTED), ("implement-again", UNLISTED)],
            &["09:00", "11:00"],
        );

        assert_eq!(
            repeated.iter().map(seen).collect::<Vec<_>>(),
            [
                (None, Some(2), Some(1), true),
                (None, Some(2), Some(1), false),
            ]
        );
    }

    #[test]
    fn an_implementation_started_at_the_installation_itself_names_no_task_nor_an_earlier_plan() {
        let entries: &[(&str, Entry<'_>)] = &[
            ("11:00", ("implement", Step::Implement, 1, None)),
            ("11:01", ("test-1", Step::TestReview, 1, None)),
            (
                "11:02",
                (
                    "response-1",
                    Step::ReviewResponse,
                    1,
                    Some((true, &["test-1"])),
                ),
            ),
            ("11:03", ("test-2", Step::TestReview, 2, None)),
        ];

        let repeated = replanned(entries, &[("implement", TASK_3)], &["09:00", "11:00"]);

        assert_eq!(
            repeated.iter().map(seen).collect::<Vec<_>>(),
            [(None, Some(2), Some(1), false)]
        );
    }
}
